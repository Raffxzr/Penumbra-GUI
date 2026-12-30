// SPDX-License-Identifier: AGPL-3.0-or-later

#![allow(dead_code)]

use std::fs::File;
use std::io::BufReader;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Sender;

use penumbra::port::PortType;
use penumbra::{Device, Partition};

use crate::models::{QueueItem, QueueItemStatus};
use crate::worker::partitions::{CancellableReader, TransferTracker, reload_partitions};
use crate::worker::protocol::{ScatterFlashItem, WorkerOutput};

pub fn handle_flash_scatter_items(
    dev: &mut Device<'_, PortType>,
    all_partitions: &mut Vec<Partition>,
    items: &[ScatterFlashItem],
    out_tx: &Sender<WorkerOutput>,
    cancel_flag: &Arc<AtomicBool>,
) {
    if items.is_empty() {
        let _ = out_tx.send(WorkerOutput::Error(
            "No scatter partitions selected to flash.".to_string(),
        ));
        return;
    }

    let mut resolved: Vec<(String, u64, PathBuf, u64)> = Vec::with_capacity(items.len());
    for item in items {
        let file_len = match std::fs::metadata(&item.image_path) {
            Ok(meta) if meta.is_file() => meta.len(),
            Ok(_) => {
                let _ = out_tx.send(WorkerOutput::Error(format!(
                    "Scatter image path is not a regular file: {}",
                    item.image_path.display()
                )));
                return;
            }
            Err(err) => {
                let _ = out_tx.send(WorkerOutput::Error(format!(
                    "Cannot read scatter image {}: {err}",
                    item.image_path.display()
                )));
                return;
            }
        };

        let gpt_part = all_partitions
            .iter()
            .find(|p| p.name.eq_ignore_ascii_case(&item.partition_name) && p.size > 0);
        let transfer_size = match gpt_part {
            Some(part) => file_len.min(part.size),
            None => file_len,
        };
        let address = gpt_part.map(|p| p.address).unwrap_or(item.address);

        resolved.push((
            item.partition_name.clone(),
            address,
            item.image_path.clone(),
            transfer_size,
        ));
    }

    cancel_flag.store(false, Ordering::SeqCst);

    let queue = resolved
        .iter()
        .map(|(name, addr, _, size)| QueueItem {
            name: name.clone(),
            address: *addr,
            size: *size,
            status: QueueItemStatus::Queued,
            written: 0,
        })
        .collect();

    let first_path = resolved
        .first()
        .map(|(_, _, path, _)| path.display().to_string())
        .unwrap_or_default();

    let tracker = Arc::new(std::sync::Mutex::new(TransferTracker::start(
        "Flashing Scatter Firmware",
        first_path,
        queue,
        out_tx.clone(),
    )));

    let mut completed_before: u64 = 0;
    let mut flashed_any = false;

    for (idx, (part_name, _, path, size)) in resolved.iter().enumerate() {
        if cancel_flag.load(Ordering::SeqCst) {
            if let Ok(mut guard) = tracker.lock() {
                guard.mark_cancelled(idx);
            }
            if flashed_any {
                reload_partitions(dev, all_partitions, out_tx);
            }
            let _ = out_tx.send(WorkerOutput::TransferFinished {
                message: "Scatter flash cancelled.".to_string(),
                cancelled: true,
            });
            return;
        }

        if let Ok(mut guard) = tracker.lock() {
            guard.activate_item(idx, path.display().to_string());
        }

        log::info!(
            "Scatter flashing '{}' ({} bytes) <- {}",
            part_name,
            size,
            path.display()
        );

        let file = match File::open(path) {
            Ok(f) => f,
            Err(err) => {
                let msg = format!("Failed to open {}: {err}", path.display());
                if let Ok(mut guard) = tracker.lock() {
                    guard.mark_failed(idx, &msg);
                }
                if flashed_any {
                    reload_partitions(dev, all_partitions, out_tx);
                }
                let _ = out_tx.send(WorkerOutput::Error(msg.clone()));
                let _ = out_tx.send(WorkerOutput::TransferFinished {
                    message: msg,
                    cancelled: false,
                });
                return;
            }
        };

        let mut reader = CancellableReader {
            inner: BufReader::new(file),
            cancel_flag: cancel_flag.clone(),
        };

        let tracker_cb = tracker.clone();
        let res = dev.write_partition(part_name, *size, &mut reader, move |written, _total| {
            if let Ok(mut guard) = tracker_cb.lock() {
                guard.update_item(idx, completed_before, written);
            }
        });

        match res {
            Ok(()) => {
                flashed_any = true;
                completed_before += *size;
                if let Ok(mut guard) = tracker.lock() {
                    guard.mark_done(idx, completed_before);
                }
            }
            Err(err) => {
                let was_cancelled = cancel_flag.load(Ordering::SeqCst);
                if flashed_any {
                    reload_partitions(dev, all_partitions, out_tx);
                }
                if was_cancelled {
                    if let Ok(mut guard) = tracker.lock() {
                        guard.mark_cancelled(idx);
                    }
                    log::warn!("Scatter flash cancelled on partition '{part_name}'.");
                    let _ = out_tx.send(WorkerOutput::TransferFinished {
                        message: format!("Cancelled while flashing '{part_name}'."),
                        cancelled: true,
                    });
                } else {
                    let msg = format!("Scatter flash failed on '{part_name}': {err}");
                    if let Ok(mut guard) = tracker.lock() {
                        guard.mark_failed(idx, &msg);
                    }
                    log::error!("{msg}");
                    let _ = out_tx.send(WorkerOutput::Error(msg.clone()));
                    let _ = out_tx.send(WorkerOutput::TransferFinished {
                        message: msg,
                        cancelled: false,
                    });
                }
                return;
            }
        }
    }

    if flashed_any {
        reload_partitions(dev, all_partitions, out_tx);
    }

    let message = format!(
        "Scatter flash completed ({} partition(s)).",
        resolved.len()
    );
    log::info!("{message}");
    let _ = out_tx.send(WorkerOutput::TransferFinished {
        message,
        cancelled: false,
    });
}
