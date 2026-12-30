// SPDX-License-Identifier: AGPL-3.0-or-later

#![allow(dead_code)]

use adw::prelude::*;
use human_bytes::human_bytes;
use libadwaita as adw;
use penumbra::RPMB_FRAME_DATA_SZ;
use relm4::ComponentSender;

use crate::app::{AppMsg, PenumbraApp};
use crate::models::{
    DevInfoView,
    RpmbRegionOption,
    parse_optional_u32_decimal,
    parse_u32_decimal,
};

pub struct RpmbViewWidgets {
    pub root: gtk4::ScrolledWindow,
    storage_row: adw::ActionRow,
    region_row: adw::ComboRow,
    start_sector_row: adw::EntryRow,
    num_sectors_row: adw::EntryRow,
    validation_label: gtk4::Label,
    read_btn: gtk4::Button,
    write_btn: gtk4::Button,
    erase_btn: gtk4::Button,
}

impl RpmbViewWidgets {
    pub fn new(sender: &ComponentSender<PenumbraApp>) -> Self {
        let info_group = adw::PreferencesGroup::builder()
            .title("RPMB Storage")
            .description(
                "Replay Protected Memory Block access requires DA extensions loaded on the connected device.",
            )
            .build();

        let storage_row = adw::ActionRow::builder()
            .title("Detected RPMB Capacity")
            .subtitle("Waiting for connected device")
            .build();
        info_group.add(&storage_row);

        let params_group = adw::PreferencesGroup::builder()
            .title("RPMB Parameters")
            .description(
                "Leave Sector Count blank to cover all remaining sectors from Start Sector.",
            )
            .build();

        let region_labels: Vec<&str> = RpmbRegionOption::ALL.iter().map(|r| r.label()).collect();
        let region_model = gtk4::StringList::new(&region_labels);
        let region_row = adw::ComboRow::builder()
            .title("RPMB Region")
            .subtitle("eMMC devices always use Region 0")
            .model(&region_model)
            .selected(RpmbRegionOption::R0.to_index())
            .build();

        let start_sector_row = adw::EntryRow::builder()
            .title("Start Sector (decimal, default 0)")
            .text("0")
            .build();

        let num_sectors_row = adw::EntryRow::builder()
            .title("Sector Count (optional, 256 B per sector)")
            .text("")
            .build();

        let validation_label = gtk4::Label::builder()
            .label("")
            .visible(false)
            .wrap(true)
            .halign(gtk4::Align::Start)
            .margin_top(6)
            .css_classes(["badge-invalid"])
            .build();

        params_group.add(&region_row);
        params_group.add(&start_sector_row);
        params_group.add(&num_sectors_row);
        params_group.add(&validation_label);

        let actions_group = adw::PreferencesGroup::builder()
            .title("RPMB Operations")
            .description(
                "Write and Erase operations modify protected hardware storage and require confirmation.",
            )
            .build();

        let read_btn = gtk4::Button::builder()
            .label("Read RPMB...")
            .valign(gtk4::Align::Center)
            .sensitive(false)
            .css_classes(["suggested-action"])
            .tooltip_text("Dump RPMB sectors to a local binary file")
            .build();

        let read_row = adw::ActionRow::builder()
            .title("Read RPMB")
            .subtitle("Save RPMB contents to a local binary dump (defaults to rpmb_<socid>.bin)")
            .build();
        read_row.add_suffix(&read_btn);

        let write_btn = gtk4::Button::builder()
            .label("Write RPMB...")
            .valign(gtk4::Align::Center)
            .sensitive(false)
            .tooltip_text("Select a binary image to flash into RPMB after confirmation")
            .build();

        let write_row = adw::ActionRow::builder()
            .title("Write RPMB")
            .subtitle("Flash a binary dump into the selected RPMB region and sector range")
            .build();
        write_row.add_suffix(&write_btn);

        let erase_btn = gtk4::Button::builder()
            .label("Erase RPMB")
            .valign(gtk4::Align::Center)
            .sensitive(false)
            .css_classes(["destructive-action"])
            .tooltip_text("Erase the selected RPMB sector range after confirmation")
            .build();

        let erase_row = adw::ActionRow::builder()
            .title("Erase RPMB")
            .subtitle("Zero out the selected RPMB sectors permanently")
            .build();
        erase_row.add_suffix(&erase_btn);

        actions_group.add(&read_row);
        actions_group.add(&write_row);
        actions_group.add(&erase_row);

        {
            let sender = sender.clone();
            let region_row = region_row.clone();
            let start_row = start_sector_row.clone();
            let count_row = num_sectors_row.clone();
            let err_label = validation_label.clone();
            read_btn.connect_clicked(move |_| {
                if let Some((region, start_sector, num_sectors)) =
                    read_validated_params(&region_row, &start_row, &count_row, &err_label)
                {
                    sender.input(AppMsg::RequestReadRpmb {
                        region,
                        start_sector,
                        num_sectors,
                    });
                }
            });
        }

        {
            let sender = sender.clone();
            let region_row = region_row.clone();
            let start_row = start_sector_row.clone();
            let count_row = num_sectors_row.clone();
            let err_label = validation_label.clone();
            write_btn.connect_clicked(move |_| {
                if let Some((region, start_sector, num_sectors)) =
                    read_validated_params(&region_row, &start_row, &count_row, &err_label)
                {
                    sender.input(AppMsg::RequestWriteRpmb {
                        region,
                        start_sector,
                        num_sectors,
                    });
                }
            });
        }

        {
            let sender = sender.clone();
            let region_row = region_row.clone();
            let start_row = start_sector_row.clone();
            let count_row = num_sectors_row.clone();
            let err_label = validation_label.clone();
            erase_btn.connect_clicked(move |_| {
                if let Some((region, start_sector, num_sectors)) =
                    read_validated_params(&region_row, &start_row, &count_row, &err_label)
                {
                    sender.input(AppMsg::RequestEraseRpmb {
                        region,
                        start_sector,
                        num_sectors,
                    });
                }
            });
        }

        let page = adw::PreferencesPage::new();
        page.add(&info_group);
        page.add(&params_group);
        page.add(&actions_group);

        let root = gtk4::ScrolledWindow::builder()
            .hscrollbar_policy(gtk4::PolicyType::Never)
            .hexpand(true)
            .vexpand(true)
            .child(&page)
            .build();

        Self {
            root,
            storage_row,
            region_row,
            start_sector_row,
            num_sectors_row,
            validation_label,
            read_btn,
            write_btn,
            erase_btn,
        }
    }

