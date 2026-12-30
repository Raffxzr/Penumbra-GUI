// SPDX-License-Identifier: AGPL-3.0-or-later

#![allow(dead_code)]

use std::fs::File;
use std::io::{self, BufReader, BufWriter, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Sender;
use std::time::{Duration, Instant};

use penumbra::port::PortType;
use penumbra::{Device, Partition};

use crate::models::{PartitionRow, QueueItem, QueueItemStatus, TransferProgress};
use crate::worker::protocol::{PartitionWritePlan, WorkerOutput};

const PROGRESS_EMIT_INTERVAL: Duration = Duration::from_millis(80);

pub(crate) struct CancellableReader<R> {
    pub(crate) inner: R,
    pub(crate) cancel_flag: Arc<AtomicBool>,
}

impl<R: Read> Read for CancellableReader<R> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if self.cancel_flag.load(Ordering::Relaxed) {
            return Err(io::Error::other("Operation cancelled by user"));
        }
        self.inner.read(buf)
    }
}

pub(crate) struct CancellableWriter<W> {
    pub(crate) inner: W,
    pub(crate) cancel_flag: Arc<AtomicBool>,
}

impl<W: Write> Write for CancellableWriter<W> {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        if self.cancel_flag.load(Ordering::Relaxed) {
            return Err(io::Error::other("Operation cancelled by user"));
        }
        self.inner.write(buf)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.inner.flush()
    }
}

pub(crate) struct TransferTracker {
    progress: TransferProgress,
    started_at: Instant,
    last_emit: Instant,
    out_tx: Sender<WorkerOutput>,
}

impl TransferTracker {
    pub(crate) fn start(
        operation_title: impl Into<String>,
        detail_path: impl Into<String>,
        queue: Vec<QueueItem>,
        out_tx: Sender<WorkerOutput>,
    ) -> Self {
        let total_bytes = queue.iter().map(|item| item.size).sum();
        let total_items = queue.len();
        let progress = TransferProgress {
            operation_title: operation_title.into(),
            detail_path: detail_path.into(),
            written_bytes: 0,
            total_bytes,
            speed_bytes_per_sec: 0.0,
            elapsed_secs: 0.0,
            current_index: 0,
            total_items,
            cancelling: false,
            queue,
        };
        let _ = out_tx.send(WorkerOutput::TransferStarted(progress.clone()));
        let now = Instant::now();
        Self {
            progress,
            started_at: now,
            last_emit: now,
            out_tx,
        }
    }

    pub(crate) fn activate_item(&mut self, idx: usize, detail_path: String) {
        self.progress.current_index = idx;
        self.progress.detail_path = detail_path;
        if let Some(item) = self.progress.queue.get_mut(idx) {
            item.status = QueueItemStatus::Active;
        }
        self.emit(true);
    }

    pub(crate) fn update_item(&mut self, idx: usize, completed_before: u64, item_written: u64) {
        if let Some(item) = self.progress.queue.get_mut(idx) {
            item.written = item_written.min(item.size);
        }
        self.progress.written_bytes = (completed_before + item_written).min(self.progress.total_bytes);
        self.emit(false);
    }

    pub(crate) fn mark_done(&mut self, idx: usize, completed_total: u64) {
        if let Some(item) = self.progress.queue.get_mut(idx) {
            item.written = item.size;
            item.status = QueueItemStatus::Done;
        }
        self.progress.written_bytes = completed_total.min(self.progress.total_bytes);
        self.emit(true);
    }

    pub(crate) fn mark_cancelled(&mut self, from_idx: usize) {
        self.progress.cancelling = true;
        for item in self.progress.queue.iter_mut().skip(from_idx) {
            item.status = QueueItemStatus::Cancelled;
        }
        self.emit(true);
    }

