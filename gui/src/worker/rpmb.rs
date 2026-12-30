// SPDX-License-Identifier: AGPL-3.0-or-later

#![allow(dead_code)]

use std::fs::File;
use std::io::{BufReader, BufWriter, Write};
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Sender;

use penumbra::port::PortType;
use penumbra::{Device, RPMB_FRAME_DATA_SZ, RpmbRegion, Storage};

use crate::models::{QueueItem, QueueItemStatus, RpmbRegionOption};
use crate::worker::partitions::{CancellableReader, CancellableWriter, TransferTracker};
use crate::worker::protocol::WorkerOutput;

fn resolve_rpmb_range(
    dev: &mut Device<'_, PortType>,
    region: RpmbRegion,
    start_sector: u32,
    num_sectors: Option<u32>,
) -> Result<(u32, u64), String> {
    let max_sectors = match dev.rpmb_info() {
        Ok(info) => {
            let max = info.get_region(region).max_sectors();
            if max == 0 {
                return Err(format!(
                    "DA extensions report 0 sectors for RPMB region {region:?}."
                ));
            }
            max
        }
        Err(info_err) => {
            let storage = dev
                .get_storage()
                .ok_or_else(|| format!("Failed to retrieve storage info (RPMB info: {info_err})"))?;
            let max = (storage.get_rpmb_size() / RPMB_FRAME_DATA_SZ as u64) as u32;
            if max == 0 {
                return Err(format!(
                    "Device reports 0 RPMB bytes or RPMB is unsupported ({info_err})."
                ));
            }
            max
        }
    };

    let count = num_sectors.unwrap_or_else(|| max_sectors.saturating_sub(start_sector));
    if count == 0 {
        return Err(format!(
            "Start sector {start_sector} leaves 0 sectors to process (max {max_sectors})."
        ));
    }
    if start_sector.saturating_add(count) > max_sectors {
        return Err(format!(
            "RPMB range out of bounds: start {start_sector} + count {count} exceeds max {max_sectors} sectors."
        ));
    }

    let total_bytes = count as u64 * RPMB_FRAME_DATA_SZ as u64;
    Ok((count, total_bytes))
}

