// SPDX-License-Identifier: AGPL-3.0-or-later

#![allow(dead_code)]

use std::fs::File;
use std::io::{BufReader, BufWriter, Read, Write};
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Sender;

use penumbra::Device;
use penumbra::port::PortType;

use crate::models::{QueueItem, QueueItemStatus, format_hex_dump};
use crate::validators::numeric::validate_peek_preview_length;
use crate::worker::partitions::{CancellableReader, CancellableWriter, TransferTracker};
use crate::worker::protocol::WorkerOutput;

const FILE_PREVIEW_BYTES: usize = 512;

pub fn handle_peek_memory(
    dev: &mut Device<'_, PortType>,
    address: u64,
    length: u64,
    output_file: Option<&Path>,
    out_tx: &Sender<WorkerOutput>,
    cancel_flag: &Arc<AtomicBool>,
) {
    if length == 0 {
        let _ = out_tx.send(WorkerOutput::Error(
            "Peek length must be greater than 0 bytes.".to_string(),
        ));
        return;
    }

    if let Some(path) = output_file {
        peek_memory_to_file(dev, address, length, path, out_tx, cancel_flag);
    } else {
        peek_memory_inline(dev, address, length, out_tx, cancel_flag);
    }
}

fn peek_memory_inline(
    dev: &mut Device<'_, PortType>,
    address: u64,
    length: u64,
    out_tx: &Sender<WorkerOutput>,
    cancel_flag: &Arc<AtomicBool>,
) {
    if let Err(err) = validate_peek_preview_length(length) {
        let _ = out_tx.send(WorkerOutput::Error(err));
        return;
    }

    cancel_flag.store(false, Ordering::SeqCst);
    log::info!("Peeking memory at 0x{address:08X} (0x{length:X} bytes)...");

    let mut writer = CancellableWriter {
        inner: Vec::with_capacity(length as usize),
        cancel_flag: cancel_flag.clone(),
    };

    match dev.peek(address, length, &mut writer, |_, _| {}) {
        Ok(()) => {
            let dump = format_hex_dump(address, &writer.inner, writer.inner.len());
            let summary = format!(
                "Peeked {} byte(s) from 0x{address:08X}.",
                writer.inner.len()
            );
            log::info!("{summary}");
            let _ = out_tx.send(WorkerOutput::MemoryOutput { summary, dump });
        }
        Err(err) => {
            let msg = format!("Peek failed at 0x{address:08X}: {err}");
            log::error!("{msg}");
            let _ = out_tx.send(WorkerOutput::Error(msg));
        }
    }
}