    pub(crate) fn mark_failed(&mut self, idx: usize, err: &str) {
        if let Some(item) = self.progress.queue.get_mut(idx) {
            item.status = QueueItemStatus::Failed(err.to_string());
        }
        self.emit(true);
    }

    fn emit(&mut self, force: bool) {
        let now = Instant::now();
        if !force && now.saturating_duration_since(self.last_emit) < PROGRESS_EMIT_INTERVAL {
            return;
        }
        let elapsed = now.saturating_duration_since(self.started_at).as_secs_f64();
        self.progress.elapsed_secs = elapsed;
        self.progress.speed_bytes_per_sec = if elapsed > 0.05 {
            self.progress.written_bytes as f64 / elapsed
        } else {
            0.0
        };
        self.last_emit = now;
        let _ = self.out_tx.send(WorkerOutput::TransferUpdated(self.progress.clone()));
    }
}

fn resolve_partitions(all: &[Partition], names: &[String]) -> Vec<Partition> {
    names
        .iter()
        .filter_map(|name| {
            all.iter()
                .find(|p| p.name.eq_ignore_ascii_case(name) && p.size > 0)
                .cloned()
        })
        .collect()
}

fn image_transfer_size(path: &Path, partition: &Partition) -> io::Result<u64> {
    let size = std::fs::metadata(path)?.len();
    Ok(size.min(partition.size))
}

pub(crate) fn reload_partitions(
    dev: &mut Device<'_, PortType>,
    partitions: &mut Vec<Partition>,
    out_tx: &Sender<WorkerOutput>,
) {
    dev.devinfo().set_partitions(vec![]);
    *partitions = dev.partitions();
    let rows = partitions
        .iter()
        .map(PartitionRow::from_partition)
        .collect::<Vec<_>>();
    let _ = out_tx.send(WorkerOutput::PartitionsUpdated(rows));
}

pub fn handle_read_partitions(
    dev: &mut Device<'_, PortType>,
    all_partitions: &[Partition],
    names: &[String],
    output_dir: &Path,
    out_tx: &Sender<WorkerOutput>,
    cancel_flag: &Arc<AtomicBool>,
) {
    let targets = resolve_partitions(all_partitions, names);
    if targets.is_empty() {
        let _ = out_tx.send(WorkerOutput::Error(
            "No readable non-empty partitions selected.".to_string(),
        ));
        return;
    }

    run_read_batch(
        dev,
        &targets,
        output_dir,
        "Reading Partitions",
        out_tx,
        cancel_flag,
    );
}

pub fn handle_dump_all_partitions(
    dev: &mut Device<'_, PortType>,
    all_partitions: &[Partition],
    output_dir: &Path,
    out_tx: &Sender<WorkerOutput>,
    cancel_flag: &Arc<AtomicBool>,
) {
    // Skip userdata by default to match antumbra TUI behavior; users can still
    // dump userdata explicitly via Read Selected.
    let targets: Vec<Partition> = all_partitions
        .iter()
        .filter(|p| p.name != "userdata" && p.size > 0)
        .cloned()
        .collect();

    if targets.is_empty() {
        let _ = out_tx.send(WorkerOutput::Error(
            "No dumpable partitions found in GPT table.".to_string(),
        ));
        return;
    }

    run_read_batch(
        dev,
        &targets,
        output_dir,
        "Dumping All Partitions (excluding userdata)",
        out_tx,
        cancel_flag,
    );
}

