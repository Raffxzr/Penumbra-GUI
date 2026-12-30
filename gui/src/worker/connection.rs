// SPDX-License-Identifier: AGPL-3.0-or-later

#![allow(dead_code)]

use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::thread;
use std::time::Duration;

use penumbra::activity::DeviceActivity;
use penumbra::hacc::{Da, Preloader, TryRead};
use penumbra::port::{MtkPort, PortType};
use penumbra::{Device, DeviceBuilder, Partition};

use crate::logger::{DA_LOG_FILE, build_usb_da_logger};
use crate::models::{DevInfoView, DeviceConnectionState, PartitionRow};
use crate::worker::bootloader::{handle_refresh_storage_info, handle_set_bootloader_lock};
use crate::worker::low_level::{
    handle_boot_preloader,
    handle_crash_to_brom,
    handle_patch_da_file,
    handle_read_device_keys,
    handle_read_efuses,
    handle_write_efuses,
    handle_xflash_rsc,
};
use crate::worker::memory::{
    handle_peek_memory,
    handle_peek_register32,
    handle_poke_memory,
    handle_poke_register32,
};
use crate::worker::offset_flash::{handle_erase_offset, handle_read_offset, handle_write_offset};
use crate::worker::partitions::{
    handle_dump_all_partitions,
    handle_erase_partitions,
    handle_read_partitions,
    handle_write_all_partitions,
    handle_write_partitions,
};
use crate::worker::protocol::{ConnectRequest, WorkerInput, WorkerOutput};
use crate::worker::rpmb::{handle_erase_rpmb, handle_read_rpmb, handle_write_rpmb};
use crate::worker::scatter::handle_flash_scatter_items;
use crate::worker::storage_tools::{
    handle_dump_pgpt,
    handle_format_partition,
    handle_get_active_slot,
    handle_set_active_slot,
};

const PORT_POLL_INTERVAL: Duration = Duration::from_millis(120);
const DEVICE_PROBE_INTERVAL: Duration = Duration::from_secs(1);

#[derive(Clone)]
pub struct WorkerHandle {
    cmd_tx: Sender<WorkerInput>,
    cancel_flag: Arc<AtomicBool>,
}

impl WorkerHandle {
    pub fn send(&self, input: WorkerInput) {
        if matches!(input, WorkerInput::Cancel | WorkerInput::Disconnect) {
            self.cancel_flag.store(true, Ordering::SeqCst);
        } else if matches!(input, WorkerInput::Connect(_)) {
            self.cancel_flag.store(false, Ordering::SeqCst);
        }
        let _ = self.cmd_tx.send(input);
    }

    pub fn cancel(&self) {
        self.cancel_flag.store(true, Ordering::SeqCst);
        let _ = self.cmd_tx.send(WorkerInput::Cancel);
    }
}

pub fn spawn_worker() -> (WorkerHandle, Receiver<WorkerOutput>) {
    let (cmd_tx, cmd_rx) = mpsc::channel::<WorkerInput>();
    let (out_tx, out_rx) = mpsc::channel::<WorkerOutput>();
    let cancel_flag = Arc::new(AtomicBool::new(false));
    let worker_cancel = cancel_flag.clone();

    thread::Builder::new()
        .name("penumbra-device-worker".to_string())
        .spawn(move || worker_main_loop(cmd_rx, out_tx, worker_cancel))
        .expect("failed to spawn penumbra device worker thread");

    (WorkerHandle { cmd_tx, cancel_flag }, out_rx)
}

fn worker_main_loop(
    cmd_rx: Receiver<WorkerInput>,
    out_tx: Sender<WorkerOutput>,
    cancel_flag: Arc<AtomicBool>,
) {
    while let Ok(cmd) = cmd_rx.recv() {
        match cmd {
            WorkerInput::Connect(req) => {
                cancel_flag.store(false, Ordering::SeqCst);
                run_device_session(req, &cmd_rx, &out_tx, &cancel_flag);
            }
            WorkerInput::PatchDaFile {
                input_path,
                output_path,
            } => {
                handle_patch_da_file(&input_path, &output_path, &out_tx);
            }
            WorkerInput::CrashToBrom {
                backend,
                vid,
                pid,
                exploit,
            } => {
                handle_crash_to_brom(backend, vid, pid, exploit, &out_tx);
            }
            WorkerInput::BootPreloader {
                backend,
                vid,
                pid,
                file,
                jump_address,
                raw,
            } => {
                handle_boot_preloader(backend, vid, pid, &file, jump_address, raw, &out_tx);
            }
            _ => {}
        }
    }
}

