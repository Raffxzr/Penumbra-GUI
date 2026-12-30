// SPDX-License-Identifier: AGPL-3.0-or-later

#![allow(dead_code)]

use std::sync::mpsc::Sender;

use penumbra::Device;
use penumbra::port::PortType;

use crate::models::{BootloaderAction, DevInfoView};
use crate::worker::protocol::WorkerOutput;

pub fn handle_set_bootloader_lock(
    dev: &mut Device<'_, PortType>,
    action: BootloaderAction,
    out_tx: &Sender<WorkerOutput>,
) {
    let verb = match action {
        BootloaderAction::Unlock => "Unlocking",
        BootloaderAction::Lock => "Locking",
    };
    log::info!("{verb} bootloader (seccfg)...");

    match dev.set_seccfg_lock_state(action.to_lock_state()) {
        Ok(()) => {
            let message = match action {
                BootloaderAction::Unlock => {
                    "Bootloader unlocked (seccfg updated).".to_string()
                }
                BootloaderAction::Lock => "Bootloader locked (seccfg updated).".to_string(),
            };
            log::info!("{message}");
            let _ = out_tx.send(WorkerOutput::BootloaderLockUpdated { action, message });
        }
        Err(err) => {
            let msg = format!("{} failed: {err}", action.label());
            log::error!("{msg}");
            let _ = out_tx.send(WorkerOutput::Error(msg));
        }
    }
}

pub fn handle_refresh_storage_info(
    dev: &mut Device<'_, PortType>,
    out_tx: &Sender<WorkerOutput>,
) {
    let storage = dev.get_storage();
    let devinfo = DevInfoView::from_devinfo(&dev.devinfo().data(), storage.as_ref());
    log::info!(
        "Refreshed storage info: {}",
        devinfo
            .storage
            .as_ref()
            .map(|s| s.summary_line())
            .unwrap_or_else(|| "Unavailable".to_string())
    );
    let _ = out_tx.send(WorkerOutput::DeviceInfoUpdated(devinfo));
}