pub fn handle_read_rpmb(
    dev: &mut Device<'_, PortType>,
    region: RpmbRegionOption,
    start_sector: u32,
    num_sectors: Option<u32>,
    output_file: &Path,
    out_tx: &Sender<WorkerOutput>,
    cancel_flag: &Arc<AtomicBool>,
) {
    let penumbra_region = region.to_penumbra();
    let (sectors, total_bytes) =
        match resolve_rpmb_range(dev, penumbra_region, start_sector, num_sectors) {
            Ok(range) => range,
            Err(err) => {
                log::error!("RPMB read preflight failed: {err}");
                let _ = out_tx.send(WorkerOutput::Error(err));
                return;
            }
        };

    let file = match File::create(output_file) {
        Ok(f) => f,
        Err(err) => {
            let msg = format!("Failed to create {}: {err}", output_file.display());
            let _ = out_tx.send(WorkerOutput::Error(msg));
            return;
        }
    };

    cancel_flag.store(false, Ordering::SeqCst);

    let queue = vec![QueueItem {
        name: format!("RPMB {} ({} sectors)", region.short_label(), sectors),
        address: start_sector as u64 * RPMB_FRAME_DATA_SZ as u64,
        size: total_bytes,
        status: QueueItemStatus::Queued,
        written: 0,
    }];

    let tracker = Arc::new(std::sync::Mutex::new(TransferTracker::start(
        "Reading RPMB",
        output_file.display().to_string(),
        queue,
        out_tx.clone(),
    )));

    if let Ok(mut guard) = tracker.lock() {
        guard.activate_item(0, output_file.display().to_string());
    }

    log::info!(
        "Reading {} RPMB sectors from {} starting at sector {} -> {}",
        sectors,
        region.short_label(),
        start_sector,
        output_file.display()
    );

    let mut writer = CancellableWriter {
        inner: BufWriter::new(file),
        cancel_flag: cancel_flag.clone(),
    };

    let tracker_cb = tracker.clone();
    let res = dev.read_rpmb(
        penumbra_region,
        start_sector,
        sectors,
        &mut writer,
        move |written, _total| {
            if let Ok(mut guard) = tracker_cb.lock() {
                guard.update_item(0, 0, written);
            }
        },
    );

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
                guard.mark_done(0, total_bytes);
            }
            let message = format!(
                "Read {} RPMB sectors ({}) to {}",
                sectors,
                region.short_label(),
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
                log::warn!("RPMB read cancelled.");
                let _ = out_tx.send(WorkerOutput::TransferFinished {
                    message: "RPMB read cancelled.".to_string(),
                    cancelled: true,
                });
            } else {
                let msg = format!("RPMB read failed: {err}");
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

pub fn handle_write_rpmb(
    dev: &mut Device<'_, PortType>,
    region: RpmbRegionOption,
    start_sector: u32,
    num_sectors: Option<u32>,
    input_file: &Path,
    out_tx: &Sender<WorkerOutput>,
    cancel_flag: &Arc<AtomicBool>,
) {
    let penumbra_region = region.to_penumbra();
    let (sectors, total_bytes) =
        match resolve_rpmb_range(dev, penumbra_region, start_sector, num_sectors) {
            Ok(range) => range,
            Err(err) => {
                log::error!("RPMB write preflight failed: {err}");
                let _ = out_tx.send(WorkerOutput::Error(err));
                return;
            }
        };

    let file = match File::open(input_file) {
        Ok(f) => f,
        Err(err) => {
            let msg = format!("Failed to open {}: {err}", input_file.display());
            let _ = out_tx.send(WorkerOutput::Error(msg));
            return;
        }
    };

    cancel_flag.store(false, Ordering::SeqCst);

    let queue = vec![QueueItem {
        name: format!("RPMB {} ({} sectors)", region.short_label(), sectors),
        address: start_sector as u64 * RPMB_FRAME_DATA_SZ as u64,
        size: total_bytes,
        status: QueueItemStatus::Queued,
        written: 0,
    }];

    let tracker = Arc::new(std::sync::Mutex::new(TransferTracker::start(
        "Writing RPMB",
        input_file.display().to_string(),
        queue,
        out_tx.clone(),
    )));

    if let Ok(mut guard) = tracker.lock() {
        guard.activate_item(0, input_file.display().to_string());
    }

    log::info!(
        "Writing {} RPMB sectors to {} starting at sector {} <- {}",
        sectors,
        region.short_label(),
        start_sector,
        input_file.display()
    );

    let mut reader = CancellableReader {
        inner: BufReader::new(file),
        cancel_flag: cancel_flag.clone(),
    };

    let tracker_cb = tracker.clone();
    let res = dev.write_rpmb(
        penumbra_region,
        start_sector,
        sectors,
        &mut reader,
        move |written, _total| {
            if let Ok(mut guard) = tracker_cb.lock() {
                guard.update_item(0, 0, written);
            }
        },
    );

    match res {
        Ok(()) => {
            if let Ok(mut guard) = tracker.lock() {
                guard.mark_done(0, total_bytes);
            }
            let message = format!(
                "Wrote {} RPMB sectors ({}) from {}",
                sectors,
                region.short_label(),
                input_file.display()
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
                log::warn!("RPMB write cancelled.");
                let _ = out_tx.send(WorkerOutput::TransferFinished {
                    message: "RPMB write cancelled.".to_string(),
                    cancelled: true,
                });
            } else {
                let msg = format!("RPMB write failed: {err}");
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

pub fn handle_erase_rpmb(
    dev: &mut Device<'_, PortType>,
    region: RpmbRegionOption,
    start_sector: u32,
    num_sectors: Option<u32>,
    out_tx: &Sender<WorkerOutput>,
    cancel_flag: &Arc<AtomicBool>,
) {
    let penumbra_region = region.to_penumbra();
    let (sectors, total_bytes) =
        match resolve_rpmb_range(dev, penumbra_region, start_sector, num_sectors) {
            Ok(range) => range,
            Err(err) => {
                log::error!("RPMB erase preflight failed: {err}");
                let _ = out_tx.send(WorkerOutput::Error(err));
                return;
            }
        };

    cancel_flag.store(false, Ordering::SeqCst);

    let detail = format!(
        "RPMB {} | start sector {} | {} sectors",
        region.short_label(),
        start_sector,
        sectors
    );
    let queue = vec![QueueItem {
        name: format!("RPMB {} ({} sectors)", region.short_label(), sectors),
        address: start_sector as u64 * RPMB_FRAME_DATA_SZ as u64,
        size: total_bytes,
        status: QueueItemStatus::Queued,
        written: 0,
    }];

    let tracker = Arc::new(std::sync::Mutex::new(TransferTracker::start(
        "Erasing RPMB",
        detail.clone(),
        queue,
        out_tx.clone(),
    )));

    if let Ok(mut guard) = tracker.lock() {
        guard.activate_item(0, detail);
    }

    log::info!(
        "Erasing {} RPMB sectors in {} starting at sector {}",
        sectors,
        region.short_label(),
        start_sector
    );

    let tracker_cb = tracker.clone();
    let res = dev.erase_rpmb(
        penumbra_region,
        start_sector,
        sectors,
        move |written, _total| {
            if let Ok(mut guard) = tracker_cb.lock() {
                guard.update_item(0, 0, written);
            }
        },
    );

    match res {
        Ok(()) => {
            if let Ok(mut guard) = tracker.lock() {
                guard.mark_done(0, total_bytes);
            }
            let message = format!(
                "Erased {} RPMB sectors in {}.",
                sectors,
                region.short_label()
            );
            log::info!("{message}");
            let _ = out_tx.send(WorkerOutput::TransferFinished {
                message,
                cancelled: false,
            });
        }
        Err(err) => {
            let msg = format!("RPMB erase failed: {err}");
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
