// SPDX-License-Identifier: AGPL-3.0-or-later

#![allow(dead_code)]

use std::fmt;
use std::path::PathBuf;

use human_bytes::human_bytes;
use penumbra::da::DaLogLevel;
use penumbra::hacc::{BootPartition, LockState};
use penumbra::port::{ConnectionType, PortBackend};
use penumbra::storage::UfsInfo;
use penumbra::{DevInfoData, Partition, RPMB_FRAME_DATA_SZ, RpmbRegion, SoC, Storage, StorageKind};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PortBackendOption {
    #[default]
    Auto,
    Usb,
    Libusb,
    Serial,
}

impl PortBackendOption {
    pub const ALL: [Self; 4] = [Self::Auto, Self::Usb, Self::Libusb, Self::Serial];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Auto => "Auto (Recommended)",
            Self::Usb => "USB (nusb)",
            Self::Libusb => "Libusb",
            Self::Serial => "Serial (CDC-ACM)",
        }
    }

    pub const fn short_label(self) -> &'static str {
        match self {
            Self::Auto => "Auto",
            Self::Usb => "USB",
            Self::Libusb => "Libusb",
            Self::Serial => "Serial",
        }
    }

    pub const fn from_index(index: u32) -> Self {
        match index {
            1 => Self::Usb,
            2 => Self::Libusb,
            3 => Self::Serial,
            _ => Self::Auto,
        }
    }

    pub const fn to_index(self) -> u32 {
        match self {
            Self::Auto => 0,
            Self::Usb => 1,
            Self::Libusb => 2,
            Self::Serial => 3,
        }
    }

    pub const fn to_penumbra(self) -> PortBackend {
        match self {
            Self::Auto => PortBackend::Auto,
            Self::Usb => PortBackend::Usb,
            Self::Libusb => PortBackend::Libusb,
            Self::Serial => PortBackend::Serial,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum DaLogLevelOption {
    Trace,
    Debug,
    #[default]
    Info,
    Warning,
    Error,
    Fatal,
}

impl DaLogLevelOption {
    pub const ALL: [Self; 6] = [
        Self::Trace,
        Self::Debug,
        Self::Info,
        Self::Warning,
        Self::Error,
        Self::Fatal,
    ];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Trace => "TRACE",
            Self::Debug => "DEBUG",
            Self::Info => "INFO",
            Self::Warning => "WARNING",
            Self::Error => "ERROR",
            Self::Fatal => "FATAL",
        }
    }

    pub const fn from_index(index: u32) -> Self {
        match index {
            0 => Self::Trace,
            1 => Self::Debug,
            3 => Self::Warning,
            4 => Self::Error,
            5 => Self::Fatal,
            _ => Self::Info,
        }
    }

    pub const fn to_index(self) -> u32 {
        match self {
            Self::Trace => 0,
            Self::Debug => 1,
            Self::Info => 2,
            Self::Warning => 3,
            Self::Error => 4,
            Self::Fatal => 5,
        }
    }

    pub const fn to_penumbra(self) -> DaLogLevel {
        match self {
            Self::Trace => DaLogLevel::Trace,
            Self::Debug => DaLogLevel::Debug,
            Self::Info => DaLogLevel::Info,
            Self::Warning => DaLogLevel::Warning,
            Self::Error => DaLogLevel::Error,
            Self::Fatal => DaLogLevel::Fatal,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum FileValidationState {
    #[default]
    Unset,
    Valid {
        summary: String,
    },
    Invalid {
        reason: String,
    },
}

#[derive(Debug, Clone, Default)]
pub struct SessionConfig {
    pub da_path: Option<PathBuf>,
    pub da_bytes: Option<Vec<u8>>,
    pub da_state: FileValidationState,

    pub preloader_path: Option<PathBuf>,
    pub preloader_bytes: Option<Vec<u8>>,
    pub preloader_state: FileValidationState,

    pub auth_path: Option<PathBuf>,
    pub auth_bytes: Option<Vec<u8>>,
    pub auth_state: FileValidationState,

    pub port_backend: PortBackendOption,
    pub usb_log: bool,
    pub da_log_level: DaLogLevelOption,
    pub vid: Option<u16>,
    pub pid: Option<u16>,
}

impl SessionConfig {
    pub fn has_valid_da(&self) -> bool {
        self.da_bytes.is_some() && matches!(self.da_state, FileValidationState::Valid { .. })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum DeviceConnectionState {
    #[default]
    Disconnected,
    Connecting,
    Connected(ConnectionType),
}

impl DeviceConnectionState {
    pub const fn is_connected(self) -> bool {
        matches!(self, Self::Connected(_))
    }

    pub const fn pill_label(self) -> &'static str {
        match self {
            Self::Disconnected => "Waiting for Device",
            Self::Connecting => "Connecting...",
            Self::Connected(ConnectionType::Brom) => "Connected (BROM)",
            Self::Connected(ConnectionType::Preloader) => "Connected (Preloader)",
            Self::Connected(ConnectionType::Da) => "Connected (DA)",
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct StorageView {
    pub kind_name: String,
    pub block_size: u32,
    pub total_size: u64,
    pub pl1_size: u64,
    pub pl2_size: u64,
    pub user_size: u64,
    pub rpmb_size: u64,
    pub cid_hex: String,
    pub gp_sizes: Option<[u64; 4]>,
}

impl StorageView {
    pub fn from_storage(storage: &StorageKind) -> Self {
        let (cid_hex, gp_sizes) = match storage {
            StorageKind::Emmc(emmc) => (
                hex::encode_upper(emmc.info.cid),
                Some([
                    emmc.info.gp1_size,
                    emmc.info.gp2_size,
                    emmc.info.gp3_size,
                    emmc.info.gp4_size,
                ]),
            ),
            StorageKind::Ufs(ufs) => {
                let cid = match &ufs.info {
                    UfsInfo::V1(v1) => hex::encode_upper(v1.cid),
                    UfsInfo::V2(v2) => hex::encode_upper(v2.cid),
                };
                (cid, None)
            }
        };

        Self {
            kind_name: storage.as_str().to_string(),
            block_size: storage.block_size(),
            total_size: storage.total_size(),
            pl1_size: storage.get_pl1_size(),
            pl2_size: storage.get_pl2_size(),
            user_size: storage.get_user_size(),
            rpmb_size: storage.get_rpmb_size(),
            cid_hex,
            gp_sizes,
        }
    }

    pub fn summary_line(&self) -> String {
        if self.total_size == 0 {
            self.kind_name.clone()
        } else {
            format!("{} ({})", self.kind_name, human_bytes(self.total_size as f64))
        }
    }

    pub fn rpmb_max_sectors(&self) -> u32 {
        (self.rpmb_size / RPMB_FRAME_DATA_SZ as u64) as u32
    }
}

#[derive(Debug, Clone, Default)]
pub struct DevInfoView {
    pub chipset_name: String,
    pub hw_code: u16,
    pub hw_subcode: u16,
    pub hw_ver: u16,
    pub sw_ver: u16,
    pub soc_id_hex: String,
    pub meid_hex: String,
    pub sbc: bool,
    pub sla: bool,
    pub daa: bool,
    pub storage: Option<StorageView>,
}

impl DevInfoView {
    pub fn from_devinfo(data: &DevInfoData, storage: Option<&StorageKind>) -> Self {
        let chipset_name = data
            .chip
            .map(format_soc_name)
            .unwrap_or_else(|| format!("MediaTek 0x{:04X}", data.hw_code));

        Self {
            chipset_name,
            hw_code: data.hw_code,
            hw_subcode: data.hw_subcode,
            hw_ver: data.hw_ver,
            sw_ver: data.sw_ver,
            soc_id_hex: hex::encode_upper(data.soc_id),
            meid_hex: hex::encode_upper(data.meid),
            sbc: (data.target_config & 0x1) != 0,
            sla: (data.target_config & 0x2) != 0,
            daa: (data.target_config & 0x4) != 0,
            storage: storage.map(StorageView::from_storage),
        }
    }

    pub fn hw_code_hex(&self) -> String {
        format!("0x{:04X}", self.hw_code)
    }

    pub fn soc_id_short(&self) -> String {
        shorten_hex(&self.soc_id_hex, 8, 6)
    }

    pub fn meid_short(&self) -> String {
        shorten_hex(&self.meid_hex, 8, 6)
    }

    pub fn format_full_report(
        &self,
        connection: DeviceConnectionState,
        port_name: Option<&str>,
        partition_count: usize,
    ) -> String {
        let on_off = |b: bool| if b { "ON" } else { "OFF" };
        let mut lines = vec![
            format!("Connection Mode: {}", connection.pill_label()),
            format!("USB Port: {}", port_name.unwrap_or("Unknown")),
            format!("Partition Count: {partition_count}"),
            format!("Chipset: {}", self.chipset_name),
            format!(
                "HW Code / Subcode: 0x{:04X} / 0x{:04X}",
                self.hw_code, self.hw_subcode
            ),
            format!(
                "HW / SW Version: HW 0x{:04X} | SW 0x{:04X}",
                self.hw_ver, self.sw_ver
            ),
            format!("SOC ID: {}", self.soc_id_hex),
            format!("MEID: {}", self.meid_hex),
            format!(
                "Security Config: SBC={} SLA={} DAA={}",
                on_off(self.sbc),
                on_off(self.sla),
                on_off(self.daa)
            ),
        ];

        if let Some(ref storage) = self.storage {
            lines.push(format!(
                "Storage Type: {} (block size {} bytes)",
                storage.kind_name, storage.block_size
            ));
            lines.push(format!(
                "Total Capacity: {} ({} bytes)",
                human_bytes(storage.total_size as f64),
                storage.total_size
            ));
            lines.push(format!(
                "Boot 1: {} | Boot 2: {} | User: {} | RPMB: {}",
                human_bytes(storage.pl1_size as f64),
                human_bytes(storage.pl2_size as f64),
                human_bytes(storage.user_size as f64),
                human_bytes(storage.rpmb_size as f64),
            ));
            if let Some([gp1, gp2, gp3, gp4]) = storage.gp_sizes
                && (gp1 | gp2 | gp3 | gp4) > 0
            {
                lines.push(format!(
                    "eMMC GP1..GP4: {} | {} | {} | {}",
                    human_bytes(gp1 as f64),
                    human_bytes(gp2 as f64),
                    human_bytes(gp3 as f64),
                    human_bytes(gp4 as f64),
                ));
            }
            if !storage.cid_hex.is_empty() && !storage.cid_hex.chars().all(|c| c == '0') {
                lines.push(format!("Storage CID: {}", storage.cid_hex));
            }
        } else {
            lines.push("Storage Info: Unavailable".to_string());
        }

        lines.join("\n")
    }
}

pub fn format_soc_name(soc: SoC) -> String {
    let segment_full = soc.segment_name();
    let segment = match segment_full.match_indices('/').nth(2) {
        Some((idx, _)) => &segment_full[..idx],
        None => segment_full,
    };

    match soc.marketing_name() {
        Some(marketing_full) => {
            let marketing = match marketing_full.match_indices('/').nth(2) {
                Some((idx, _)) => &marketing_full[..idx],
                None => marketing_full,
            };
            format!("{segment} ({marketing})")
        }
        None => segment.to_string(),
    }
}

pub fn shorten_hex(hex_str: &str, head: usize, tail: usize) -> String {
    if hex_str.is_empty() {
        return "Unavailable".to_string();
    }
    if hex_str.chars().all(|c| c == '0') {
        return "Not reported".to_string();
    }
    if hex_str.len() <= head + tail + 3 {
        return hex_str.to_string();
    }
    format!("{}...{}", &hex_str[..head], &hex_str[hex_str.len() - tail..])
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PartitionRow {
    pub name: String,
    pub address: u64,
    pub size: u64,
    pub section: String,
    pub selected: bool,
}

impl PartitionRow {
    pub fn from_partition(partition: &Partition) -> Self {
        Self {
            name: partition.name.clone(),
            address: partition.address,
            size: partition.size,
            section: partition.kind.to_string(),
            selected: false,
        }
    }

    pub fn address_hex(&self) -> String {
        format!("0x{:012X}", self.address)
    }

    pub fn size_human(&self) -> String {
        human_bytes(self.size as f64)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum QueueItemStatus {
    Queued,
    Active,
    Done,
    Cancelled,
    Failed(String),
}

impl fmt::Display for QueueItemStatus {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Queued => write!(f, "Queued"),
            Self::Active => write!(f, "Active"),
            Self::Done => write!(f, "Done"),
            Self::Cancelled => write!(f, "Cancelled"),
            Self::Failed(err) => write!(f, "Failed: {err}"),
        }
    }
}

#[derive(Debug, Clone)]
pub struct QueueItem {
    pub name: String,
    pub address: u64,
    pub size: u64,
    pub status: QueueItemStatus,
    pub written: u64,
}

impl QueueItem {
    pub fn percent(&self) -> u32 {
        if self.size == 0 {
            return if matches!(self.status, QueueItemStatus::Done) { 100 } else { 0 };
        }
        ((self.written.min(self.size) as f64 / self.size as f64) * 100.0).round() as u32
    }
}

#[derive(Debug, Clone, Default)]
pub struct TransferProgress {
    pub operation_title: String,
    pub detail_path: String,
    pub written_bytes: u64,
    pub total_bytes: u64,
    pub speed_bytes_per_sec: f64,
    pub elapsed_secs: f64,
    pub current_index: usize,
    pub total_items: usize,
    pub cancelling: bool,
    pub queue: Vec<QueueItem>,
}

impl TransferProgress {
    pub fn fraction(&self) -> f64 {
        if self.total_bytes == 0 {
            return 0.0;
        }
        (self.written_bytes as f64 / self.total_bytes as f64).clamp(0.0, 1.0)
    }

    pub fn percent(&self) -> u32 {
        (self.fraction() * 100.0).round() as u32
    }

    pub fn eta_secs(&self) -> Option<f64> {
        if self.speed_bytes_per_sec <= 1.0 || self.written_bytes >= self.total_bytes {
            return None;
        }
        Some((self.total_bytes - self.written_bytes) as f64 / self.speed_bytes_per_sec)
    }

    pub fn format_progress_mib(&self) -> String {
        format!(
            "{} / {} ({}%)",
            format_bytes_mib(self.written_bytes),
            format_bytes_mib(self.total_bytes),
            self.percent()
        )
    }

    pub fn format_speed(&self) -> String {
        format_throughput_mbs(self.speed_bytes_per_sec)
    }

    pub fn format_elapsed(&self) -> String {
        format_duration_mmss(self.elapsed_secs)
    }

    pub fn format_eta(&self) -> String {
        self.eta_secs()
            .map(format_duration_mmss)
            .unwrap_or_else(|| "--:--".to_string())
    }
}

pub fn format_bytes_mib(bytes: u64) -> String {
    const MIB: f64 = 1024.0 * 1024.0;
    if bytes >= 1024 * 1024 {
        format!("{:.1} MiB", bytes as f64 / MIB)
    } else if bytes >= 1024 {
        format!("{:.1} KiB", bytes as f64 / 1024.0)
    } else {
        format!("{bytes} B")
    }
}

pub fn format_throughput_mbs(bytes_per_sec: f64) -> String {
    const MB: f64 = 1024.0 * 1024.0;
    if bytes_per_sec <= 0.0 {
        "0.0 MB/s".to_string()
    } else {
        format!("{:.1} MB/s", bytes_per_sec / MB)
    }
}

pub fn format_duration_mmss(secs: f64) -> String {
    if !secs.is_finite() || secs < 0.0 {
        return "00:00".to_string();
    }
    let total = secs.round() as u64;
    let mins = total / 60;
    let rem = total % 60;
    format!("{mins:02}:{rem:02}")
}

pub fn parse_optional_hex_u16(raw: &str) -> Result<Option<u16>, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Ok(None);
    }
    let hex_part = trimmed
        .strip_prefix("0x")
        .or_else(|| trimmed.strip_prefix("0X"))
        .unwrap_or(trimmed);
    u16::from_str_radix(hex_part, 16)
        .map(Some)
        .map_err(|_| format!("Invalid 16-bit hex value: '{trimmed}'"))
}

pub fn parse_u32_decimal(raw: &str, field_name: &str) -> Result<u32, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Ok(0);
    }
    trimmed
        .parse::<u32>()
        .map_err(|_| format!("Invalid {field_name}: '{trimmed}' (expected non-negative integer)"))
}

pub fn parse_optional_u32_decimal(raw: &str, field_name: &str) -> Result<Option<u32>, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Ok(None);
    }
    let val = trimmed
        .parse::<u32>()
        .map_err(|_| format!("Invalid {field_name}: '{trimmed}' (expected positive integer)"))?;
    if val == 0 {
        return Err(format!("{field_name} must be greater than 0."));
    }
    Ok(Some(val))
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScatterEntry {
    pub partition_name: String,
    pub file_name: Option<String>,
    pub resolved_path: Option<PathBuf>,
    pub file_exists: bool,
    pub file_size: u64,
    pub address: u64,
    pub partition_size: u64,
    pub section: String,
    pub operation: String,
    pub is_download: bool,
    pub selected: bool,
}

impl ScatterEntry {
    pub fn is_flashable(&self) -> bool {
        self.file_exists && self.resolved_path.is_some()
    }

    pub fn address_hex(&self) -> String {
        format!("0x{:012X}", self.address)
    }

    pub fn effective_size(&self) -> u64 {
        if self.file_size > 0 {
            self.file_size
        } else {
            self.partition_size
        }
    }

    pub fn size_human(&self) -> String {
        human_bytes(self.effective_size() as f64)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScatterDocument {
    pub scatter_path: PathBuf,
    pub format_label: &'static str,
    pub entries: Vec<ScatterEntry>,
}

impl ScatterDocument {
    pub fn total_count(&self) -> usize {
        self.entries.len()
    }

    pub fn flashable_count(&self) -> usize {
        self.entries.iter().filter(|e| e.is_flashable()).count()
    }

    pub fn missing_download_count(&self) -> usize {
        self.entries
            .iter()
            .filter(|e| e.is_download && !e.file_exists)
            .count()
    }

    pub fn selected_count(&self) -> usize {
        self.entries
            .iter()
            .filter(|e| e.selected && e.is_flashable())
            .count()
    }

    pub fn selected_total_bytes(&self) -> u64 {
        self.entries
            .iter()
            .filter(|e| e.selected && e.is_flashable())
            .map(ScatterEntry::effective_size)
            .sum()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum RpmbRegionOption {
    #[default]
    R0,
    R1,
    R2,
    R3,
}

impl RpmbRegionOption {
    pub const ALL: [Self; 4] = [Self::R0, Self::R1, Self::R2, Self::R3];

    pub const fn label(self) -> &'static str {
        match self {
            Self::R0 => "Region 0 (Default / eMMC)",
            Self::R1 => "Region 1 (UFS)",
            Self::R2 => "Region 2 (UFS)",
            Self::R3 => "Region 3 (UFS)",
        }
    }

    pub const fn short_label(self) -> &'static str {
        match self {
            Self::R0 => "R0",
            Self::R1 => "R1",
            Self::R2 => "R2",
            Self::R3 => "R3",
        }
    }

    pub const fn from_index(index: u32) -> Self {
        match index {
            1 => Self::R1,
            2 => Self::R2,
            3 => Self::R3,
            _ => Self::R0,
        }
    }

    pub const fn to_index(self) -> u32 {
        match self {
            Self::R0 => 0,
            Self::R1 => 1,
            Self::R2 => 2,
            Self::R3 => 3,
        }
    }

    pub const fn to_penumbra(self) -> RpmbRegion {
        match self {
            Self::R0 => RpmbRegion::R0,
            Self::R1 => RpmbRegion::R1,
            Self::R2 => RpmbRegion::R2,
            Self::R3 => RpmbRegion::R3,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BootloaderAction {
    Unlock,
    Lock,
}

impl BootloaderAction {
    pub const fn label(self) -> &'static str {
        match self {
            Self::Unlock => "Unlock Bootloader",
            Self::Lock => "Lock Bootloader",
        }
    }

    pub const fn to_lock_state(self) -> LockState {
        match self {
            Self::Unlock => LockState::Unlock,
            Self::Lock => LockState::Lock,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum StorageSectionOption {
    #[default]
    User,
    Boot1,
    Boot2,
}

impl StorageSectionOption {
    pub const ALL: [Self; 3] = [Self::User, Self::Boot1, Self::Boot2];

    pub const fn label(self) -> &'static str {
        match self {
            Self::User => "User Area (EMMC_USER / UFS_LU2)",
            Self::Boot1 => "Boot 1 / Preloader A (BOOT1 / LU0)",
            Self::Boot2 => "Boot 2 / Preloader B (BOOT2 / LU1)",
        }
    }

    pub const fn short_label(self) -> &'static str {
        match self {
            Self::User => "USER",
            Self::Boot1 => "BOOT1 / LU0",
            Self::Boot2 => "BOOT2 / LU1",
        }
    }

    pub const fn from_index(index: u32) -> Self {
        match index {
            1 => Self::Boot1,
            2 => Self::Boot2,
            _ => Self::User,
        }
    }

    pub const fn to_index(self) -> u32 {
        match self {
            Self::User => 0,
            Self::Boot1 => 1,
            Self::Boot2 => 2,
        }
    }

    pub fn resolve_partition_kind(self, storage: &StorageKind) -> penumbra::PartitionKind {
        match self {
            Self::User => storage.get_user_part(),
            Self::Boot1 => storage.get_pl_part1(),
            Self::Boot2 => storage.get_pl_part2(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BootSlotOption {
    A,
    B,
}

impl BootSlotOption {
    pub const fn label(self) -> &'static str {
        match self {
            Self::A => "Slot A",
            Self::B => "Slot B",
        }
    }

    pub const fn to_boot_partition(self) -> BootPartition {
        match self {
            Self::A => BootPartition::A,
            Self::B => BootPartition::B,
        }
    }

    pub const fn from_boot_partition(part: BootPartition) -> Self {
        match part {
            BootPartition::A => Self::A,
            BootPartition::B => Self::B,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeviceKeysReport {
    pub sec_fuse: u32,
    pub soc_id_hex: String,
    pub hrid_hex: String,
    pub meid_hex: String,
    pub pubk_hex: String,
    pub rpmb_key_hex: String,
    pub fde_key_hex: String,
    pub tee_key_hex: String,
    pub rot_key_hex: String,
}

impl DeviceKeysReport {
    pub fn format_report(&self) -> String {
        [
            format!("SEC Fuse   : 0x{:08X}", self.sec_fuse),
            format!("SOC ID     : {}", self.soc_id_hex),
            format!("HRID       : {}", self.hrid_hex),
            format!("MEID       : {}", self.meid_hex),
            format!("Public Key : {}", self.pubk_hex),
            format!("RPMB Key   : {}", self.rpmb_key_hex),
            format!("FDE Key    : {}", self.fde_key_hex),
            format!("TEE Key    : {}", self.tee_key_hex),
            format!("ROT Key    : {}", self.rot_key_hex),
        ]
        .join("\n")
    }
}

pub fn format_hex_dump(base_address: u64, data: &[u8], max_bytes: usize) -> String {
    if data.is_empty() {
        return "(0 bytes)".to_string();
    }

    let shown = data.len().min(max_bytes);
    let mut lines = Vec::new();
    for (row_idx, chunk) in data[..shown].chunks(16).enumerate() {
        let addr = base_address.wrapping_add((row_idx * 16) as u64);
        let mut hex_part = String::with_capacity(48);
        let mut ascii_part = String::with_capacity(16);
        for i in 0..16 {
            if i == 8 {
                hex_part.push(' ');
            }
            if let Some(&b) = chunk.get(i) {
                hex_part.push_str(&format!("{b:02X} "));
                let ch = if (0x20..=0x7E).contains(&b) {
                    b as char
                } else {
                    '.'
                };
                ascii_part.push(ch);
            } else {
                hex_part.push_str("   ");
            }
        }
        lines.push(format!("0x{addr:08X}  {hex_part} |{ascii_part}|"));
    }

    if data.len() > shown {
        lines.push(format!(
            "... truncated: showing {shown} of {} bytes",
            data.len()
        ));
    }

    lines.join("\n")
}

pub fn format_pgpt_dump(partitions: &[PartitionRow]) -> String {
    if partitions.is_empty() {
        return "Partition table is empty.".to_string();
    }

    let mut lines = Vec::with_capacity(partitions.len() + 2);
    lines.push(format!(
        "{:<24} {:<18} {:<18} {:<12} {}",
        "PARTITION", "START OFFSET", "SIZE (HEX)", "HUMAN", "SECTION"
    ));
    lines.push("-".repeat(86));
    for row in partitions {
        lines.push(format!(
            "{:<24} 0x{:016X} 0x{:016X} {:<12} {}",
            row.name,
            row.address,
            row.size,
            row.size_human(),
            row.section
        ));
    }
    lines.join("\n")
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum WorkspaceRoute {
    #[default]
    Connection,
    Partitions,
    Scatter,
    Rpmb,
    Bootloader,
    DeviceInfo,
    Advanced,
}

impl WorkspaceRoute {
    pub const fn title(self) -> &'static str {
        match self {
            Self::Connection => "Connection",
            Self::Partitions => "Partitions",
            Self::Scatter => "Scatter Flash",
            Self::Rpmb => "RPMB",
            Self::Bootloader => "Bootloader (seccfg)",
            Self::DeviceInfo => "Device Info",
            Self::Advanced => "Advanced (CLI)",
        }
    }

    pub const fn requires_device(self) -> bool {
        !matches!(self, Self::Connection | Self::Advanced)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum LogFilter {
    #[default]
    All,
    Info,
    Warn,
    Error,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LogSeverity {
    Debug,
    Info,
    Warn,
    Error,
}

impl LogSeverity {
    pub const fn tag(self) -> &'static str {
        match self {
            Self::Debug => "DEBUG",
            Self::Info => "INFO",
            Self::Warn => "WARN",
            Self::Error => "ERROR",
        }
    }

    pub const fn matches_filter(self, filter: LogFilter) -> bool {
        match filter {
            LogFilter::All => true,
            LogFilter::Info => matches!(self, Self::Info),
            LogFilter::Warn => matches!(self, Self::Warn),
            LogFilter::Error => matches!(self, Self::Error),
        }
    }
}

#[derive(Debug, Clone)]
pub struct LogEntry {
    pub timestamp: String,
    pub severity: LogSeverity,
    pub source: &'static str,
    pub message: String,
}

impl LogEntry {
    pub fn format_line(&self) -> String {
        format!("[{}] [{}] [{}] {}", self.timestamp, self.severity.tag(), self.source, self.message)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum WindowButtonStyle {
    #[default]
    System,
    MacOS,
}

impl WindowButtonStyle {
    pub const ALL: [Self; 2] = [Self::System, Self::MacOS];

    pub const fn label(self) -> &'static str {
        match self {
            Self::System => "System (Adwaita)",
            Self::MacOS => "macOS Traffic Lights",
        }
    }

    pub const fn from_index(index: u32) -> Self {
        match index {
            1 => Self::MacOS,
            _ => Self::System,
        }
    }

    pub const fn to_index(self) -> u32 {
        match self {
            Self::System => 0,
            Self::MacOS => 1,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum WindowButtonPosition {
    #[default]
    System,
    Left,
    Right,
}

impl WindowButtonPosition {
    pub const ALL: [Self; 3] = [Self::System, Self::Left, Self::Right];

    pub const fn label(self) -> &'static str {
        match self {
            Self::System => "Follow System",
            Self::Left => "Left (macOS)",
            Self::Right => "Right (Windows / GNOME)",
        }
    }

    pub const fn from_index(index: u32) -> Self {
        match index {
            1 => Self::Left,
            2 => Self::Right,
            _ => Self::System,
        }
    }

    pub const fn to_index(self) -> u32 {
        match self {
            Self::System => 0,
            Self::Left => 1,
            Self::Right => 2,
        }
    }
}

const fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct WindowControlsConfig {
    #[serde(default)]
    pub button_style: WindowButtonStyle,
    #[serde(default)]
    pub button_position: WindowButtonPosition,
    #[serde(default = "default_true")]
    pub show_minimize: bool,
    #[serde(default = "default_true")]
    pub show_maximize: bool,
}

impl Default for WindowControlsConfig {
    fn default() -> Self {
        Self {
            button_style: WindowButtonStyle::System,
            button_position: WindowButtonPosition::System,
            show_minimize: true,
            show_maximize: true,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HeaderDecorationLayouts {
    pub sidebar: Option<String>,
    pub content: Option<String>,
    pub show_sidebar_start: bool,
    pub show_sidebar_end: bool,
    pub show_content_start: bool,
    pub show_content_end: bool,
}

impl WindowControlsConfig {
    pub fn header_layouts(&self) -> HeaderDecorationLayouts {
        build_decoration_layout(
            self.button_position,
            self.show_minimize,
            self.show_maximize,
        )
    }
}

pub fn build_decoration_layout(
    position: WindowButtonPosition,
    show_minimize: bool,
    show_maximize: bool,
) -> HeaderDecorationLayouts {
    match position {
        WindowButtonPosition::System => HeaderDecorationLayouts {
            sidebar: None,
            content: None,
            show_sidebar_start: true,
            show_sidebar_end: false,
            show_content_start: true,
            show_content_end: true,
        },
        WindowButtonPosition::Left => {
            let mut buttons = vec!["close"];
            if show_minimize {
                buttons.push("minimize");
            }
            if show_maximize {
                buttons.push("maximize");
            }
            HeaderDecorationLayouts {
                sidebar: Some(format!("{}:", buttons.join(","))),
                content: Some(String::new()),
                show_sidebar_start: true,
                show_sidebar_end: false,
                show_content_start: false,
                show_content_end: false,
            }
        }
        WindowButtonPosition::Right => {
            let mut buttons = Vec::with_capacity(3);
            if show_minimize {
                buttons.push("minimize");
            }
            if show_maximize {
                buttons.push("maximize");
            }
            buttons.push("close");
            HeaderDecorationLayouts {
                sidebar: Some(String::new()),
                content: Some(format!(":{}", buttons.join(","))),
                show_sidebar_start: false,
                show_sidebar_end: false,
                show_content_start: false,
                show_content_end: true,
            }
        }
    }
}
