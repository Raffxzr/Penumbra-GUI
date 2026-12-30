// SPDX-License-Identifier: AGPL-3.0-or-later

#![allow(dead_code)]

use std::fs::File;
use std::io::{BufReader, BufWriter, Write};
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Sender;

use penumbra::port::PortType;
use penumbra::{Device, Partition, PartitionKind, Storage};

use crate::models::{QueueItem, QueueItemStatus, StorageSectionOption};
use crate::validators::numeric::validate_offset_range;
use crate::worker::partitions::{
    CancellableReader,
    CancellableWriter,
    TransferTracker,
    reload_partitions,
};
use crate::worker::protocol::WorkerOutput;

fn resolve_section_and_bounds(
    dev: &mut Device<'_, PortType>,
    section: StorageSectionOption,
    address: u64,
    length: u64,
) -> Result<PartitionKind, String> {
    let storage = dev
        .get_storage()
        .ok_or_else(|| "Failed to query device storage geometry.".to_string())?;
    let max_size = match section {
        StorageSectionOption::User => storage.get_user_size(),
        StorageSectionOption::Boot1 => storage.get_pl1_size(),
        StorageSectionOption::Boot2 => storage.get_pl2_size(),
    };
    validate_offset_range(address, length, (max_size > 0).then_some(max_size))?;
    Ok(section.resolve_partition_kind(&storage))
}

