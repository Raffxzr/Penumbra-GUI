// SPDX-License-Identifier: AGPL-3.0-or-later

#![allow(dead_code)]

use std::cell::Cell;
use std::rc::Rc;

use gtk4::prelude::*;
use human_bytes::human_bytes;
use relm4::ComponentSender;

use crate::app::{AppMsg, PenumbraApp};
use crate::models::PartitionRow;

pub struct PartitionTableWidgets {
    pub container: gtk4::Box,
    pub select_all_check: gtk4::CheckButton,
    pub list_box: gtk4::ListBox,
    pub empty_label: gtk4::Label,
    pub footer_summary: gtk4::Label,
    pub footer_refresh_btn: gtk4::Button,
    sender: ComponentSender<PenumbraApp>,
    syncing_select_all: Rc<Cell<bool>>,
    last_render_sig: Cell<u64>,
}

impl PartitionTableWidgets {
    pub fn new(sender: &ComponentSender<PenumbraApp>) -> Self {
        let container = gtk4::Box::builder()
            .orientation(gtk4::Orientation::Vertical)
            .vexpand(true)
            .hexpand(true)
            .css_classes(["partition-card"])
            .build();

        let header = gtk4::Box::builder()
            .orientation(gtk4::Orientation::Horizontal)
            .spacing(12)
            .css_classes(["partition-table-header"])
            .build();

        let select_all_check = gtk4::CheckButton::new();
        select_all_check.update_property(&[gtk4::accessible::Property::Label(
            "Select all visible partitions",
        )]);
        let syncing_select_all = Rc::new(Cell::new(false));
        {
            let sender = sender.clone();
            let syncing = syncing_select_all.clone();
            select_all_check.connect_toggled(move |check| {
                if syncing.get() {
                    return;
                }
                sender.input(AppMsg::SelectAllFiltered(check.is_active()));
            });
        }

        let name_col = header_label("PARTITION", 180, true);
        let offset_col = header_label("START OFFSET", 140, false);
        let size_col = header_label("SIZE", 90, false);
        let section_col = header_label("SECTION", 80, false);
        let actions_col = header_label("ACTIONS", 170, false);

        header.append(&select_all_check);
        header.append(&name_col);
        header.append(&offset_col);
        header.append(&size_col);
        header.append(&section_col);
        header.append(&actions_col);

        let list_box = gtk4::ListBox::builder()
            .selection_mode(gtk4::SelectionMode::None)
            .build();

        let empty_label = gtk4::Label::builder()
            .label("No partitions loaded yet. Connect a device in DA mode to read the GPT table.")
            .margin_top(28)
            .margin_bottom(28)
            .margin_start(16)
            .margin_end(16)
            .wrap(true)
            .justify(gtk4::Justification::Center)
            .css_classes(["dim-meta"])
            .build();
        list_box.set_placeholder(Some(&empty_label));

        let scrolled = gtk4::ScrolledWindow::builder()
            .hscrollbar_policy(gtk4::PolicyType::Never)
            .vexpand(true)
            .hexpand(true)
            .child(&list_box)
            .build();

        let footer = gtk4::Box::builder()
            .orientation(gtk4::Orientation::Horizontal)
            .spacing(12)
            .css_classes(["partition-table-footer"])
            .build();

        let footer_summary = gtk4::Label::builder()
            .label("0 partitions | 0 selected")
            .halign(gtk4::Align::Start)
            .hexpand(true)
            .css_classes(["dim-meta", "mono-sm"])
            .build();

        let footer_refresh_btn = gtk4::Button::builder()
            .label("Refresh GPT")
            .css_classes(["flat", "brand-link"])
            .sensitive(false)
            .build();
        {
            let sender = sender.clone();
            footer_refresh_btn.connect_clicked(move |_| sender.input(AppMsg::RefreshPartitions));
        }

        footer.append(&footer_summary);
        footer.append(&footer_refresh_btn);

        container.append(&header);
        container.append(&scrolled);
        container.append(&footer);

        Self {
            container,
            select_all_check,
            list_box,
            empty_label,
            footer_summary,
            footer_refresh_btn,
            sender: sender.clone(),
            syncing_select_all,
            last_render_sig: Cell::new(0),
        }
    }

    pub fn update(
        &self,
        partitions: &[PartitionRow],
        query: &str,
        connected: bool,
        busy: bool,
        active_partition_name: Option<&str>,
    ) {
        let needle = query.trim().to_ascii_lowercase();
        let filtered: Vec<&PartitionRow> = partitions
            .iter()
            .filter(|row| needle.is_empty() || row.name.to_ascii_lowercase().contains(&needle))
            .collect();

        let selected_count = partitions.iter().filter(|row| row.selected).count();
        let selected_bytes: u64 = partitions
            .iter()
            .filter(|row| row.selected)
            .map(|row| row.size)
            .sum();

        if partitions.is_empty() {
            self.empty_label.set_label(
                "No partitions loaded yet. Connect a device in DA mode to read the GPT table.",
            );
        } else if filtered.is_empty() {
            self.empty_label
                .set_label(&format!("No partitions match '{query}'. Clear the search box to show all."));
        }

        let summary = if selected_count > 0 {
            format!(
                "{} partitions ({} shown) | {} selected ({}) | Dump All skips userdata",
                partitions.len(),
                filtered.len(),
                selected_count,
                human_bytes(selected_bytes as f64)
            )
        } else {
            format!(
                "{} partitions ({} shown) | 0 selected | Dump All skips userdata",
                partitions.len(),
                filtered.len()
            )
        };
        self.footer_summary.set_label(&summary);

        let all_visible_selected =
            !filtered.is_empty() && filtered.iter().all(|row| row.selected);
        self.syncing_select_all.set(true);
        self.select_all_check.set_active(all_visible_selected);
        self.select_all_check
            .set_sensitive(connected && !busy && !filtered.is_empty());
        self.syncing_select_all.set(false);
        self.footer_refresh_btn.set_sensitive(connected && !busy);

        let sig = compute_render_signature(&filtered, busy, active_partition_name);
        if busy {
            self.list_box.set_sensitive(false);
            self.list_box.add_css_class("partition-row-locked");
        } else {
            self.list_box.set_sensitive(true);
            self.list_box.remove_css_class("partition-row-locked");
        }
        if sig == self.last_render_sig.get() {
            return;
        }
        self.last_render_sig.set(sig);

        while let Some(child) = self.list_box.first_child() {
            self.list_box.remove(&child);
        }

        for row in filtered {
            let row_widget = self.build_row(row, busy, active_partition_name);
            self.list_box.append(&row_widget);
        }
    }