fn run_read_batch(
    dev: &mut Device<'_, PortType>,
    targets: &[Partition],
    output_dir: &Path,
    title: &str,
    out_tx: &Sender<WorkerOutput>,
    cancel_flag: &Arc<AtomicBool>,
) {
    cancel_flag.store(false, Ordering::SeqCst);

    let queue = targets
        .iter()
        .map(|p| QueueItem {
            name: p.name.clone(),
            address: p.address,
            size: p.size,
            status: QueueItemStatus::Queued,
            written: 0,
        })
        .collect();

    let tracker = Arc::new(std::sync::Mutex::new(TransferTracker::start(
        title,
        output_dir.display().to_string(),
        queue,
        out_tx.clone(),
    )));

    let mut completed_before: u64 = 0;

    for (idx, partition) in targets.iter().enumerate() {
        if cancel_flag.load(Ordering::SeqCst) {
            if let Ok(mut guard) = tracker.lock() {
                guard.mark_cancelled(idx);
            }
            let _ = out_tx.send(WorkerOutput::TransferFinished {
                message: "Partition read cancelled.".to_string(),
                cancelled: true,
            });
            return;
        }

        let output_path = output_dir.join(format!("{}.bin", partition.name));
        if let Ok(mut guard) = tracker.lock() {
            guard.activate_item(idx, output_path.display().to_string());
        }

        log::info!(
            "Reading partition '{}' ({} bytes) -> {}",
            partition.name,
            partition.size,
            output_path.display()
        );

        let file = match File::create(&output_path) {
            Ok(f) => f,
            Err(err) => {
                let msg = format!("Failed to create {}: {err}", output_path.display());
                if let Ok(mut guard) = tracker.lock() {
                    guard.mark_failed(idx, &msg);
                }
                let _ = out_tx.send(WorkerOutput::Error(msg.clone()));
                let _ = out_tx.send(WorkerOutput::TransferFinished {
                    message: msg,
                    cancelled: false,
                });
                return;
            }
        };

        let mut writer = CancellableWriter {
            inner: BufWriter::new(file),
            cancel_flag: cancel_flag.clone(),
        };

        let tracker_cb = tracker.clone();
        let res = dev.read_partition(&partition.name, &mut writer, move |written, _total| {
            if let Ok(mut guard) = tracker_cb.lock() {
                guard.update_item(idx, completed_before, written);
            }
        });

        match res {
            Ok(()) => {
                completed_before += partition.size;
                if let Ok(mut guard) = tracker.lock() {
                    guard.mark_done(idx, completed_before);
                }
            }
            Err(err) => {
                let was_cancelled = cancel_flag.load(Ordering::SeqCst);
                if was_cancelled {
                    let _ = std::fs::remove_file(&output_path);
                    if let Ok(mut guard) = tracker.lock() {
                        guard.mark_cancelled(idx);
                    }
                    log::warn!("Read cancelled on partition '{}'.", partition.name);
                    let _ = out_tx.send(WorkerOutput::TransferFinished {
                        message: format!("Cancelled while reading '{}'.", partition.name),
                        cancelled: true,
                    });
                } else {
                    let msg = format!("Read failed on '{}': {err}", partition.name);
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

    let message = format!(
        "Read {} partition(s) to {}",
        targets.len(),
        output_dir.display()
    );
    log::info!("{message}");
    let _ = out_tx.send(WorkerOutput::TransferFinished {
        message,
        cancelled: false,
    });
}

pub fn handle_write_partitions(
    dev: &mut Device<'_, PortType>,
    all_partitions: &mut Vec<Partition>,
    plans: &[PartitionWritePlan],
    out_tx: &Sender<WorkerOutput>,
    cancel_flag: &Arc<AtomicBool>,
) {
    let mut resolved: Vec<(Partition, PathBuf, u64)> = Vec::new();
    for plan in plans {
        let Some(part) = all_partitions
            .iter()
            .find(|p| p.name.eq_ignore_ascii_case(&plan.partition_name) && p.size > 0)
            .cloned()
        else {
            let _ = out_tx.send(WorkerOutput::Error(format!(
                "Partition '{}' not found in GPT table.",
                plan.partition_name
            )));
            return;
        };

        let size = match image_transfer_size(&plan.image_path, &part) {
            Ok(sz) => sz,
            Err(err) => {
                let _ = out_tx.send(WorkerOutput::Error(format!(
                    "Cannot read {}: {err}",
                    plan.image_path.display()
                )));
                return;
            }
        };
        resolved.push((part, plan.image_path.clone(), size));
    }

    run_write_batch(
        dev,
        all_partitions,
        &resolved,
        "Flashing Partitions",
        out_tx,
        cancel_flag,
    );
}

pub fn handle_write_all_partitions(
    dev: &mut Device<'_, PortType>,
    all_partitions: &mut Vec<Partition>,
    input_dir: &Path,
    out_tx: &Sender<WorkerOutput>,
    cancel_flag: &Arc<AtomicBool>,
) {
    let mut resolved: Vec<(Partition, PathBuf, u64)> = Vec::new();

    for partition in all_partitions.iter().filter(|p| p.size > 0) {
        let candidate = input_dir.join(format!("{}.bin", partition.name));
        if !candidate.exists() {
            continue;
        }
        match image_transfer_size(&candidate, partition) {
            Ok(size) => resolved.push((partition.clone(), candidate, size)),
            Err(err) => {
                log::warn!("Skipping '{}' ({}): {err}", partition.name, candidate.display());
            }
        }
    }

    if resolved.is_empty() {
        let _ = out_tx.send(WorkerOutput::Error(format!(
            "No matching <partition>.bin files found in {}",
            input_dir.display()
        )));
        return;
    }

    run_write_batch(
        dev,
        all_partitions,
        &resolved,
        "Flashing All Matching Partitions",
        out_tx,
        cancel_flag,
    );
}

fn run_write_batch(
    dev: &mut Device<'_, PortType>,
    all_partitions: &mut Vec<Partition>,
    resolved: &[(Partition, PathBuf, u64)],
    title: &str,
    out_tx: &Sender<WorkerOutput>,
    cancel_flag: &Arc<AtomicBool>,
) {
    cancel_flag.store(false, Ordering::SeqCst);

    let queue = resolved
        .iter()
        .map(|(p, _, size)| QueueItem {
            name: p.name.clone(),
            address: p.address,
            size: *size,
            status: QueueItemStatus::Queued,
            written: 0,
        })
        .collect();

    let first_path = resolved
        .first()
        .map(|(_, path, _)| path.display().to_string())
        .unwrap_or_default();

    let tracker = Arc::new(std::sync::Mutex::new(TransferTracker::start(
        title,
        first_path,
        queue,
        out_tx.clone(),
    )));

    let mut completed_before: u64 = 0;
    let mut wrote_any = false;

    for (idx, (partition, path, size)) in resolved.iter().enumerate() {
        if cancel_flag.load(Ordering::SeqCst) {
            if let Ok(mut guard) = tracker.lock() {
                guard.mark_cancelled(idx);
            }
            if wrote_any {
                reload_partitions(dev, all_partitions, out_tx);
            }
            let _ = out_tx.send(WorkerOutput::TransferFinished {
                message: "Partition write cancelled.".to_string(),
                cancelled: true,
            });
            return;
        }

        if let Ok(mut guard) = tracker.lock() {
            guard.activate_item(idx, path.display().to_string());
        }

        log::info!(
            "Flashing partition '{}' ({} bytes) <- {}",
            partition.name,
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
        let res = dev.write_partition(&partition.name, *size, &mut reader, move |written, _total| {
            if let Ok(mut guard) = tracker_cb.lock() {
                guard.update_item(idx, completed_before, written);
            }
        });

        match res {
            Ok(()) => {
                wrote_any = true;
                completed_before += *size;
                if let Ok(mut guard) = tracker.lock() {
                    guard.mark_done(idx, completed_before);
                }
            }
            Err(err) => {
                let was_cancelled = cancel_flag.load(Ordering::SeqCst);
                if wrote_any {
                    reload_partitions(dev, all_partitions, out_tx);
                }
                if was_cancelled {
                    if let Ok(mut guard) = tracker.lock() {
                        guard.mark_cancelled(idx);
                    }
                    log::warn!("Write cancelled on partition '{}'.", partition.name);
                    let _ = out_tx.send(WorkerOutput::TransferFinished {
                        message: format!("Cancelled while flashing '{}'.", partition.name),
                        cancelled: true,
                    });
                } else {
                    let msg = format!("Write failed on '{}': {err}", partition.name);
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

    if wrote_any {
        reload_partitions(dev, all_partitions, out_tx);
    }

    let message = format!("Flashed {} partition(s) successfully.", resolved.len());
    log::info!("{message}");
    let _ = out_tx.send(WorkerOutput::TransferFinished {
        message,
        cancelled: false,
    });
}

pub fn handle_erase_partitions(
    dev: &mut Device<'_, PortType>,
    all_partitions: &mut Vec<Partition>,
    names: &[String],
    out_tx: &Sender<WorkerOutput>,
    cancel_flag: &Arc<AtomicBool>,
) {
    let targets = resolve_partitions(all_partitions, names);
    if targets.is_empty() {
        let _ = out_tx.send(WorkerOutput::Error(
            "No erasable non-empty partitions selected.".to_string(),
        ));
        return;
    }

    cancel_flag.store(false, Ordering::SeqCst);

    let queue = targets
        .iter()
        .map(|p| QueueItem {
            name: p.name.clone(),
            address: p.address,
            size: p.size,
            status: QueueItemStatus::Queued,
            written: 0,
        })
        .collect();

    let tracker = Arc::new(std::sync::Mutex::new(TransferTracker::start(
        "Erasing Partitions",
        format!("{} target partition(s)", targets.len()),
        queue,
        out_tx.clone(),
    )));

    let mut completed_before: u64 = 0;
    let mut erased_any = false;

    for (idx, partition) in targets.iter().enumerate() {
        if cancel_flag.load(Ordering::SeqCst) {
            if let Ok(mut guard) = tracker.lock() {
                guard.mark_cancelled(idx);
            }
            if erased_any {
                reload_partitions(dev, all_partitions, out_tx);
            }
            let _ = out_tx.send(WorkerOutput::TransferFinished {
                message: "Partition erase cancelled.".to_string(),
                cancelled: true,
            });
            return;
        }

        if let Ok(mut guard) = tracker.lock() {
            guard.activate_item(
                idx,
                format!("{} (0x{:012X})", partition.name, partition.address),
            );
        }

        log::info!(
            "Erasing partition '{}' at 0x{:012X} ({} bytes)",
            partition.name,
            partition.address,
            partition.size
        );

        let tracker_cb = tracker.clone();
        let res = dev.erase_partition(&partition.name, move |written, _total| {
            if let Ok(mut guard) = tracker_cb.lock() {
                guard.update_item(idx, completed_before, written);
            }
        });

        match res {
            Ok(()) => {
                erased_any = true;
                completed_before += partition.size;
                if let Ok(mut guard) = tracker.lock() {
                    guard.mark_done(idx, completed_before);
                }
            }
            Err(err) => {
                if erased_any {
                    reload_partitions(dev, all_partitions, out_tx);
                }
                let msg = format!("Erase failed on '{}': {err}", partition.name);
                if let Ok(mut guard) = tracker.lock() {
                    guard.mark_failed(idx, &msg);
                }
                log::error!("{msg}");
                let _ = out_tx.send(WorkerOutput::Error(msg.clone()));
                let _ = out_tx.send(WorkerOutput::TransferFinished {
                    message: msg,
                    cancelled: false,
                });
                return;
            }
        }
    }

    if erased_any {
        reload_partitions(dev, all_partitions, out_tx);
    }

    let message = format!("Erased {} partition(s) successfully.", targets.len());
    log::info!("{message}");
    let _ = out_tx.send(WorkerOutput::TransferFinished {
        message,
        cancelled: false,
    });
}