pub fn handle_read_offset(
    dev: &mut Device<'_, PortType>,
    section: StorageSectionOption,
    address: u64,
    length: u64,
    output_file: &Path,
    out_tx: &Sender<WorkerOutput>,
    cancel_flag: &Arc<AtomicBool>,
) {
    let part_kind = match resolve_section_and_bounds(dev, section, address, length) {
        Ok(kind) => kind,
        Err(err) => {
            let _ = out_tx.send(WorkerOutput::Error(err));
            return;
        }
    };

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
        name: format!("Offset {} @ 0x{address:X}", section.short_label()),
        address,
        size: length,
        status: QueueItemStatus::Queued,
        written: 0,
    }];
    let tracker = Arc::new(std::sync::Mutex::new(TransferTracker::start(
        "Reading Raw Flash Offset",
        output_file.display().to_string(),
        queue,
        out_tx.clone(),
    )));

    if let Ok(mut guard) = tracker.lock() {
        guard.activate_item(0, output_file.display().to_string());
    }

    log::info!(
        "Reading flash offset 0x{address:X} (0x{length:X} bytes, {}) -> {}",
        section.short_label(),
        output_file.display()
    );

    let mut writer = CancellableWriter {
        inner: BufWriter::new(file),
        cancel_flag: cancel_flag.clone(),
    };

    let tracker_cb = tracker.clone();
    let res = dev.read_offset(address, length, part_kind, &mut writer, move |written, _| {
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
            let message = format!(
                "Read 0x{length:X} bytes from {} @ 0x{address:X} to {}",
                section.short_label(),
                output_file.display()
            );
            log::info!("{message}");
            let _ = out_tx.send(WorkerOutput::TransferFinished {
                message,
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
                    message: "Raw offset read cancelled.".to_string(),
                    cancelled: true,
                });
            } else {
                let msg = format!("Read offset failed at 0x{address:X}: {err}");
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

#[allow(clippy::too_many_arguments)]
pub fn handle_write_offset(
    dev: &mut Device<'_, PortType>,
    all_partitions: &mut Vec<Partition>,
    section: StorageSectionOption,
    address: u64,
    length: u64,
    input_file: &Path,
    out_tx: &Sender<WorkerOutput>,
    cancel_flag: &Arc<AtomicBool>,
) {
    let file_len = match std::fs::metadata(input_file) {
        Ok(meta) if meta.is_file() => meta.len(),
        Ok(_) => {
            let _ = out_tx.send(WorkerOutput::Error(format!(
                "Input path is not a regular file: {}",
                input_file.display()
            )));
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

    if file_len < length {
        let _ = out_tx.send(WorkerOutput::Error(format!(
            "Input file size (0x{file_len:X} bytes) is smaller than requested write length (0x{length:X} bytes)."
        )));
        return;
    }

    let part_kind = match resolve_section_and_bounds(dev, section, address, length) {
        Ok(kind) => kind,
        Err(err) => {
            let _ = out_tx.send(WorkerOutput::Error(err));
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
        name: format!("Offset {} @ 0x{address:X}", section.short_label()),
        address,
        size: length,
        status: QueueItemStatus::Queued,
        written: 0,
    }];
    let tracker = Arc::new(std::sync::Mutex::new(TransferTracker::start(
        "Writing Raw Flash Offset",
        input_file.display().to_string(),
        queue,
        out_tx.clone(),
    )));

    if let Ok(mut guard) = tracker.lock() {
        guard.activate_item(0, input_file.display().to_string());
    }

    log::info!(
        "Writing flash offset 0x{address:X} (0x{length:X} bytes, {}) <- {}",
        section.short_label(),
        input_file.display()
    );

    let mut reader = CancellableReader {
        inner: BufReader::new(file),
        cancel_flag: cancel_flag.clone(),
    };

    let tracker_cb = tracker.clone();
    let res = dev.write_offset(address, length, part_kind, &mut reader, move |written, _| {
        if let Ok(mut guard) = tracker_cb.lock() {
            guard.update_item(0, 0, written);
        }
    });

    match res {
        Ok(()) => {
            if let Ok(mut guard) = tracker.lock() {
                guard.mark_done(0, length);
            }
            reload_partitions(dev, all_partitions, out_tx);
            let message = format!(
                "Wrote 0x{length:X} bytes to {} @ 0x{address:X}.",
                section.short_label()
            );
            log::info!("{message}");
            let _ = out_tx.send(WorkerOutput::TransferFinished {
                message,
                cancelled: false,
            });
        }
        Err(err) => {
            if cancel_flag.load(Ordering::SeqCst) {
                if let Ok(mut guard) = tracker.lock() {
                    guard.mark_cancelled(0);
                }
                let _ = out_tx.send(WorkerOutput::TransferFinished {
                    message: "Raw offset write cancelled.".to_string(),
                    cancelled: true,
                });
            } else {
                let msg = format!("Write offset failed at 0x{address:X}: {err}");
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

pub fn handle_erase_offset(
    dev: &mut Device<'_, PortType>,
    all_partitions: &mut Vec<Partition>,
    section: StorageSectionOption,
    address: u64,
    length: u64,
    out_tx: &Sender<WorkerOutput>,
    cancel_flag: &Arc<AtomicBool>,
) {
    let part_kind = match resolve_section_and_bounds(dev, section, address, length) {
        Ok(kind) => kind,
        Err(err) => {
            let _ = out_tx.send(WorkerOutput::Error(err));
            return;
        }
    };

    cancel_flag.store(false, Ordering::SeqCst);

    let detail = format!("{} @ 0x{address:X} (0x{length:X} bytes)", section.short_label());
    let queue = vec![QueueItem {
        name: format!("Erase {}", section.short_label()),
        address,
        size: length,
        status: QueueItemStatus::Queued,
        written: 0,
    }];
    let tracker = Arc::new(std::sync::Mutex::new(TransferTracker::start(
        "Erasing Raw Flash Offset",
        detail.clone(),
        queue,
        out_tx.clone(),
    )));

    if let Ok(mut guard) = tracker.lock() {
        guard.activate_item(0, detail);
    }

    log::info!(
        "Erasing flash offset 0x{address:X} (0x{length:X} bytes, {})",
        section.short_label()
    );

    let tracker_cb = tracker.clone();
    let res = dev.erase_offset(address, length, part_kind, move |written, _| {
        if let Ok(mut guard) = tracker_cb.lock() {
            guard.update_item(0, 0, written);
        }
    });

    match res {
        Ok(()) => {
            if let Ok(mut guard) = tracker.lock() {
                guard.mark_done(0, length);
            }
            reload_partitions(dev, all_partitions, out_tx);
            let message = format!(
                "Erased 0x{length:X} bytes at {} @ 0x{address:X}.",
                section.short_label()
            );
            log::info!("{message}");
            let _ = out_tx.send(WorkerOutput::TransferFinished {
                message,
                cancelled: false,
            });
        }
        Err(err) => {
            let msg = format!("Erase offset failed at 0x{address:X}: {err}");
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