fn device_is_present(req: &ConnectRequest) -> bool {
    let backend = req.backend.to_penumbra();
    let probe = |vid, pid| matches!(PortType::find_device(vid, pid, backend), Ok(Some(_)));

    probe(req.vid, req.pid) || ((req.vid.is_some() || req.pid.is_some()) && probe(None, None))
}

fn run_device_session(
    req: ConnectRequest,
    cmd_rx: &Receiver<WorkerInput>,
    out_tx: &Sender<WorkerOutput>,
    cancel_flag: &Arc<AtomicBool>,
) {
    if let Err(err) = Da::try_read(&req.da_bytes) {
        let _ = out_tx.send(WorkerOutput::Error(format!(
            "Invalid Download Agent binary: {err}"
        )));
        let _ = out_tx.send(WorkerOutput::Disconnected);
        return;
    }

    if let Some(pl_bytes) = req.preloader_bytes.as_deref()
        && let Err(err) = Preloader::try_read(pl_bytes)
    {
        let _ = out_tx.send(WorkerOutput::Error(format!(
            "Invalid Preloader binary: {err}"
        )));
        let _ = out_tx.send(WorkerOutput::Disconnected);
        return;
    }

    let _ = out_tx.send(WorkerOutput::ConnectionStateChanged(
        DeviceConnectionState::Connecting,
    ));
    let _ = out_tx.send(WorkerOutput::StatusBanner(format!(
        "Waiting for MediaTek BROM/Preloader port ({})...",
        req.backend.short_label()
    )));
    log::info!(
        "Waiting for MTK device on backend {}...",
        req.backend.short_label()
    );

    let mut last_port_error = None;
    let port = loop {
        if cancel_flag.load(Ordering::SeqCst) {
            log::info!("Device connection cancelled by user.");
            let _ = out_tx.send(WorkerOutput::Disconnected);
            return;
        }

        match PortType::find_and_open(req.vid, req.pid, req.backend.to_penumbra()) {
            Ok(Some(port)) => break port,
            Ok(None) => {}
            Err(err) => {
                let message = format!("Waiting for device: {err}");
                if last_port_error.as_ref() != Some(&message) {
                    log::warn!("{message}");
                    let _ = out_tx.send(WorkerOutput::StatusBanner(message.clone()));
                    last_port_error = Some(message);
                }
            }
        }

        match cmd_rx.recv_timeout(PORT_POLL_INTERVAL) {
            Ok(WorkerInput::Cancel | WorkerInput::Disconnect)
            | Err(RecvTimeoutError::Disconnected) => {
                log::info!("Device wait aborted.");
                let _ = out_tx.send(WorkerOutput::Disconnected);
                return;
            }
            _ => {}
        }
    };

    let port_name = port.get_port_name();
    log::info!("Opened MTK port: {port_name}");
    let _ = out_tx.send(WorkerOutput::StatusBanner(format!(
        "Port {port_name} opened, initializing handshake..."
    )));

    let activity_tx = out_tx.clone();
    let activity = DeviceActivity::with_on_change(Box::new(move |act| {
        let _ = activity_tx.send(WorkerOutput::ActivityChanged(act.clone()));
    }));

    let mut builder = DeviceBuilder::new(port)
        .with_da_data(&req.da_bytes)
        .with_log_level(req.da_log_level.to_penumbra())
        .with_usb_log_channel(req.usb_log)
        .with_activity(activity);

    if let Some(pl) = req.preloader_bytes.as_deref() {
        builder = builder.with_preloader(pl);
    }
    if let Some(auth) = req.auth_bytes.as_deref() {
        builder = builder.with_auth(auth);
    }
    if let Some(device_log) = build_usb_da_logger(req.usb_log, Path::new(DA_LOG_FILE)) {
        builder = builder.with_device_log(device_log);
    }

    let mut dev: Device<'_, PortType> = match builder.build() {
        Ok(dev) => dev,
        Err(err) => {
            let _ = out_tx.send(WorkerOutput::Error(format!(
                "Failed to build device session: {err}"
            )));
            let _ = out_tx.send(WorkerOutput::Disconnected);
            return;
        }
    };

    if let Err(err) = dev.init() {
        let _ = out_tx.send(WorkerOutput::Error(format!("Handshake init failed: {err}")));
        let _ = out_tx.send(WorkerOutput::Disconnected);
        return;
    }

    let _ = out_tx.send(WorkerOutput::StatusBanner(
        "Uploading Download Agent and entering DA mode...".to_string(),
    ));
    if let Err(err) = dev.enter_da_mode() {
        let _ = out_tx.send(WorkerOutput::Error(format!(
            "Entering DA mode failed: {err}"
        )));
        let _ = out_tx.send(WorkerOutput::Disconnected);
        return;
    }

    let mut partitions: Vec<Partition> = dev.partitions();
    let storage = dev.get_storage();
    let devinfo = DevInfoView::from_devinfo(&dev.devinfo().data(), storage.as_ref());
    let conn_type = dev.get_connection_type();
    let rows = partitions
        .iter()
        .map(PartitionRow::from_partition)
        .collect::<Vec<_>>();

    log::info!(
        "Connected to {} (HW 0x{:04X}, {} partitions)",
        devinfo.chipset_name,
        devinfo.hw_code,
        rows.len()
    );

    let _ = out_tx.send(WorkerOutput::Connected {
        devinfo,
        partitions: rows,
        port_name,
    });
    let _ = out_tx.send(WorkerOutput::ConnectionStateChanged(
        DeviceConnectionState::Connected(conn_type),
    ));

    loop {
        let cmd = match cmd_rx.recv_timeout(DEVICE_PROBE_INTERVAL) {
            Ok(cmd) => cmd,
            Err(RecvTimeoutError::Timeout) => {
                if device_is_present(&req) {
                    continue;
                }
                log::warn!("Device disconnected from USB port.");
                let _ = out_tx.send(WorkerOutput::Disconnected);
                break;
            }
            Err(RecvTimeoutError::Disconnected) => break,
        };

        match cmd {
            WorkerInput::RefreshPartitions => {
                dev.devinfo().set_partitions(vec![]);
                partitions = dev.partitions();
                let updated = partitions
                    .iter()
                    .map(PartitionRow::from_partition)
                    .collect::<Vec<_>>();
                log::info!("Refreshed GPT table: {} partitions", updated.len());
                let _ = out_tx.send(WorkerOutput::PartitionsUpdated(updated));
            }
            WorkerInput::RefreshStorageInfo => {
                handle_refresh_storage_info(&mut dev, out_tx);
            }
            WorkerInput::ReadPartitions {
                partition_names,
                output_dir,
            } => {
                handle_read_partitions(
                    &mut dev,
                    &partitions,
                    &partition_names,
                    &output_dir,
                    out_tx,
                    cancel_flag,
                );
            }
            WorkerInput::WritePartitions { items } => {
                handle_write_partitions(&mut dev, &mut partitions, &items, out_tx, cancel_flag);
            }
            WorkerInput::ErasePartitions { partition_names } => {
                handle_erase_partitions(
                    &mut dev,
                    &mut partitions,
                    &partition_names,
                    out_tx,
                    cancel_flag,
                );
            }
            WorkerInput::DumpAllPartitions { output_dir } => {
                handle_dump_all_partitions(
                    &mut dev,
                    &partitions,
                    &output_dir,
                    out_tx,
                    cancel_flag,
                );
            }
            WorkerInput::WriteAllPartitions { input_dir } => {
                handle_write_all_partitions(
                    &mut dev,
                    &mut partitions,
                    &input_dir,
                    out_tx,
                    cancel_flag,
                );
            }
            WorkerInput::FlashScatterItems { items } => {
                handle_flash_scatter_items(
                    &mut dev,
                    &mut partitions,
                    &items,
                    out_tx,
                    cancel_flag,
                );
            }
            WorkerInput::ReadRpmb {
                region,
                start_sector,
                num_sectors,
                output_file,
            } => {
                handle_read_rpmb(
                    &mut dev,
                    region,
                    start_sector,
                    num_sectors,
                    &output_file,
                    out_tx,
                    cancel_flag,
                );
            }
            WorkerInput::WriteRpmb {
                region,
                start_sector,
                num_sectors,
                input_file,
            } => {
                handle_write_rpmb(
                    &mut dev,
                    region,
                    start_sector,
                    num_sectors,
                    &input_file,
                    out_tx,
                    cancel_flag,
                );
            }
            WorkerInput::EraseRpmb {
                region,
                start_sector,
                num_sectors,
            } => {
                handle_erase_rpmb(
                    &mut dev,
                    region,
                    start_sector,
                    num_sectors,
                    out_tx,
                    cancel_flag,
                );
            }
            WorkerInput::SetBootloaderLock { action } => {
                handle_set_bootloader_lock(&mut dev, action, out_tx);
            }
            WorkerInput::ReadOffset {
                section,
                address,
                length,
                output_file,
            } => {
                handle_read_offset(
                    &mut dev,
                    section,
                    address,
                    length,
                    &output_file,
                    out_tx,
                    cancel_flag,
                );
            }
            WorkerInput::WriteOffset {
                section,
                address,
                length,
                input_file,
            } => {
                handle_write_offset(
                    &mut dev,
                    &mut partitions,
                    section,
                    address,
                    length,
                    &input_file,
                    out_tx,
                    cancel_flag,
                );
            }
            WorkerInput::EraseOffset {
                section,
                address,
                length,
            } => {
                handle_erase_offset(
                    &mut dev,
                    &mut partitions,
                    section,
                    address,
                    length,
                    out_tx,
                    cancel_flag,
                );
            }
            WorkerInput::PeekMemory {
                address,
                length,
                output_file,
            } => {
                handle_peek_memory(
                    &mut dev,
                    address,
                    length,
                    output_file.as_deref(),
                    out_tx,
                    cancel_flag,
                );
            }
            WorkerInput::PokeMemory {
                address,
                input_file,
            } => {
                handle_poke_memory(&mut dev, address, &input_file, out_tx, cancel_flag);
            }
            WorkerInput::PeekRegister32 { address } => {
                handle_peek_register32(&mut dev, address, out_tx);
            }
            WorkerInput::PokeRegister32 { address, value } => {
                handle_poke_register32(&mut dev, address, value, out_tx);
            }
            WorkerInput::GetActiveSlot => {
                handle_get_active_slot(&mut dev, out_tx);
            }
            WorkerInput::SetActiveSlot(slot) => {
                handle_set_active_slot(&mut dev, slot, out_tx);
            }
            WorkerInput::DumpPgpt => {
                handle_dump_pgpt(&mut dev, &mut partitions, out_tx);
            }
            WorkerInput::FormatPartition { partition } => {
                handle_format_partition(
                    &mut dev,
                    &mut partitions,
                    &partition,
                    out_tx,
                    cancel_flag,
                );
            }
            WorkerInput::ReadDeviceKeys => {
                handle_read_device_keys(&mut dev, out_tx);
            }
            WorkerInput::ReadEfuses { output_file } => {
                handle_read_efuses(&mut dev, &output_file, out_tx);
            }
            WorkerInput::WriteEfuses { input_file } => {
                handle_write_efuses(&mut dev, &input_file, out_tx);
            }
            WorkerInput::XFlashRsc {
                partition,
                input_file,
            } => {
                handle_xflash_rsc(&mut dev, &partition, &input_file, out_tx, cancel_flag);
            }
            WorkerInput::PatchDaFile {
                input_path,
                output_path,
            } => {
                handle_patch_da_file(&input_path, &output_path, out_tx);
            }
            WorkerInput::CrashToBrom { .. } => {
                let _ = out_tx.send(WorkerOutput::Error(
                    "Device is currently in DA mode. Disconnect and boot into Preloader mode to run Crash to BROM."
                        .to_string(),
                ));
            }
            WorkerInput::BootPreloader { .. } => {
                let _ = out_tx.send(WorkerOutput::Error(
                    "Device is currently in DA mode. Disconnect and boot into BROM mode to run Boot Preloader."
                        .to_string(),
                ));
            }
            WorkerInput::Reboot(mode) => {
                log::info!("Sending reboot command ({mode:?})...");
                if let Err(err) = dev.reboot(mode) {
                    let _ = out_tx.send(WorkerOutput::Error(format!("Reboot failed: {err}")));
                } else {
                    let _ = out_tx.send(WorkerOutput::Disconnected);
                    break;
                }
            }
            WorkerInput::Shutdown => {
                log::info!("Sending shutdown command...");
                if let Err(err) = dev.shutdown() {
                    let _ = out_tx.send(WorkerOutput::Error(format!("Shutdown failed: {err}")));
                }
                let _ = out_tx.send(WorkerOutput::Disconnected);
                break;
            }
            WorkerInput::Disconnect => {
                log::info!("Session disconnected by user.");
                let _ = out_tx.send(WorkerOutput::Disconnected);
                break;
            }
            WorkerInput::Cancel => {
                cancel_flag.store(false, Ordering::SeqCst);
            }
            _ => {}
        }
    }
}