    pub fn update(&self, info: Option<&DevInfoView>, connected: bool, busy: bool) {
        let interactive = connected && !busy;
        self.region_row.set_sensitive(interactive);
        self.start_sector_row.set_sensitive(interactive);
        self.num_sectors_row.set_sensitive(interactive);
        self.read_btn.set_sensitive(interactive);
        self.write_btn.set_sensitive(interactive);
        self.erase_btn.set_sensitive(interactive);

        match info.and_then(|d| d.storage.as_ref()) {
            Some(storage) if storage.rpmb_size > 0 => {
                self.storage_row.set_subtitle(&format!(
                    "{} | {} ({} sectors x {} B)",
                    storage.kind_name,
                    human_bytes(storage.rpmb_size as f64),
                    storage.rpmb_max_sectors(),
                    RPMB_FRAME_DATA_SZ
                ));
            }
            Some(storage) => {
                self.storage_row.set_subtitle(&format!(
                    "{} | Storage reports 0 RPMB bytes (DA extensions may still report RPMB regions)",
                    storage.kind_name
                ));
            }
            None if connected => {
                self.storage_row
                    .set_subtitle("Storage geometry unavailable; DA extensions will be queried on run");
            }
            None => {
                self.storage_row
                    .set_subtitle("Connect a device in DA mode to inspect RPMB geometry");
            }
        }
    }
}

fn read_validated_params(
    region_row: &adw::ComboRow,
    start_row: &adw::EntryRow,
    count_row: &adw::EntryRow,
    validation_label: &gtk4::Label,
) -> Option<(RpmbRegionOption, u32, Option<u32>)> {
    let start_sector = match parse_u32_decimal(&start_row.text(), "Start Sector") {
        Ok(val) => val,
        Err(err) => {
            validation_label.set_label(&err);
            validation_label.set_visible(true);
            return None;
        }
    };
    let num_sectors = match parse_optional_u32_decimal(&count_row.text(), "Sector Count") {
        Ok(val) => val,
        Err(err) => {
            validation_label.set_label(&err);
            validation_label.set_visible(true);
            return None;
        }
    };
    validation_label.set_visible(false);
    let region = RpmbRegionOption::from_index(region_row.selected());
    Some((region, start_sector, num_sectors))
}
