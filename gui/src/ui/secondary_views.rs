// SPDX-License-Identifier: AGPL-3.0-or-later

#![allow(dead_code)]

use adw::prelude::*;
use human_bytes::human_bytes;
use libadwaita as adw;

use crate::models::{DevInfoView, WorkspaceRoute};

pub struct DeviceInfoPageWidgets {
    pub root: gtk4::ScrolledWindow,
    chip_row: adw::ActionRow,
    hw_code_row: adw::ActionRow,
    versions_row: adw::ActionRow,
    soc_id_row: adw::ActionRow,
    meid_row: adw::ActionRow,
    security_row: adw::ActionRow,
    storage_kind_row: adw::ActionRow,
    storage_total_row: adw::ActionRow,
    storage_regions_row: adw::ActionRow,
}

impl DeviceInfoPageWidgets {
    pub fn new() -> Self {
        let soc_group = adw::PreferencesGroup::builder()
            .title("SoC & Security")
            .description("Hardware identifiers reported by BROM/Preloader handshake.")
            .build();

        let chip_row = Self::info_row("Chipset");
        let hw_code_row = Self::info_row("HW Code / Subcode");
        let versions_row = Self::info_row("HW / SW Version");
        let soc_id_row = Self::info_row("SOC ID");
        let meid_row = Self::info_row("MEID");
        let security_row = Self::info_row("Security Config (SBC / SLA / DAA)");

        for row in [
            &chip_row,
            &hw_code_row,
            &versions_row,
            &soc_id_row,
            &meid_row,
            &security_row,
        ] {
            soc_group.add(row);
        }

        let storage_group = adw::PreferencesGroup::builder()
            .title("Storage Info")
            .description("Flash geometry reported by the Download Agent.")
            .build();

        let storage_kind_row = Self::info_row("Storage Type & Block Size");
        let storage_total_row = Self::info_row("Total Capacity");
        let storage_regions_row = Self::info_row("Boot / User / RPMB Regions");

        storage_group.add(&storage_kind_row);
        storage_group.add(&storage_total_row);
        storage_group.add(&storage_regions_row);

        let page = adw::PreferencesPage::new();
        page.add(&soc_group);
        page.add(&storage_group);

        let root = gtk4::ScrolledWindow::builder()
            .hscrollbar_policy(gtk4::PolicyType::Never)
            .hexpand(true)
            .vexpand(true)
            .child(&page)
            .build();

        Self {
            root,
            chip_row,
            hw_code_row,
            versions_row,
            soc_id_row,
            meid_row,
            security_row,
            storage_kind_row,
            storage_total_row,
            storage_regions_row,
        }
    }

    fn info_row(title: &str) -> adw::ActionRow {
        adw::ActionRow::builder()
            .title(title)
            .subtitle("Waiting for connected device")
            .subtitle_selectable(true)
            .build()
    }

    pub fn update(&self, info: Option<&DevInfoView>) {
        let Some(info) = info else {
            for row in [
                &self.chip_row,
                &self.hw_code_row,
                &self.versions_row,
                &self.soc_id_row,
                &self.meid_row,
                &self.security_row,
                &self.storage_kind_row,
                &self.storage_total_row,
                &self.storage_regions_row,
            ] {
                row.set_subtitle("No device connected");
            }
            return;
        };

        self.chip_row.set_subtitle(&info.chipset_name);
        self.hw_code_row.set_subtitle(&format!(
            "0x{:04X} / 0x{:04X}",
            info.hw_code, info.hw_subcode
        ));
        self.versions_row.set_subtitle(&format!(
            "HW 0x{:04X} | SW 0x{:04X}",
            info.hw_ver, info.sw_ver
        ));
        self.soc_id_row.set_subtitle(&info.soc_id_hex);
        self.meid_row.set_subtitle(&info.meid_hex);
        self.security_row.set_subtitle(&format!(
            "SBC: {} | SLA: {} | DAA: {}",
            on_off(info.sbc),
            on_off(info.sla),
            on_off(info.daa)
        ));

        if let Some(ref storage) = info.storage {
            self.storage_kind_row.set_subtitle(&format!(
                "{} (block size: {} bytes)",
                storage.kind_name, storage.block_size
            ));
            self.storage_total_row
                .set_subtitle(&human_bytes(storage.total_size as f64));
            self.storage_regions_row.set_subtitle(&format!(
                "PL1: {} | PL2: {} | USER: {} | RPMB: {}",
                human_bytes(storage.pl1_size as f64),
                human_bytes(storage.pl2_size as f64),
                human_bytes(storage.user_size as f64),
                human_bytes(storage.rpmb_size as f64),
            ));
        } else {
            self.storage_kind_row.set_subtitle("Unavailable");
            self.storage_total_row.set_subtitle("Unavailable");
            self.storage_regions_row.set_subtitle("Unavailable");
        }
    }
}