    fn build_row(
        &self,
        part: &PartitionRow,
        busy: bool,
        active_partition_name: Option<&str>,
    ) -> gtk4::ListBoxRow {
        let hbox = gtk4::Box::builder()
            .orientation(gtk4::Orientation::Horizontal)
            .spacing(12)
            .css_classes(["partition-row"])
            .build();

        if busy {
            hbox.add_css_class("partition-row-locked");
        }

        let check = gtk4::CheckButton::builder()
            .active(part.selected)
            .sensitive(!busy)
            .build();
        check.update_property(&[gtk4::accessible::Property::Label(&format!(
            "Select partition {}",
            part.name
        ))]);
        {
            let sender = self.sender.clone();
            let name = part.name.clone();
            check.connect_toggled(move |btn| {
                sender.input(AppMsg::TogglePartitionSelected {
                    name: name.clone(),
                    selected: btn.is_active(),
                });
            });
        }

        let name_box = gtk4::Box::builder()
            .orientation(gtk4::Orientation::Horizontal)
            .spacing(6)
            .width_request(180)
            .hexpand(true)
            .build();

        let name_label = gtk4::Label::builder()
            .label(&part.name)
            .halign(gtk4::Align::Start)
            .ellipsize(gtk4::pango::EllipsizeMode::End)
            .css_classes(["mono"])
            .build();
        name_box.append(&name_label);

        if active_partition_name == Some(part.name.as_str()) {
            let active_tag = gtk4::Label::builder()
                .label("ACTIVE")
                .css_classes(["status-pill", "status-busy"])
                .build();
            name_box.append(&active_tag);
        }

        let offset_label = gtk4::Label::builder()
            .label(&part.address_hex())
            .halign(gtk4::Align::Start)
            .width_request(140)
            .css_classes(["mono-sm", "dim-meta"])
            .build();

        let size_label = gtk4::Label::builder()
            .label(&part.size_human())
            .halign(gtk4::Align::Start)
            .width_request(90)
            .css_classes(["mono-sm"])
            .build();

        let section_label = gtk4::Label::builder()
            .label(&part.section)
            .halign(gtk4::Align::Start)
            .width_request(80)
            .css_classes(["badge-muted", "mono-sm"])
            .build();

        let actions_box = gtk4::Box::builder()
            .orientation(gtk4::Orientation::Horizontal)
            .spacing(6)
            .width_request(170)
            .build();

        let read_btn = gtk4::Button::builder()
            .label("Read")
            .sensitive(!busy && part.size > 0)
            .css_classes(["row-action-button"])
            .build();
        {
            let sender = self.sender.clone();
            let name = part.name.clone();
            read_btn.connect_clicked(move |_| {
                sender.input(AppMsg::RequestReadPartitions(vec![name.clone()]));
            });
        }

        let write_btn = gtk4::Button::builder()
            .label("Write")
            .sensitive(!busy && part.size > 0)
            .css_classes(["row-action-button"])
            .build();
        {
            let sender = self.sender.clone();
            let name = part.name.clone();
            write_btn.connect_clicked(move |_| {
                sender.input(AppMsg::RequestWritePartitions(vec![name.clone()]));
            });
        }

        let erase_btn = gtk4::Button::builder()
            .label("Erase")
            .sensitive(!busy && part.size > 0)
            .css_classes(["row-erase-button"])
            .build();
        {
            let sender = self.sender.clone();
            let name = part.name.clone();
            erase_btn.connect_clicked(move |_| {
                sender.input(AppMsg::RequestErasePartitions(vec![name.clone()]));
            });
        }

        actions_box.append(&read_btn);
        actions_box.append(&write_btn);
        actions_box.append(&erase_btn);

        hbox.append(&check);
        hbox.append(&name_box);
        hbox.append(&offset_label);
        hbox.append(&size_label);
        hbox.append(&section_label);
        hbox.append(&actions_box);

        gtk4::ListBoxRow::builder()
            .activatable(false)
            .selectable(false)
            .child(&hbox)
            .build()
    }
}

fn header_label(text: &str, width: i32, expand: bool) -> gtk4::Label {
    gtk4::Label::builder()
        .label(text)
        .halign(gtk4::Align::Start)
        .width_request(width)
        .hexpand(expand)
        .css_classes(["section-caption"])
        .build()
}

fn compute_render_signature(
    rows: &[&PartitionRow],
    busy: bool,
    active_partition_name: Option<&str>,
) -> u64 {
    use std::hash::{Hash, Hasher};

    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    busy.hash(&mut hasher);
    active_partition_name.hash(&mut hasher);
    rows.len().hash(&mut hasher);
    for row in rows {
        row.name.hash(&mut hasher);
        row.address.hash(&mut hasher);
        row.size.hash(&mut hasher);
        row.selected.hash(&mut hasher);
    }
    hasher.finish()
}
