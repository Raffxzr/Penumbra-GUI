// SPDX-License-Identifier: AGPL-3.0-or-later

#![allow(dead_code)]

use std::fs::File;
use std::io::{BufReader, BufWriter, Write};
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Sender;

use penumbra::da::DaProtocol;
use penumbra::da::extensions::{KeyDeriveId, KeySize};
use penumbra::da::xflash::set_rsc_info;
use penumbra::hacc::{Da, DaVersion, Preloader, TryRead, TryWrite};
use penumbra::port::{ConnectionType, MtkPort, PortType};
use penumbra::{Device, MMIO, PlProtocol};

use crate::models::{
    DeviceKeysReport,
    PortBackendOption,
    QueueItem,
    QueueItemStatus,
    format_hex_dump,
};
use crate::worker::partitions::{CancellableReader, TransferTracker};
use crate::worker::protocol::WorkerOutput;

pub fn handle_read_device_keys(dev: &mut Device<'_, PortType>, out_tx: &Sender<WorkerOutput>) {
    let Some(chip) = dev.devinfo().chip() else {
        let _ = out_tx.send(WorkerOutput::Error(
            "Unknown chipset: eFuse base address is unavailable for key extraction.".to_string(),
        ));
        return;
    };

    let efuse = chip.efuse();
    let sec_fuse = efuse as u64 + 0x60;
    let pubk_fuse = efuse as u64 + 0x90;
    let hrid_fuse = efuse as u64 + 0x140;

    log::info!("Reading eFuse keys and deriving hardware keys via DA extensions...");

    let mut pubk = [0u8; 0x20];
    let mut hrid = [0u8; 0x10];

    if let Err(err) = dev.peek(pubk_fuse, pubk.len() as u64, &mut pubk[..], |_, _| {}) {
        let _ = out_tx.send(WorkerOutput::Error(format!(
            "Failed to read public key eFuse: {err}"
        )));
        return;
    }
    if let Err(err) = dev.peek(hrid_fuse, hrid.len() as u64, &mut hrid[..], |_, _| {}) {
        let _ = out_tx.send(WorkerOutput::Error(format!(
            "Failed to read HRID eFuse: {err}"
        )));
        return;
    }

    let sec_fuse_val = match dev.read_register(sec_fuse) {
        Ok(v) => v,
        Err(err) => {
            let _ = out_tx.send(WorkerOutput::Error(format!(
                "Failed to read SEC fuse register: {err}"
            )));
            return;
        }
    };

    let rpmb_key = match dev.derive_key_by_id(KeyDeriveId::Rpmb, KeySize::Key256) {
        Ok(k) => k,
        Err(err) => {
            let _ = out_tx.send(WorkerOutput::Error(format!(
                "Failed to derive RPMB key: {err}"
            )));
            return;
        }
    };
    let fde_key = match dev.derive_key_by_id(KeyDeriveId::Fde, KeySize::Key128) {
        Ok(k) => k,
        Err(err) => {
            let _ = out_tx.send(WorkerOutput::Error(format!(
                "Failed to derive FDE key: {err}"
            )));
            return;
        }
    };
    let tee_key = match dev.derive_key_by_id(KeyDeriveId::Tee, KeySize::Key256) {
        Ok(k) => k,
        Err(err) => {
            let _ = out_tx.send(WorkerOutput::Error(format!(
                "Failed to derive TEE key: {err}"
            )));
            return;
        }
    };
    let rot_key = match dev.derive_key_by_id(KeyDeriveId::Rot, KeySize::Key256) {
        Ok(k) => k,
        Err(err) => {
            let _ = out_tx.send(WorkerOutput::Error(format!(
                "Failed to derive ROT key: {err}"
            )));
            return;
        }
    };

    let data = dev.devinfo().data();
    let report = DeviceKeysReport {
        sec_fuse: sec_fuse_val,
        soc_id_hex: hex::encode_upper(data.soc_id),
        hrid_hex: hex::encode_upper(hrid),
        meid_hex: hex::encode_upper(data.meid),
        pubk_hex: hex::encode_upper(pubk),
        rpmb_key_hex: hex::encode_upper(&rpmb_key),
        fde_key_hex: hex::encode_upper(&fde_key),
        tee_key_hex: hex::encode_upper(&tee_key),
        rot_key_hex: hex::encode_upper(&rot_key),
    };

    log::info!("Device keys extracted (SEC Fuse 0x{:08X}).", report.sec_fuse);
    let _ = out_tx.send(WorkerOutput::DeviceKeysResult { report });
}