pub struct SecondaryViews {
    pub scatter: gtk4::Widget,
    pub rpmb: gtk4::Widget,
    pub bootloader: gtk4::Widget,
    pub device_info: DeviceInfoPageWidgets,
    pub advanced: gtk4::Widget,
}

impl SecondaryViews {
    pub fn new() -> Self {
        let scatter = build_milestone_stub(
            "document-properties-symbolic",
            "Scatter Flash (Coming Soon)",
            "Planned for Milestone 2. Parses .txt and .xml scatter files and flashes images through dev.flash_scatter.",
            &[
                "Scatter file picker (*.txt, *.xml) with file-existence preflight",
                "Target partition preview and destructive confirmation gate",
            ],
        );

        let rpmb = build_milestone_stub(
            "dialog-password-symbolic",
            "RPMB Storage (Coming Soon)",
            "Planned for Milestone 2. Reads, writes, and erases eMMC RPMB regions via dev.read_rpmb, write_rpmb, and erase_rpmb.",
            &[
                "Automatic rpmb_<socid>.bin naming for readback dumps",
                "Region, start sector, and sector count validation",
            ],
        );

        let bootloader = build_milestone_stub(
            "security-high-symbolic",
            "Bootloader Lock State (Coming Soon)",
            "Planned for Milestone 2. Updates seccfg lock state via dev.set_seccfg_lock_state on devices with DA extensions.",
            &[
                "Unlock Bootloader (LockState::Unlock) with confirmation dialog",
                "Lock Bootloader (LockState::Lock) with confirmation dialog",
            ],
        );

        let advanced = build_milestone_stub(
            "utilities-terminal-symbolic",
            "Advanced CLI Tools (Coming Soon)",
            "Planned for Milestone 2. Organizes raw offset I/O, memory peek/poke, A/B slot switching, eFuse, and offline patch-da.",
            &[
                "Raw Offset Flash (read-offset, write-offset, erase-offset)",
                "Memory & Registers (peek, poke, peek32, poke32) and A/B boot slots",
                "Keys, eFuse read/write, and offline patch-da utility",
            ],
        );

        let device_info = DeviceInfoPageWidgets::new();

        Self {
            scatter,
            rpmb,
            bootloader,
            device_info,
            advanced,
        }
    }

    pub fn register_in_stack(&self, stack: &gtk4::Stack) {
        stack.add_named(&self.scatter, Some(route_stack_name(WorkspaceRoute::Scatter)));
        stack.add_named(&self.rpmb, Some(route_stack_name(WorkspaceRoute::Rpmb)));
        stack.add_named(
            &self.bootloader,
            Some(route_stack_name(WorkspaceRoute::Bootloader)),
        );
        stack.add_named(
            &self.device_info.root,
            Some(route_stack_name(WorkspaceRoute::DeviceInfo)),
        );
        stack.add_named(
            &self.advanced,
            Some(route_stack_name(WorkspaceRoute::Advanced)),
        );
    }
}

pub const fn route_stack_name(route: WorkspaceRoute) -> &'static str {
    match route {
        WorkspaceRoute::Connection => "connection",
        WorkspaceRoute::Partitions => "partitions",
        WorkspaceRoute::Scatter => "scatter",
        WorkspaceRoute::Rpmb => "rpmb",
        WorkspaceRoute::Bootloader => "bootloader",
        WorkspaceRoute::DeviceInfo => "device_info",
        WorkspaceRoute::Advanced => "advanced",
    }
}

fn on_off(flag: bool) -> &'static str {
    if flag { "ON" } else { "OFF" }
}

fn build_milestone_stub(
    icon_name: &str,
    title: &str,
    description: &str,
    items: &[&str],
) -> gtk4::Widget {
    // TODO: Replace Milestone 2 placeholder views with full interactive forms in Milestone 2.
    let group = adw::PreferencesGroup::builder()
        .title("Planned Capabilities")
        .build();

    for item in items {
        let row = adw::ActionRow::builder().title(*item).build();
        group.add(&row);
    }

    let clamp = adw::Clamp::builder()
        .maximum_size(580)
        .child(&group)
        .build();

    let status = adw::StatusPage::builder()
        .icon_name(icon_name)
        .title(title)
        .description(description)
        .child(&clamp)
        .build();

    gtk4::ScrolledWindow::builder()
        .hscrollbar_policy(gtk4::PolicyType::Never)
        .hexpand(true)
        .vexpand(true)
        .child(&status)
        .build()
        .upcast()
}