fn peek_memory_to_file(
    dev: &mut Device<'_, PortType>,
    address: u64,
    length: u64,
    output_file: &Path,
    out_tx: &Sender<WorkerOutput>,
    cancel_flag: &Arc<AtomicBool>,
) {
    let file = match File::create(output_file) {
        Ok(f) => f,
        Err(err) => {
            let _ = out_tx.send(WorkerOutput::Error(format!(
                "Failed to create {}: {err}",
                output_file.display()
            )));
            return;
        }
    };

    cancel_flag.store(false, Ordering::SeqCst);

    let queue = vec![QueueItem {
        name: format!("Peek 0x{address:08X}"),
        address,
        size: length,
        status: QueueItemStatus::Queued,
        written: 0,
    }];
    let tracker = Arc::new(std::sync::Mutex::new(TransferTracker::start(
        "Peeking Memory to File",
        output_file.display().to_string(),
        queue,
        out_tx.clone(),
    )));

    if let Ok(mut guard) = tracker.lock() {
        guard.activate_item(0, output_file.display().to_string());
    }

    log::info!(
        "Peeking memory 0x{address:08X} (0x{length:X} bytes) -> {}",
        output_file.display()
    );

    let mut writer = CancellableWriter {
        inner: BufWriter::new(file),
        cancel_flag: cancel_flag.clone(),
    };

    let tracker_cb = tracker.clone();
    let res = dev.peek(address, length, &mut writer, move |written, _| {
        if let Ok(mut guard) = tracker_cb.lock() {
            guard.update_item(0, 0, written);
        }
    });

    match res {
        Ok(()) => {
            if let Err(err) = writer.flush() {
                let msg = format!("Failed to flush {}: {err}", output_file.display());
                if let Ok(mut guard) = tracker.lock() {
                    guard.mark_failed(0, &msg);
                }
                let _ = out_tx.send(WorkerOutput::Error(msg.clone()));
                let _ = out_tx.send(WorkerOutput::TransferFinished {
                    message: msg,
                    cancelled: false,
                });
                return;
            }
            if let Ok(mut guard) = tracker.lock() {
                guard.mark_done(0, length);
            }

            let preview = read_preview_bytes(output_file, FILE_PREVIEW_BYTES);
            let dump = format!(
                "Saved 0x{length:X} bytes to {}\n\n{}",
                output_file.display(),
                format_hex_dump(address, &preview, FILE_PREVIEW_BYTES)
            );
            let summary = format!(
                "Peeked 0x{length:X} bytes from 0x{address:08X} to {}",
                output_file.display()
            );
            log::info!("{summary}");
            let _ = out_tx.send(WorkerOutput::MemoryOutput {
                summary: summary.clone(),
                dump,
            });
            let _ = out_tx.send(WorkerOutput::TransferFinished {
                message: summary,
                cancelled: false,
            });
        }
        Err(err) => {
            if cancel_flag.load(Ordering::SeqCst) {
                let _ = std::fs::remove_file(output_file);
                if let Ok(mut guard) = tracker.lock() {
                    guard.mark_cancelled(0);
                }
                let _ = out_tx.send(WorkerOutput::TransferFinished {
                    message: "Memory peek cancelled.".to_string(),
                    cancelled: true,
                });
            } else {
                let msg = format!("Peek failed at 0x{address:08X}: {err}");
                if let Ok(mut guard) = tracker.lock() {
                    guard.mark_failed(0, &msg);
                }
                log::error!("{msg}");
                let _ = out_tx.send(WorkerOutput::Error(msg.clone()));
                let _ = out_tx.send(WorkerOutput::TransferFinished {
                    message: msg,
                    cancelled: false,
                });
            }
        }
    }
}

