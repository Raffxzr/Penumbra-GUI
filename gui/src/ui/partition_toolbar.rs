// SPDX-License-Identifier: AGPL-3.0-or-later

#![allow(dead_code)]

use gtk4::prelude::*;
use relm4::ComponentSender;

use crate::app::{AppMsg, PenumbraApp};

pub struct PartitionToolbarWidgets {
    pub container: gtk4::Box,
    pub read_btn: gtk4::Button,
    pub write_btn: gtk4::Button,
    pub erase_btn: gtk4::Button,
    pub dump_all_btn: gtk4::Button,
    pub write_all_btn: gtk4::Button,
}

impl PartitionToolbarWidgets {
    pub fn new(sender: &ComponentSender<PenumbraApp>) -> Self {
        let container = gtk4::Box::builder()
            .orientation(gtk4::Orientation::Horizontal)
            .spacing(12)
            .build();

        let left_group = gtk4::Box::builder()
            .orientation(gtk4::Orientation::Horizontal)
            .spacing(8)
            .hexpand(true)
            .build();

        let read_btn = gtk4::Button::builder()
            .label("Read Selected (0)")
            .css_classes(["suggested-action"])
            .sensitive(false)
            .tooltip_text("Dump checked partitions as <name>.bin into an output directory")
            .build();
        {
            let sender = sender.clone();
            read_btn.connect_clicked(move |_| sender.input(AppMsg::RequestReadSelected));
        }

        let write_btn = gtk4::Button::builder()
            .label("Write Selected")
            .sensitive(false)
            .tooltip_text("Flash images to checked partitions")
            .build();
        {
            let sender = sender.clone();
            write_btn.connect_clicked(move |_| sender.input(AppMsg::RequestWriteSelected));
        }

        let erase_btn = gtk4::Button::builder()
            .label("Erase Selected")
            .css_classes(["destructive-action"])
            .sensitive(false)
            .tooltip_text("Permanently erase checked partitions on the device")
            .build();
        {
            let sender = sender.clone();
            erase_btn.connect_clicked(move |_| sender.input(AppMsg::RequestEraseSelected));
        }

        left_group.append(&read_btn);
        left_group.append(&write_btn);
        left_group.append(&erase_btn);

        let right_group = gtk4::Box::builder()
            .orientation(gtk4::Orientation::Horizontal)
            .spacing(8)
            .build();

        let dump_all_btn = gtk4::Button::builder()
            .label("Dump All")
            .sensitive(false)
            .tooltip_text("Dump all partitions except userdata into a directory")
            .build();
        {
            let sender = sender.clone();
            dump_all_btn.connect_clicked(move |_| sender.input(AppMsg::RequestDumpAll));
        }

        let write_all_btn = gtk4::Button::builder()
            .label("Write All")
            .sensitive(false)
            .tooltip_text("Flash all matching <name>.bin images from a directory")
            .build();
        {
            let sender = sender.clone();
            write_all_btn.connect_clicked(move |_| sender.input(AppMsg::RequestWriteAll));
        }

        right_group.append(&dump_all_btn);
        right_group.append(&write_all_btn);

        container.append(&left_group);
        container.append(&right_group);

        Self {
            container,
            read_btn,
            write_btn,
            erase_btn,
            dump_all_btn,
            write_all_btn,
        }
    }

    pub fn update(&self, selected_count: usize, total_partitions: usize, connected: bool, busy: bool) {
        self.read_btn
            .set_label(&format!("Read Selected ({selected_count})"));

        let selection_enabled = connected && !busy && selected_count > 0;
        let bulk_enabled = connected && !busy && total_partitions > 0;

        self.read_btn.set_sensitive(selection_enabled);
        self.write_btn.set_sensitive(selection_enabled);
        self.erase_btn.set_sensitive(selection_enabled);
        self.dump_all_btn.set_sensitive(bulk_enabled);
        self.write_all_btn.set_sensitive(bulk_enabled);
    }
}
