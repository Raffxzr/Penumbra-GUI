// SPDX-License-Identifier: AGPL-3.0-or-later

#![allow(dead_code)]

use std::path::PathBuf;

use penumbra::BootMode;
use penumbra::activity::Activity;

use crate::models::{
    BootloaderAction,
    DaLogLevelOption,
    DevInfoView,
    DeviceConnectionState,
    PartitionRow,
    PortBackendOption,
    RpmbRegionOption,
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
