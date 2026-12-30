// SPDX-License-Identifier: AGPL-3.0-or-later

#![allow(dead_code)]

use std::path::PathBuf;

use penumbra::BootMode;
use penumbra::activity::Activity;

use crate::models::{
    BootSlotOption,
    BootloaderAction,
    DaLogLevelOption,
    DevInfoView,
    DeviceConnectionState,
    DeviceKeysReport,
    PartitionRow,
    PortBackendOption,
    RpmbRegionOption,
    StorageSectionOption,
    TransferProgress,
};

#[derive(Debug, Clone)]
pub struct ConnectRequest {
    pub da_bytes: Vec<u8>,
    pub preloader_bytes: Option<Vec<u8>>,
    pub auth_bytes: Option<Vec<u8>>,
    pub backend: PortBackendOption,
    pub usb_log: bool,
    pub da_log_level: DaLogLevelOption,
    pub vid: Option<u16>,
    pub pid: Option<u16>,
}

#[derive(Debug, Clone)]
pub struct PartitionWritePlan {
    pub partition_name: String,
    pub image_path: PathBuf,
}

#[derive(Debug, Clone)]
pub struct ScatterFlashItem {
    pub partition_name: String,
    pub image_path: PathBuf,
    pub address: u64,
    pub size: u64,
}

#[derive(Debug, Clone)]
pub enum WorkerInput {
    Connect(ConnectRequest),
    Disconnect,
    RefreshPartitions,
    RefreshStorageInfo,
    ReadPartitions {
        partition_names: Vec<String>,
        output_dir: PathBuf,
    },
    WritePartitions {
        items: Vec<PartitionWritePlan>,
    },
    ErasePartitions {
        partition_names: Vec<String>,
    },
    DumpAllPartitions {
        output_dir: PathBuf,
    },
    WriteAllPartitions {
        input_dir: PathBuf,
    },
    FlashScatterItems {
        items: Vec<ScatterFlashItem>,
    },
    ReadRpmb {
        region: RpmbRegionOption,
        start_sector: u32,
        num_sectors: Option<u32>,
        output_file: PathBuf,
    },
    WriteRpmb {
        region: RpmbRegionOption,
        start_sector: u32,
        num_sectors: Option<u32>,
        input_file: PathBuf,
    },
    EraseRpmb {
        region: RpmbRegionOption,
        start_sector: u32,
        num_sectors: Option<u32>,
    },
    SetBootloaderLock {
        action: BootloaderAction,
    },
    ReadOffset {
        section: StorageSectionOption,
        address: u64,
        length: u64,
        output_file: PathBuf,
    },
    WriteOffset {
        section: StorageSectionOption,
        address: u64,
        length: u64,
        input_file: PathBuf,
    },
    EraseOffset {
        section: StorageSectionOption,
        address: u64,
        length: u64,
    },
    PeekMemory {
        address: u64,
        length: u64,
        output_file: Option<PathBuf>,
    },
    PokeMemory {
        address: u64,
        input_file: PathBuf,
    },
    PeekRegister32 {
        address: u64,
    },
    PokeRegister32 {
        address: u64,
        value: u32,
    },
    GetActiveSlot,
    SetActiveSlot(BootSlotOption),
    DumpPgpt,
    FormatPartition {
        partition: String,
    },
    ReadDeviceKeys,
    ReadEfuses {
        output_file: PathBuf,
    },
    WriteEfuses {
        input_file: PathBuf,
    },
    XFlashRsc {
        partition: String,
        input_file: PathBuf,
    },
    CrashToBrom {
        backend: PortBackendOption,
        vid: Option<u16>,
        pid: Option<u16>,
        exploit: bool,
    },
    BootPreloader {
        backend: PortBackendOption,
        vid: Option<u16>,
        pid: Option<u16>,
        file: PathBuf,
        jump_address: Option<u32>,
        raw: bool,
    },
    PatchDaFile {
        input_path: PathBuf,
        output_path: PathBuf,
    },
    Reboot(BootMode),
    Shutdown,
    Cancel,
}

#[derive(Debug, Clone)]
pub enum WorkerOutput {
    ConnectionStateChanged(DeviceConnectionState),
    StatusBanner(String),
    Connected {
        devinfo: DevInfoView,
        partitions: Vec<PartitionRow>,
        port_name: String,
    },
    DeviceInfoUpdated(DevInfoView),
    PartitionsUpdated(Vec<PartitionRow>),
    BootloaderLockUpdated {
        action: BootloaderAction,
        message: String,
    },
    MemoryOutput {
        summary: String,
        dump: String,
    },
    ActiveSlotResult {
        slot: Option<BootSlotOption>,
        message: String,
    },
    PgptDumpResult {
        partitions: Vec<PartitionRow>,
        dump: String,
    },
    DeviceKeysResult {
        report: DeviceKeysReport,
    },
    ToolOutput {
        summary: String,
        detail: String,
    },
    ActivityChanged(Activity),
    TransferStarted(TransferProgress),
    TransferUpdated(TransferProgress),
    TransferFinished {
        message: String,
        cancelled: bool,
    },
    Error(String),
    Disconnected,
}