pub fn handle_read_efuses(
    dev: &mut Device<'_, PortType>,
    output_file: &Path,
    out_tx: &Sender<WorkerOutput>,
) {
    log::info!("Reading eFuses -> {}", output_file.display());
    let mut buffer = Vec::new();
    if let Err(err) = dev.read_efuses(&mut buffer) {
        let msg = format!("eFuse read failed: {err}");
        log::error!("{msg}");
        let _ = out_tx.send(WorkerOutput::Error(msg));
        return;
    }

    match File::create(output_file).and_then(|file| {
        let mut writer = BufWriter::new(file);
        writer.write_all(&buffer)?;
        writer.flush()
    }) {
        Ok(()) => {
            let summary = format!(
                "Read {} byte(s) of eFuse data to {}",
                buffer.len(),
                output_file.display()
            );
            let detail = format!(
                "{summary}\n\n{}",
                format_hex_dump(0, &buffer, 1024)
            );
            log::info!("{summary}");
            let _ = out_tx.send(WorkerOutput::ToolOutput { summary, detail });
        }
        Err(err) => {
            let msg = format!("Failed to save eFuse dump to {}: {err}", output_file.display());
            log::error!("{msg}");
            let _ = out_tx.send(WorkerOutput::Error(msg));
        }
    }
}

pub fn handle_write_efuses(
    dev: &mut Device<'_, PortType>,
    input_file: &Path,
    out_tx: &Sender<WorkerOutput>,
) {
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
    let size = match file.metadata() {
        Ok(meta) if meta.len() > 0 => meta.len(),
        _ => {
            let _ = out_tx.send(WorkerOutput::Error(
                "eFuse input file is empty or unreadable.".to_string(),
            ));
            return;
        }
    };

    log::warn!(
        "Writing {} byte(s) to hardware eFuses from {}...",
        size,
        input_file.display()
    );
    match dev.write_efuses(BufReader::new(file), size) {
        Ok(()) => {
            let summary = format!("Wrote {size} byte(s) of eFuse data from {}.", input_file.display());
            log::info!("{summary}");
            let _ = out_tx.send(WorkerOutput::ToolOutput {
                summary: summary.clone(),
                detail: summary,
            });
        }
        Err(err) => {
            let msg = format!("eFuse write failed: {err}");
            log::error!("{msg}");
            let _ = out_tx.send(WorkerOutput::Error(msg));
        }
    }
}

