// SPDX-License-Identifier: AGPL-3.0-or-later

#![allow(dead_code)]

use std::cell::RefCell;
use std::rc::Rc;

use adw::prelude::*;
use human_bytes::human_bytes;
use libadwaita as adw;
use relm4::ComponentSender;

use crate::app::{AppMsg, PenumbraApp};
use crate::models::{DevInfoView, DeviceConnectionState};

pub struct DeviceInfoPageWidgets {
    pub root: gtk4::ScrolledWindow,
    refresh_storage_btn: gtk4::Button,
    copy_all_btn: gtk4::Button,
    conn_mode_row: adw::ActionRow,
    port_row: adw::ActionRow,
    part_count_row: adw::ActionRow,
    chip_row: adw::ActionRow,
    hw_code_row: adw::ActionRow,
    hw_code_copy_btn: gtk4::Button,
    hw_code_value: Rc<RefCell<String>>,
    versions_row: adw::ActionRow,
    soc_id_row: adw::ActionRow,
    soc_id_copy_btn: gtk4::Button,
    soc_id_value: Rc<RefCell<String>>,
    meid_row: adw::ActionRow,
    meid_copy_btn: gtk4::Button,
    meid_value: Rc<RefCell<String>>,
    security_row: adw::ActionRow,
    sbc_badge: gtk4::Label,
    sla_badge: gtk4::Label,
    daa_badge: gtk4::Label,
    storage_kind_row: adw::ActionRow,
    storage_total_row: adw::ActionRow,
    storage_regions_row: adw::ActionRow,
    storage_gp_row: adw::ActionRow,
    storage_cid_row: adw::ActionRow,
    cid_copy_btn: gtk4::Button,
    cid_value: Rc<RefCell<String>>,
}

