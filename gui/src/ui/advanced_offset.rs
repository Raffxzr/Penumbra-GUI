// SPDX-License-Identifier: AGPL-3.0-or-later

#![allow(dead_code)]

use adw::prelude::*;
use libadwaita as adw;
use relm4::ComponentSender;

use crate::app::{AppMsg, PenumbraApp};
use crate::models::{DevInfoView, StorageSectionOption};
use crate::validators::numeric::{
    parse_positive_u64_hex_or_dec,
    parse_u64_hex_or_dec,
    validate_offset_range,
};

pub struct OffsetFlashPanelWidgets {
    pub root: gtk4::ScrolledWindow,
    section_row: adw::ComboRow,
    offset_row: adw::EntryRow,
    length_row: adw::EntryRow,
    validation_label: gtk4::Label,
    read_btn: gtk4::Button,
    write_btn: gtk4::Button,
    erase_btn: gtk4::Button,
    region_hint: adw::ActionRow,
}

impl OffsetFlashPanelWidgets {
    pub fn new(sender: &ComponentSender<PenumbraApp>) -> Self {
        let params_group = adw::PreferencesGroup::builder()
            .title("Raw Offset Parameters")
            .description(
                "Accepts decimal or 0x-prefixed hex values. Addresses are relative to the selected storage section.",
            )
            .build();

        let section_labels: Vec<&str> = StorageSectionOption::ALL
            .iter()
            .map(|s| s.label())
            .collect();
        let section_model = gtk4::StringList::new(&section_labels);
        let section_row = adw::ComboRow::builder()
            .title("Storage Section")
            .model(&section_model)
            .selected(StorageSectionOption::User.to_index())
            .build();

        let region_hint = adw::ActionRow::builder()
            .title("Detected Geometry")
            .subtitle("Connect a device in DA mode to inspect storage section sizes.")
            .build();

        let offset_row = adw::EntryRow::builder()
            .title("Start Offset (hex e.g. 0x0 or decimal)")
            .text("0x0")
            .build();

        let length_row = adw::EntryRow::builder()
            .title("Length in Bytes (hex e.g. 0x40000 or decimal)")
            .text("0x40000")
            .build();

        let validation_label = gtk4::Label::builder()
            .label("")
            .visible(false)
            .wrap(true)
            .halign(gtk4::Align::Start)
            .margin_top(6)
            .css_classes(["badge-invalid"])
            .build();

        params_group.add(&section_row);
        params_group.add(&region_hint);
        params_group.add(&offset_row);
        params_group.add(&length_row);
        params_group.add(&validation_label);

        let actions_group = adw::PreferencesGroup::builder()
            .title("Offset Flash Actions")
            .description(
                "Write Offset and Erase Offset modify raw flash storage directly and require confirmation.",
            )
            .build();

        let read_btn = gtk4::Button::builder()
            .label("Read Offset...")
            .valign(gtk4::Align::Center)
            .sensitive(false)
            .css_classes(["suggested-action"])
            .tooltip_text("Read raw flash range and save to a binary file")
            .build();
        let read_row = adw::ActionRow::builder()
            .title("Read Offset (ro)")
            .subtitle("Dump raw bytes from the selected storage section to a local file")
            .build();
        read_row.add_suffix(&read_btn);

        let write_btn = gtk4::Button::builder()
            .label("Write Offset...")
            .valign(gtk4::Align::Center)
            .sensitive(false)
            .tooltip_text("Select an input binary and flash it at the specified offset")
            .build();
        let write_row = adw::ActionRow::builder()
            .title("Write Offset (wo)")
            .subtitle("Write the first Length bytes of a local file to the target offset")
            .build();
        write_row.add_suffix(&write_btn);

        let erase_btn = gtk4::Button::builder()
            .label("Erase Offset")
            .valign(gtk4::Align::Center)
            .sensitive(false)
            .css_classes(["destructive-action"])
            .tooltip_text("Erase the specified raw flash range after confirmation")
            .build();
        let erase_row = adw::ActionRow::builder()
            .title("Erase Offset (eo)")
            .subtitle("Permanently wipe the specified byte range in the selected section")
            .build();
        erase_row.add_suffix(&erase_btn);

        actions_group.add(&read_row);
        actions_group.add(&write_row);
        actions_group.add(&erase_row);

        {
            let sender = sender.clone();
            let section_row = section_row.clone();
            let offset_row = offset_row.clone();
            let length_row = length_row.clone();
            let err_label = validation_label.clone();
            read_btn.connect_clicked(move |_| {
                if let Some((section, address, length)) =
                    validate_inputs(&section_row, &offset_row, &length_row, &err_label)
                {
                    sender.input(AppMsg::RequestReadOffset {
                        section,
                        address,
                        length,
                    });
                }
            });
        }

        {
            let sender = sender.clone();
            let section_row = section_row.clone();
            let offset_row = offset_row.clone();
            let length_row = length_row.clone();
            let err_label = validation_label.clone();
            write_btn.connect_clicked(move |_| {
                if let Some((section, address, length)) =
                    validate_inputs(&section_row, &offset_row, &length_row, &err_label)
                {
                    sender.input(AppMsg::RequestWriteOffset {
                        section,
                        address,
                        length,
                    });
                }
            });
        }

        {
            let sender = sender.clone();
            let section_row = section_row.clone();
            let offset_row = offset_row.clone();
            let length_row = length_row.clone();
            let err_label = validation_label.clone();
            erase_btn.connect_clicked(move |_| {
                if let Some((section, address, length)) =
                    validate_inputs(&section_row, &offset_row, &length_row, &err_label)
                {
                    sender.input(AppMsg::RequestEraseOffset {
                        section,
                        address,
                        length,
                    });
                }
            });
        }

        let page = adw::PreferencesPage::new();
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
            section_row,
            offset_row,
            length_row,
            validation_label,
            read_btn,
            write_btn,
            erase_btn,
            region_hint,
        }
    }

    pub fn update(&self, info: Option<&DevInfoView>, connected: bool, busy: bool) {
        let interactive = connected && !busy;
        self.section_row.set_sensitive(interactive);
        self.offset_row.set_sensitive(interactive);
        self.length_row.set_sensitive(interactive);
        self.read_btn.set_sensitive(interactive);
        self.write_btn.set_sensitive(interactive);
        self.erase_btn.set_sensitive(interactive);

        if let Some(storage) = info.and_then(|d| d.storage.as_ref()) {
            self.region_hint.set_subtitle(&format!(
                "{} | USER: 0x{:X} | BOOT1: 0x{:X} | BOOT2: 0x{:X}",
                storage.kind_name, storage.user_size, storage.pl1_size, storage.pl2_size
            ));
        } else if connected {
            self.region_hint
                .set_subtitle("Storage geometry unavailable; bounds will be checked on execution.");
        } else {
            self.region_hint
                .set_subtitle("Connect a device in DA mode to use raw offset flash operations.");
        }
    }
}

fn validate_inputs(
    section_row: &adw::ComboRow,
    offset_row: &adw::EntryRow,
    length_row: &adw::EntryRow,
    validation_label: &gtk4::Label,
) -> Option<(StorageSectionOption, u64, u64)> {
    let address = match parse_u64_hex_or_dec(&offset_row.text(), "Start Offset") {
        Ok(v) => v,
        Err(err) => {
            validation_label.set_label(&err);
            validation_label.set_visible(true);
            return None;
        }
    };
    let length = match parse_positive_u64_hex_or_dec(&length_row.text(), "Length") {
        Ok(v) => v,
        Err(err) => {
            validation_label.set_label(&err);
            validation_label.set_visible(true);
            return None;
        }
    };
    if let Err(err) = validate_offset_range(address, length, None) {
        validation_label.set_label(&err);
        validation_label.set_visible(true);
        return None;
    }

    validation_label.set_visible(false);
    let section = StorageSectionOption::from_index(section_row.selected());
    Some((section, address, length))
}