pub fn handle_xflash_rsc(
    dev: &mut Device<'_, PortType>,
    partition_name: &str,
    input_file: &Path,
    out_tx: &Sender<WorkerOutput>,
    cancel_flag: &Arc<AtomicBool>,
) {
    let trimmed = partition_name.trim();
    if trimmed.is_empty() {
        let _ = out_tx.send(WorkerOutput::Error(
            "Target partition name is required for XFlash RSC.".to_string(),
        ));
        return;
    }

    let file_size = match std::fs::metadata(input_file) {
        Ok(meta) if meta.is_file() && meta.len() > 0 => meta.len(),
        _ => {
            let _ = out_tx.send(WorkerOutput::Error(format!(
                "RSC image file is empty or unreadable: {}",
                input_file.display()
            )));
            return;
        }
    };

    let Some(part) = dev.get_partition_active(trimmed) else {
        let _ = out_tx.send(WorkerOutput::Error(format!(
            "Partition '{trimmed}' not found on device."
        )));
        return;
    };

    if file_size > part.size {
        let _ = out_tx.send(WorkerOutput::Error(format!(
            "RSC image size ({file_size} bytes) exceeds partition '{}' size ({} bytes).",
            part.name, part.size
        )));
        return;
    }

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
        name: format!("RSC -> {}", part.name),
        address: part.address,
        size: file_size,
        status: QueueItemStatus::Queued,
        written: 0,
    }];
    let tracker = Arc::new(std::sync::Mutex::new(TransferTracker::start(
        "Flashing XFlash RSC",
        input_file.display().to_string(),
        queue,
        out_tx.clone(),
    )));

    if let Ok(mut guard) = tracker.lock() {
        guard.activate_item(0, input_file.display().to_string());
    }

    log::info!(
        "Flashing XFlash RSC image {} -> partition '{}'",
        input_file.display(),
        part.name
    );

    let mut reader = CancellableReader {
        inner: BufReader::new(file),
        cancel_flag: cancel_flag.clone(),
    };

    let tracker_cb = tracker.clone();
    let res = dev.with_protocol(|proto, port| {
        let DaProtocol::V5(xflash) = proto else {
            return Err(penumbra::error::PenumbraError::WrongProtocolVersion.into());
        };
        set_rsc_info(
            xflash,
            port,
            &part.name,
            file_size,
            &mut reader,
            move |written, _| {
                if let Ok(mut guard) = tracker_cb.lock() {
                    guard.update_item(0, 0, written);
                }
            },
        )
    });

    match res {
        Ok(()) => {
            if let Ok(mut guard) = tracker.lock() {
                guard.mark_done(0, file_size);
            }
            let summary = format!("Flashed XFlash RSC image to '{}'.", part.name);
            log::info!("{summary}");
            let _ = out_tx.send(WorkerOutput::ToolOutput {
                summary: summary.clone(),
                detail: summary.clone(),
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
                    message: "XFlash RSC cancelled.".to_string(),
                    cancelled: true,
                });
            } else {
                let msg = format!("XFlash RSC failed on '{}': {err}", part.name);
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

pub fn handle_crash_to_brom(
    backend: PortBackendOption,
    vid: Option<u16>,
    pid: Option<u16>,
    exploit: bool,
    out_tx: &Sender<WorkerOutput>,
) {
    log::info!(
        "Looking for MediaTek Preloader port on {} to crash into BROM...",
        backend.short_label()
    );
    let mut port = match PortType::find_and_open(vid, pid, backend.to_penumbra()) {
        Ok(Some(port)) => port,
        Ok(None) => {
            let _ = out_tx.send(WorkerOutput::Error(
                "No MediaTek Preloader device detected. Connect the device in Preloader mode first."
                    .to_string(),
            ));
            return;
        }
        Err(err) => {
            let _ = out_tx.send(WorkerOutput::Error(format!(
                "Failed to open MediaTek port: {err}"
            )));
            return;
        }
    };

    if port.connection_type() == ConnectionType::Da {
        let _ = out_tx.send(WorkerOutput::Error(
            "Device is already in DA mode. Reboot into Preloader mode to run Crash to BROM."
                .to_string(),
        ));
        return;
    }

    let dummy_data = [0u8; 0x100];
    let data_len = dummy_data.len() as u32;
    {
        let mut pl = PlProtocol::new(&mut port);
        pl.send_da(&dummy_data, data_len, 0, data_len).ok();
    }

    log::info!("Waiting for device to re-enumerate in BROM (0x0E8D:0x0003)...");
    if let Err(err) = port.reenumerate(0x0E8D, 0x0003) {
        let msg = format!("Device did not re-enumerate in BROM: {err}");
        log::error!("{msg}");
        let _ = out_tx.send(WorkerOutput::Error(msg));
        return;
    }

    let mut pl = PlProtocol::new(&mut port);
    if let Err(err) = pl.handshake() {
        let msg = format!("BROM handshake after crash failed: {err}");
        log::error!("{msg}");
        let _ = out_tx.send(WorkerOutput::Error(msg));
        return;
    }

    if exploit && let Err(err) = pl.exploit() {
        let msg = format!("BROM exploit after crash failed: {err}");
        log::error!("{msg}");
        let _ = out_tx.send(WorkerOutput::Error(msg));
        return;
    }

    let summary = if exploit {
        "Device crashed to BROM and BROM exploit succeeded.".to_string()
    } else {
        "Device crashed to BROM and completed handshake.".to_string()
    };
    log::info!("{summary}");
    let _ = out_tx.send(WorkerOutput::ToolOutput {
        summary: summary.clone(),
        detail: summary,
    });
}

#[allow(clippy::too_many_arguments)]
pub fn handle_boot_preloader(
    backend: PortBackendOption,
    vid: Option<u16>,
    pid: Option<u16>,
    file: &Path,
    jump_address: Option<u32>,
    raw: bool,
    out_tx: &Sender<WorkerOutput>,
) {
    if raw && jump_address.is_none() {
        let _ = out_tx.send(WorkerOutput::Error(
            "Jump address is required when Raw Binary mode is enabled.".to_string(),
        ));
        return;
    }

    let data = match std::fs::read(file) {
        Ok(bytes) if !bytes.is_empty() => bytes,
        Ok(_) => {
            let _ = out_tx.send(WorkerOutput::Error(
                "Selected preloader file is empty.".to_string(),
            ));
            return;
        }
        Err(err) => {
            let _ = out_tx.send(WorkerOutput::Error(format!(
                "Failed to read {}: {err}",
                file.display()
            )));
            return;
        }
    };

    let (payload, address): (Vec<u8>, u32) = if raw {
        (data, jump_address.unwrap_or(0))
    } else {
        match Preloader::try_read(&data) {
            Ok(preloader) => {
                let gfh = preloader.gfh().file_info();
                let default_addr = gfh.load_addr().wrapping_add(gfh.jump_offset());
                (preloader.content().to_vec(), jump_address.unwrap_or(default_addr))
            }
            Err(err) => {
                let _ = out_tx.send(WorkerOutput::Error(format!(
                    "Invalid preloader image (enable Raw Binary mode for raw payloads): {err}"
                )));
                return;
            }
        }
    };

    let mut port = match PortType::find_and_open(vid, pid, backend.to_penumbra()) {
        Ok(Some(port)) => port,
        Ok(None) => {
            let _ = out_tx.send(WorkerOutput::Error(
                "No MediaTek BROM device detected. Connect the device in BROM mode first."
                    .to_string(),
            ));
            return;
        }
        Err(err) => {
            let _ = out_tx.send(WorkerOutput::Error(format!(
                "Failed to open MediaTek port: {err}"
            )));
            return;
        }
    };

    if port.connection_type() != ConnectionType::Brom {
        let _ = out_tx.send(WorkerOutput::Error(
            "Boot Preloader (boot-pl) requires the device to be in BROM mode.".to_string(),
        ));
        return;
    }

    let mut pl = PlProtocol::new(&mut port);
    if let Err(err) = pl.handshake() {
        let _ = out_tx.send(WorkerOutput::Error(format!("BROM handshake failed: {err}")));
        return;
    }
    if let Err(err) = pl.exploit() {
        let _ = out_tx.send(WorkerOutput::Error(format!("BROM exploit failed: {err}")));
        return;
    }

    log::info!(
        "Sending {} byte(s) to BROM address 0x{address:08X}...",
        payload.len()
    );
    if let Err(err) = pl.send_da(&payload, payload.len() as u32, address, 0) {
        let _ = out_tx.send(WorkerOutput::Error(format!("send_da failed: {err}")));
        return;
    }
    if let Err(err) = pl.jump_da(address) {
        let _ = out_tx.send(WorkerOutput::Error(format!("jump_da failed: {err}")));
        return;
    }

    let summary = format!(
        "Booted preloader payload ({} bytes) at 0x{address:08X}.",
        payload.len()
    );
    log::info!("{summary}");
    let _ = out_tx.send(WorkerOutput::ToolOutput {
        summary: summary.clone(),
        detail: summary,
    });
}

pub fn handle_patch_da_file(
    input_path: &Path,
    output_path: &Path,
    out_tx: &Sender<WorkerOutput>,
) {
    match patch_da_offline(input_path, output_path) {
        Ok((patched_count, skipped_count, report)) => {
            let summary = format!(
                "Patched {patched_count} DA entry/entries ({skipped_count} skipped) -> {}",
                output_path.display()
            );
            log::info!("{summary}");
            let _ = out_tx.send(WorkerOutput::ToolOutput {
                summary,
                detail: report,
            });
        }
        Err(err) => {
            log::error!("Patch DA failed: {err}");
            let _ = out_tx.send(WorkerOutput::Error(err));
        }
    }
}

pub fn patch_da_offline(
    input_path: &Path,
    output_path: &Path,
) -> Result<(usize, usize, String), String> {
    let buffer = std::fs::read(input_path)
        .map_err(|err| format!("Failed to read {}: {err}", input_path.display()))?;
    let mut new_data = buffer.clone();

    let mut da = Da::try_read(&buffer)
        .map_err(|err| format!("Failed to parse DA binary ({}): {err}", input_path.display()))?;

    let da_count = da.header().da_count();
    let header_ver = da.header().version();
    let mut patched = 0usize;
    let mut skipped = 0usize;
    let mut lines = vec![
        format!("Input  : {}", input_path.display()),
        format!("Output : {}", output_path.display()),
        format!("Header : version {header_ver:?}, {da_count} entries"),
    ];

    for mut entry in da.entries() {
        let hw_code = entry.hw_code();
        let hw_sub = entry.hw_sub_code();
        let version = entry.version();
        let patch_res = match version {
            DaVersion::V5 => Some(penumbra::da::xflash::patch_da(&mut entry)),
            DaVersion::V6 => Some(penumbra::da::xml::patch_da(&mut entry)),
            _ => None,
        };

        match patch_res {
            Some(Ok(())) => {
                let s1 = entry.da1().offset();
                let e1 = entry.da1().end_offset();
                let s2 = entry.da2().offset();
                let e2 = entry.da2().end_offset();
                if e1 <= new_data.len() && e2 <= new_data.len() {
                    new_data[s1..e1].copy_from_slice(entry.da1_code());
                    new_data[s2..e2].copy_from_slice(entry.da2_code());
                    patched += 1;
                    lines.push(format!(
                        "Patched 0x{hw_code:04X} (sub 0x{hw_sub:04X}, {version:?})"
                    ));
                } else {
                    skipped += 1;
                    lines.push(format!(
                        "Skipped 0x{hw_code:04X} (out-of-bounds DA offsets)"
                    ));
                }
            }
            Some(Err(err)) => {
                skipped += 1;
                lines.push(format!(
                    "Skipped 0x{hw_code:04X} ({version:?}): {err}"
                ));
            }
            None => {
                skipped += 1;
                lines.push(format!(
                    "Skipped 0x{hw_code:04X} (unsupported DA version {version:?})"
                ));
            }
        }
    }

    let header = da.header_mut();
    let suffix = b"_antumbra\0";
    let desc_bytes = header.desc().as_bytes();
    let copy_len = desc_bytes.len().min(64 - suffix.len());
    let mut new_desc = [0u8; 64];
    new_desc[..copy_len].copy_from_slice(&desc_bytes[..copy_len]);
    new_desc[copy_len..copy_len + suffix.len()].copy_from_slice(suffix);
    header.set_desc(&new_desc);
    header
        .try_write(&mut new_data)
        .map_err(|err| format!("Failed to serialize patched DA header: {err}"))?;

    let mut out_file = File::create(output_path)
        .map_err(|err| format!("Failed to create {}: {err}", output_path.display()))?;
    out_file
        .write_all(&new_data)
        .map_err(|err| format!("Failed to write {}: {err}", output_path.display()))?;

    Ok((patched, skipped, lines.join("\n")))
}