impl DeviceInfoPageWidgets {
    pub fn new(sender: &ComponentSender<PenumbraApp>) -> Self {
        let header_actions = gtk4::Box::builder()
            .orientation(gtk4::Orientation::Horizontal)
            .spacing(8)
            .valign(gtk4::Align::Center)
            .build();

        let refresh_storage_btn = gtk4::Button::builder()
            .label("Refresh Storage")
            .sensitive(false)
            .tooltip_text("Re-query storage geometry from the connected Download Agent")
            .build();
        {
            let sender = sender.clone();
            refresh_storage_btn
                .connect_clicked(move |_| sender.input(AppMsg::RefreshStorageInfo));
        }

        let copy_all_btn = gtk4::Button::builder()
            .label("Copy All Info")
            .sensitive(false)
            .css_classes(["suggested-action"])
            .tooltip_text("Copy complete device and storage report to clipboard")
            .build();
        {
            let sender = sender.clone();
            copy_all_btn.connect_clicked(move |_| sender.input(AppMsg::CopyAllDeviceInfo));
        }

        header_actions.append(&refresh_storage_btn);
        header_actions.append(&copy_all_btn);

        let session_group = adw::PreferencesGroup::builder()
            .title("Connection & Session")
            .description("Active transport mode and detected GPT partition count.")
            .header_suffix(&header_actions)
            .build();

        let conn_mode_row = Self::info_row("Connection Mode");
        let port_row = Self::info_row("USB Port");
        let part_count_row = Self::info_row("GPT Partitions");

        session_group.add(&conn_mode_row);
        session_group.add(&port_row);
        session_group.add(&part_count_row);

        let soc_group = adw::PreferencesGroup::builder()
            .title("SoC & Security")
            .description("Hardware identifiers reported by the BROM/Preloader handshake.")
            .build();

        let chip_row = Self::info_row("Chipset");
        let hw_code_row = Self::info_row("HW Code / Subcode");
        let (hw_code_copy_btn, hw_code_value) =
            Self::copy_button("HW Code", "Copy HW Code to clipboard", sender);
        hw_code_row.add_suffix(&hw_code_copy_btn);

        let versions_row = Self::info_row("HW / SW Version");

        let soc_id_row = Self::info_row("SOC ID");
        let (soc_id_copy_btn, soc_id_value) =
            Self::copy_button("SOC ID", "Copy SOC ID to clipboard", sender);
        soc_id_row.add_suffix(&soc_id_copy_btn);

        let meid_row = Self::info_row("MEID");
        let (meid_copy_btn, meid_value) =
            Self::copy_button("MEID", "Copy MEID to clipboard", sender);
        meid_row.add_suffix(&meid_copy_btn);

        let security_row = adw::ActionRow::builder()
            .title("Security Config (SBC / SLA / DAA)")
            .subtitle("Waiting for connected device")
            .build();

        let flags_box = gtk4::Box::builder()
            .orientation(gtk4::Orientation::Horizontal)
            .spacing(6)
            .valign(gtk4::Align::Center)
            .build();
        let sbc_badge = Self::flag_badge("SBC: --");
        let sla_badge = Self::flag_badge("SLA: --");
        let daa_badge = Self::flag_badge("DAA: --");
        flags_box.append(&sbc_badge);
        flags_box.append(&sla_badge);
        flags_box.append(&daa_badge);
        security_row.add_suffix(&flags_box);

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
            .description("Flash geometry and identification reported by the Download Agent.")
            .build();

        let storage_kind_row = Self::info_row("Storage Type & Block Size");
        let storage_total_row = Self::info_row("Total Capacity");
        let storage_regions_row = Self::info_row("Boot 1 / Boot 2 / User / RPMB");
        let storage_gp_row = Self::info_row("eMMC General Purpose (GP1 - GP4)");
        storage_gp_row.set_visible(false);

        let storage_cid_row = Self::info_row("Storage CID");
        let (cid_copy_btn, cid_value) =
            Self::copy_button("Storage CID", "Copy Storage CID to clipboard", sender);
        storage_cid_row.add_suffix(&cid_copy_btn);
        storage_cid_row.set_visible(false);

        storage_group.add(&storage_kind_row);
        storage_group.add(&storage_total_row);
        storage_group.add(&storage_regions_row);
        storage_group.add(&storage_gp_row);
        storage_group.add(&storage_cid_row);

        let page = adw::PreferencesPage::new();
        page.add(&session_group);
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
            refresh_storage_btn,
            copy_all_btn,
            conn_mode_row,
            port_row,
            part_count_row,
            chip_row,
            hw_code_row,
            hw_code_copy_btn,
            hw_code_value,
            versions_row,
            soc_id_row,
            soc_id_copy_btn,
            soc_id_value,
            meid_row,
            meid_copy_btn,
            meid_value,
            security_row,
            sbc_badge,
            sla_badge,
            daa_badge,
            storage_kind_row,
            storage_total_row,
            storage_regions_row,
            storage_gp_row,
            storage_cid_row,
            cid_copy_btn,
            cid_value,
        }
    }

    fn info_row(title: &str) -> adw::ActionRow {
        adw::ActionRow::builder()
            .title(title)
            .subtitle("Waiting for connected device")
            .subtitle_selectable(true)
            .build()
    }

    fn flag_badge(text: &str) -> gtk4::Label {
        gtk4::Label::builder()
            .label(text)
            .css_classes(["badge-muted", "mono-sm"])
            .build()
    }

    fn copy_button(
        label: &'static str,
        tooltip: &'static str,
        sender: &ComponentSender<PenumbraApp>,
    ) -> (gtk4::Button, Rc<RefCell<String>>) {
        let value = Rc::new(RefCell::new(String::new()));
        let btn = gtk4::Button::builder()
            .icon_name("edit-copy-symbolic")
            .valign(gtk4::Align::Center)
            .sensitive(false)
            .tooltip_text(tooltip)
            .css_classes(["flat"])
            .build();
        btn.update_property(&[gtk4::accessible::Property::Label(tooltip)]);
        {
            let sender = sender.clone();
            let value_ref = Rc::clone(&value);
            btn.connect_clicked(move |_| {
                let text = value_ref.borrow().clone();
                if !text.is_empty() {
                    sender.input(AppMsg::CopyText { label, value: text });
                }
            });
        }
        (btn, value)
    }

    pub fn update(
        &self,
        info: Option<&DevInfoView>,
        connection: DeviceConnectionState,
        port_name: Option<&str>,
        partition_count: usize,
        busy: bool,
    ) {
        self.conn_mode_row.set_subtitle(connection.pill_label());
        self.port_row
            .set_subtitle(port_name.unwrap_or("No active USB port"));
        self.part_count_row.set_subtitle(&format!(
            "{partition_count} partition(s)"
        ));

        self.refresh_storage_btn
            .set_sensitive(connection.is_connected() && !busy);
        self.copy_all_btn.set_sensitive(info.is_some());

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
            self.storage_gp_row.set_visible(false);
            self.storage_cid_row.set_visible(false);
            self.hw_code_copy_btn.set_sensitive(false);
            self.soc_id_copy_btn.set_sensitive(false);
            self.meid_copy_btn.set_sensitive(false);
            self.cid_copy_btn.set_sensitive(false);
            update_flag_badge(&self.sbc_badge, "SBC", None);
            update_flag_badge(&self.sla_badge, "SLA", None);
            update_flag_badge(&self.daa_badge, "DAA", None);
            return;
        };

        self.chip_row.set_subtitle(&info.chipset_name);
        let hw_hex = info.hw_code_hex();
        self.hw_code_row
            .set_subtitle(&format!("{hw_hex} / 0x{:04X}", info.hw_subcode));
        *self.hw_code_value.borrow_mut() = hw_hex;
        self.hw_code_copy_btn.set_sensitive(true);

        self.versions_row.set_subtitle(&format!(
            "HW 0x{:04X} | SW 0x{:04X}",
            info.hw_ver, info.sw_ver
        ));

        let soc_valid = is_meaningful_hex(&info.soc_id_hex);
        self.soc_id_row.set_subtitle(if soc_valid {
            &info.soc_id_hex
        } else {
            "Not reported"
        });
        *self.soc_id_value.borrow_mut() = if soc_valid {
            info.soc_id_hex.clone()
        } else {
            String::new()
        };
        self.soc_id_copy_btn.set_sensitive(soc_valid);

        let meid_valid = is_meaningful_hex(&info.meid_hex);
        self.meid_row.set_subtitle(if meid_valid {
            &info.meid_hex
        } else {
            "Not reported"
        });
        *self.meid_value.borrow_mut() = if meid_valid {
            info.meid_hex.clone()
        } else {
            String::new()
        };
        self.meid_copy_btn.set_sensitive(meid_valid);

        self.security_row.set_subtitle(&format!(
            "SBC: {} | SLA: {} | DAA: {}",
            on_off(info.sbc),
            on_off(info.sla),
            on_off(info.daa)
        ));
        update_flag_badge(&self.sbc_badge, "SBC", Some(info.sbc));
        update_flag_badge(&self.sla_badge, "SLA", Some(info.sla));
        update_flag_badge(&self.daa_badge, "DAA", Some(info.daa));

        if let Some(ref storage) = info.storage {
            self.storage_kind_row.set_subtitle(&format!(
                "{} (block size: {} bytes)",
                storage.kind_name, storage.block_size
            ));
            self.storage_total_row.set_subtitle(&format!(
                "{} ({} bytes)",
                human_bytes(storage.total_size as f64),
                storage.total_size
            ));
            self.storage_regions_row.set_subtitle(&format!(
                "PL1: {} | PL2: {} | USER: {} | RPMB: {}",
                human_bytes(storage.pl1_size as f64),
                human_bytes(storage.pl2_size as f64),
                human_bytes(storage.user_size as f64),
                human_bytes(storage.rpmb_size as f64),
            ));

            if let Some([gp1, gp2, gp3, gp4]) = storage.gp_sizes
                && (gp1 | gp2 | gp3 | gp4) > 0
            {
                self.storage_gp_row.set_subtitle(&format!(
                    "GP1: {} | GP2: {} | GP3: {} | GP4: {}",
                    human_bytes(gp1 as f64),
                    human_bytes(gp2 as f64),
                    human_bytes(gp3 as f64),
                    human_bytes(gp4 as f64),
                ));
                self.storage_gp_row.set_visible(true);
            } else {
                self.storage_gp_row.set_visible(false);
            }

            let cid_valid = is_meaningful_hex(&storage.cid_hex);
            if cid_valid {
                self.storage_cid_row.set_subtitle(&storage.cid_hex);
                *self.cid_value.borrow_mut() = storage.cid_hex.clone();
                self.storage_cid_row.set_visible(true);
                self.cid_copy_btn.set_sensitive(true);
            } else {
                *self.cid_value.borrow_mut() = String::new();
                self.storage_cid_row.set_visible(false);
                self.cid_copy_btn.set_sensitive(false);
            }
        } else {
            self.storage_kind_row.set_subtitle("Unavailable");
            self.storage_total_row.set_subtitle("Unavailable");
            self.storage_regions_row.set_subtitle("Unavailable");
            self.storage_gp_row.set_visible(false);
            self.storage_cid_row.set_visible(false);
            self.cid_copy_btn.set_sensitive(false);
        }
    }
}

fn on_off(flag: bool) -> &'static str {
    if flag { "ON" } else { "OFF" }
}

fn is_meaningful_hex(raw: &str) -> bool {
    !raw.is_empty() && !raw.chars().all(|c| c == '0')
}

fn update_flag_badge(label: &gtk4::Label, name: &str, state: Option<bool>) {
    label.remove_css_class("security-flag-on");
    label.remove_css_class("security-flag-off");
    label.remove_css_class("badge-muted");

    match state {
        Some(true) => {
            label.set_label(&format!("{name}: ON"));
            label.add_css_class("security-flag-on");
        }
        Some(false) => {
            label.set_label(&format!("{name}: OFF"));
            label.add_css_class("security-flag-off");
        }
        None => {
            label.set_label(&format!("{name}: --"));
            label.add_css_class("badge-muted");
        }
    }
}
