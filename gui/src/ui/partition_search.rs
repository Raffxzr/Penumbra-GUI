// SPDX-License-Identifier: AGPL-3.0-or-later

#![allow(dead_code)]

use gtk4::prelude::*;
use relm4::ComponentSender;

use crate::app::{AppMsg, PenumbraApp};

pub struct PartitionSearchWidgets {
    pub container: gtk4::Box,
    pub search_entry: gtk4::SearchEntry,
    pub match_label: gtk4::Label,
    pub refresh_button: gtk4::Button,
}

impl PartitionSearchWidgets {
    pub fn new(sender: &ComponentSender<PenumbraApp>) -> Self {
        let container = gtk4::Box::builder()
            .orientation(gtk4::Orientation::Horizontal)
            .spacing(10)
            .build();

        let search_entry = gtk4::SearchEntry::builder()
            .placeholder_text("Filter partitions by name (Ctrl+F)...")
            .hexpand(true)
            .build();
        search_entry.update_property(&[gtk4::accessible::Property::Label("Filter partitions")]);
        {
            let sender = sender.clone();
            search_entry.connect_search_changed(move |entry| {
                sender.input(AppMsg::SetSearchQuery(entry.text().to_string()));
            });
        }

        let match_label = gtk4::Label::builder()
            .label("")
            .css_classes(["dim-meta", "mono-sm"])
            .visible(false)
            .build();

        let refresh_button = gtk4::Button::builder()
            .label("Refresh GPT")
            .icon_name("view-refresh-symbolic")
            .css_classes(["flat", "brand-link"])
            .tooltip_text("Re-read the GPT partition table from the connected device")
            .sensitive(false)
            .build();
        {
            let sender = sender.clone();
            refresh_button.connect_clicked(move |_| sender.input(AppMsg::RefreshPartitions));
        }

        container.append(&search_entry);
        container.append(&match_label);
        container.append(&refresh_button);

        Self {
            container,
            search_entry,
            match_label,
            refresh_button,
        }
    }

    pub fn focus_search(&self) {
        self.search_entry.grab_focus();
    }

    pub fn update(
        &self,
        query: &str,
        visible_count: usize,
        total_count: usize,
        connected: bool,
        busy: bool,
    ) {
        let enabled = connected && !busy;
        self.search_entry.set_sensitive(enabled);
        self.refresh_button.set_sensitive(enabled);

        if query.trim().is_empty() {
            self.match_label.set_visible(false);
        } else {
            self.match_label
                .set_label(&format!("{visible_count} / {total_count} matching"));
            self.match_label.set_visible(true);
        }
    }
}
