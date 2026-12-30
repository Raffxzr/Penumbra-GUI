// SPDX-License-Identifier: AGPL-3.0-or-later

#![allow(dead_code)]

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Sender;

use penumbra::hacc::{BootControl, OFFSET_SLOT_SUFFIX, TryWrite};
use penumbra::port::PortType;
use penumbra::{Device, Partition};

use crate::models::{
    BootSlotOption,
    PartitionRow,
    QueueItem,
    QueueItemStatus,
    format_pgpt_dump,
};
use crate::worker::partitions::{TransferTracker, reload_partitions};
use crate::worker::protocol::WorkerOutput;

pub fn handle_get_active_slot(dev: &mut Device<'_, PortType>, out_tx: &Sender<WorkerOutput>) {
    match dev.get_bootctrl() {
        Ok(bootctrl) => {
            let slot = BootSlotOption::from_boot_partition(bootctrl.get_active_slot());
            let message = format!("Active boot slot: {}", slot.label());
            log::info!("{message}");
            let _ = out_tx.send(WorkerOutput::ActiveSlotResult {
                slot: Some(slot),
                message,
            });
        }
        Err(err) => {
            let message = format!("Boot control unavailable (device may not support A/B slots): {err}");
            log::warn!("{message}");
            let _ = out_tx.send(WorkerOutput::ActiveSlotResult {
                slot: None,
                message,
            });
        }
    }
}

pub fn handle_set_active_slot(
    dev: &mut Device<'_, PortType>,
    target_slot: BootSlotOption,
    out_tx: &Sender<WorkerOutput>,
) {
    let mut bootctrl = match dev.get_bootctrl() {
        Ok(ctrl) => ctrl,
        Err(err) => {
            let msg = format!("Cannot read boot control (A/B slots unsupported): {err}");
            log::error!("{msg}");
            let _ = out_tx.send(WorkerOutput::Error(msg));
            return;
        }
    };

    let target_part = target_slot.to_boot_partition();
    if bootctrl.get_active_slot() == target_part {
        let message = format!("Active boot slot is already {}.", target_slot.label());
        log::info!("{message}");
        let _ = out_tx.send(WorkerOutput::ActiveSlotResult {
            slot: Some(target_slot),
            message,
        });
        return;
    }

    let ctrl_part_name = dev
        .partitions_iter()
        .find(|p| p.name == "misc" || p.name == "para")
        .map(|p| p.name)
        .unwrap_or_else(|| "misc".to_string());

    bootctrl.set_active_slot(target_part);
    let mut new_data = [0u8; OFFSET_SLOT_SUFFIX + size_of::<BootControl>()];
    if let Err(err) = bootctrl.try_write(&mut new_data[OFFSET_SLOT_SUFFIX..]) {
        let msg = format!("Failed to encode BootControl payload: {err}");
        log::error!("{msg}");
        let _ = out_tx.send(WorkerOutput::Error(msg));
        return;
    }

    log::info!(
        "Writing updated active slot ({}) to partition '{ctrl_part_name}'...",
        target_slot.label()
    );
    match dev.write_partition(&ctrl_part_name, new_data.len() as u64, &new_data[..], |_, _| {}) {
        Ok(()) => {
            dev.devinfo().set_bootctrl(bootctrl);
            let message = format!(
                "Active boot slot set to {} (written to '{ctrl_part_name}').",
                target_slot.label()
            );
            log::info!("{message}");
            let _ = out_tx.send(WorkerOutput::ActiveSlotResult {
                slot: Some(target_slot),
                message,
            });
        }
        Err(err) => {
            let msg = format!("Failed to switch active slot to {}: {err}", target_slot.label());
            log::error!("{msg}");
            let _ = out_tx.send(WorkerOutput::Error(msg));
        }
    }
}

pub fn handle_dump_pgpt(
    dev: &mut Device<'_, PortType>,
    all_partitions: &mut Vec<Partition>,
    out_tx: &Sender<WorkerOutput>,
) {
    dev.devinfo().set_partitions(vec![]);
    *all_partitions = dev.partitions();
    let rows: Vec<PartitionRow> = all_partitions
        .iter()
        .map(PartitionRow::from_partition)
        .collect();
    let dump = format_pgpt_dump(&rows);
    log::info!("Dumped PGPT table ({} partitions).", rows.len());
    let _ = out_tx.send(WorkerOutput::PgptDumpResult {
        partitions: rows,
        dump,
    });
}

pub fn handle_format_partition(
    dev: &mut Device<'_, PortType>,
    all_partitions: &mut Vec<Partition>,
    partition_name: &str,
    out_tx: &Sender<WorkerOutput>,
    cancel_flag: &Arc<AtomicBool>,
) {
    let trimmed = partition_name.trim();
    if trimmed.is_empty() {
        let _ = out_tx.send(WorkerOutput::Error(
            "Partition name cannot be empty.".to_string(),
        ));
        return;
    }

    let Some(part) = dev.get_partition_active(trimmed) else {
        let _ = out_tx.send(WorkerOutput::Error(format!(
            "Partition '{trimmed}' not found on device."
        )));
        return;
    };

    cancel_flag.store(false, Ordering::SeqCst);

    let queue = vec![QueueItem {
        name: part.name.clone(),
        address: part.address,
        size: part.size,
        status: QueueItemStatus::Queued,
        written: 0,
    }];
    let tracker = Arc::new(std::sync::Mutex::new(TransferTracker::start(
        "Formatting Partition",
        format!("{} (0x{:012X})", part.name, part.address),
        queue,
        out_tx.clone(),
    )));

    if let Ok(mut guard) = tracker.lock() {
        guard.activate_item(0, format!("{} (0x{:012X})", part.name, part.address));
    }

    log::info!(
        "Formatting partition '{}' (0x{:X} bytes)...",
        part.name,
        part.size
    );

    let tracker_cb = tracker.clone();
    let res = dev.erase_partition(&part.name, move |written, _| {
        if let Ok(mut guard) = tracker_cb.lock() {
            guard.update_item(0, 0, written);
        }
    });

    match res {
        Ok(()) => {
            if let Ok(mut guard) = tracker.lock() {
                guard.mark_done(0, part.size);
            }
            reload_partitions(dev, all_partitions, out_tx);
            let message = format!("Formatted partition '{}'.", part.name);
            log::info!("{message}");
            let _ = out_tx.send(WorkerOutput::TransferFinished {
                message,
                cancelled: false,
            });
        }
        Err(err) => {
            let msg = format!("Format failed on '{}': {err}", part.name);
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