pub fn handle_poke_memory(
    dev: &mut Device<'_, PortType>,
    address: u64,
    input_file: &Path,
    out_tx: &Sender<WorkerOutput>,
    cancel_flag: &Arc<AtomicBool>,
) {
    let length = match std::fs::metadata(input_file) {
        Ok(meta) if meta.is_file() && meta.len() > 0 => meta.len(),
        Ok(_) => {
            let _ = out_tx.send(WorkerOutput::Error(
                "Input file is empty or not a regular file.".to_string(),
            ));
            return;
        }
        Err(err) => {
            let _ = out_tx.send(WorkerOutput::Error(format!(
                "Cannot read {}: {err}",
                input_file.display()
            )));
            return;
        }
    };

    let file = match File::open(input_file) {
        Ok(f) => f,
        Err(err) => {
            let _ = out_tx.send(WorkerOutput::Error(format!(
                "Failed to open {}: {err}",
                input_file.display()
            )));
            return;
        }
    };

    cancel_flag.store(false, Ordering::SeqCst);

    let queue = vec![QueueItem {
        name: format!("Poke 0x{address:08X}"),
        address,
        size: length,
        status: QueueItemStatus::Queued,
        written: 0,
    }];
    let tracker = Arc::new(std::sync::Mutex::new(TransferTracker::start(
        "Poking Memory",
        input_file.display().to_string(),
        queue,
        out_tx.clone(),
    )));

    if let Ok(mut guard) = tracker.lock() {
        guard.activate_item(0, input_file.display().to_string());
    }

    log::info!(
        "Poking 0x{length:X} bytes to 0x{address:08X} <- {}",
        input_file.display()
    );

    let mut reader = CancellableReader {
        inner: BufReader::new(file),
        cancel_flag: cancel_flag.clone(),
    };

    let tracker_cb = tracker.clone();
    let res = dev.poke(address, length, &mut reader, move |written, _| {
        if let Ok(mut guard) = tracker_cb.lock() {
            guard.update_item(0, 0, written);
        }
    });

    match res {
        Ok(()) => {
            if let Ok(mut guard) = tracker.lock() {
                guard.mark_done(0, length);
            }
            let summary = format!(
                "Wrote 0x{length:X} bytes to memory 0x{address:08X} from {}.",
                input_file.display()
            );
            log::info!("{summary}");
            let _ = out_tx.send(WorkerOutput::MemoryOutput {
                summary: summary.clone(),
                dump: summary.clone(),
            });
            let _ = out_tx.send(WorkerOutput::TransferFinished {
                message: summary,
                cancelled: false,
            });
        }
        Err(err) => {
            if cancel_flag.load(Ordering::SeqCst) {
                if let Ok(mut guard) = tracker.lock() {
                    guard.mark_cancelled(0);
                }
                let _ = out_tx.send(WorkerOutput::TransferFinished {
                    message: "Memory poke cancelled.".to_string(),
                    cancelled: true,
                });
            } else {
                let msg = format!("Poke failed at 0x{address:08X}: {err}");
                if let Ok(mut guard) = tracker.lock() {
                    guard.mark_failed(0, &msg);
                }
                log::error!("{msg}");
                let _ = out_tx.send(WorkerOutput::Error(msg.clone()));
                let _ = out_tx.send(WorkerOutput::TransferFinished {
                    message: msg,
                    cancelled: false,
                });
            }
        }
    }
}

pub fn handle_peek_register32(
    dev: &mut Device<'_, PortType>,
    address: u64,
    out_tx: &Sender<WorkerOutput>,
) {
    log::info!("Reading 32-bit register at 0x{address:08X}...");
    match dev.read_register(address) {
        Ok(value) => {
            let summary = format!("Register 0x{address:08X} = 0x{value:08X}");
            let dump = format!(
                "peek32 0x{address:08X}\nHex : 0x{value:08X}\nDec : {value}\nBin : 0b{value:032b}"
            );
            log::info!("{summary} ({value})");
            let _ = out_tx.send(WorkerOutput::MemoryOutput { summary, dump });
        }
        Err(err) => {
            let msg = format!("Register read failed at 0x{address:08X}: {err}");
            log::error!("{msg}");
            let _ = out_tx.send(WorkerOutput::Error(msg));
        }
    }
}

pub fn handle_poke_register32(
    dev: &mut Device<'_, PortType>,
    address: u64,
    value: u32,
    out_tx: &Sender<WorkerOutput>,
) {
    log::info!("Writing 0x{value:08X} to 32-bit register 0x{address:08X}...");
    match dev.write_register(address, value) {
        Ok(()) => {
            let summary = format!("Wrote 0x{value:08X} to register 0x{address:08X}.");
            let dump = format!("poke32 0x{address:08X} <- 0x{value:08X} ({value})");
            log::info!("{summary}");
            let _ = out_tx.send(WorkerOutput::MemoryOutput { summary, dump });
        }
        Err(err) => {
            let msg = format!("Register write failed at 0x{address:08X}: {err}");
            log::error!("{msg}");
            let _ = out_tx.send(WorkerOutput::Error(msg));
        }
    }
}

fn read_preview_bytes(path: &Path, max_len: usize) -> Vec<u8> {
    let Ok(file) = File::open(path) else {
        return Vec::new();
    };
    let mut buf = Vec::with_capacity(max_len);
    let _ = file.take(max_len as u64).read_to_end(&mut buf);
    buf
}
