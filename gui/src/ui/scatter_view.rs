// SPDX-License-Identifier: AGPL-3.0-or-later

#![allow(dead_code)]

use std::cell::Cell;

use adw::prelude::*;
use gtk4::gio;
use human_bytes::human_bytes;
use libadwaita as adw;
use relm4::ComponentSender;

use crate::app::{AppMsg, PenumbraApp};
use crate::models::{ScatterDocument, ScatterEntry};

pub struct ScatterViewWidgets {
    pub container: gtk4::Box,
    browse_btn: gtk4::Button,
    clear_btn: gtk4::Button,
    file_row: adw::ActionRow,
    summary_label: gtk4::Label,
    missing_badge: gtk4::Label,
    error_label: gtk4::Label,
    select_all_btn: gtk4::Button,
    deselect_all_btn: gtk4::Button,
    flash_btn: gtk4::Button,
    list_box: gtk4::ListBox,
    empty_label: gtk4::Label,
    footer_summary: gtk4::Label,
    sender: ComponentSender<PenumbraApp>,
    last_render_sig: Cell<u64>,
}

impl ScatterViewWidgets {
    pub fn new(window: &adw::ApplicationWindow, sender: &ComponentSender<PenumbraApp>) -> Self {
        let container = gtk4::Box::builder()
            .orientation(gtk4::Orientation::Vertical)
            .spacing(12)
            .margin_top(16)
            .margin_bottom(16)
            .margin_start(20)
            .margin_end(20)
            .hexpand(true)
            .vexpand(true)
            .build();

        let picker_group = adw::PreferencesGroup::builder()
            .title("Scatter File")
            .description(
                "Load a MediaTek .txt or .xml scatter file. Image paths are resolved relative to the scatter directory.",
            )
            .build();

        let file_row = adw::ActionRow::builder()
            .title("Scatter Definition")
            .subtitle("No scatter file loaded")
            .build();

        let clear_btn = gtk4::Button::builder()
            .icon_name("edit-clear-symbolic")
            .valign(gtk4::Align::Center)
            .tooltip_text("Clear loaded scatter file")
            .visible(false)
            .css_classes(["flat"])
            .build();
        clear_btn.update_property(&[gtk4::accessible::Property::Label("Clear scatter file")]);
        {
            let sender = sender.clone();
            clear_btn.connect_clicked(move |_| sender.input(AppMsg::ClearScatterFile));
        }

        let browse_btn = gtk4::Button::builder()
            .label("Browse...")
            .valign(gtk4::Align::Center)
            .tooltip_text("Choose a MediaTek scatter file (.txt or .xml)")
            .build();
        {
            let window = window.clone();
            let sender = sender.clone();
            browse_btn.connect_clicked(move |_| {
                let filter = gtk4::FileFilter::new();
                filter.set_name(Some("MediaTek Scatter Files (*.txt, *.xml)"));
                filter.add_pattern("*.txt");
                filter.add_pattern("*.xml");

                let filters = gio::ListStore::new::<gtk4::FileFilter>();
                filters.append(&filter);

                let dialog = gtk4::FileDialog::builder()
                    .title("Select MediaTek Scatter File")
                    .modal(true)
                    .filters(&filters)
                    .build();

                let sender = sender.clone();
                dialog.open(Some(&window), gio::Cancellable::NONE, move |res| {
                    if let Ok(file) = res
                        && let Some(path) = file.path()
                    {
                        sender.input(AppMsg::LoadScatterFile(path));
                    }
                });
            });
        }

        file_row.add_suffix(&clear_btn);
        file_row.add_suffix(&browse_btn);
        picker_group.add(&file_row);

        let error_label = gtk4::Label::builder()
            .label("")
            .visible(false)
            .wrap(true)
            .halign(gtk4::Align::Start)
            .css_classes(["badge-invalid"])
            .build();

        let summary_strip = gtk4::Box::builder()
            .orientation(gtk4::Orientation::Horizontal)
            .spacing(12)
            .css_classes(["summary-strip"])
            .build();

        let summary_label = gtk4::Label::builder()
            .label("Select a .txt or .xml scatter file to inspect flashable partitions.")
            .halign(gtk4::Align::Start)
            .hexpand(true)
            .wrap(true)
            .css_classes(["dim-meta"])
            .build();

        let missing_badge = gtk4::Label::builder()
            .label("")
            .visible(false)
            .valign(gtk4::Align::Center)
            .css_classes(["badge-invalid", "mono-sm"])
            .build();

        summary_strip.append(&summary_label);
        summary_strip.append(&missing_badge);

        let toolbar = gtk4::Box::builder()
            .orientation(gtk4::Orientation::Horizontal)
            .spacing(8)
            .build();

        let select_all_btn = gtk4::Button::builder()
            .label("Select All")
            .sensitive(false)
            .tooltip_text("Select every scatter partition with an existing image file")
            .build();
        {
            let sender = sender.clone();
            select_all_btn.connect_clicked(move |_| sender.input(AppMsg::SetAllScatterSelected(true)));
        }

        let deselect_all_btn = gtk4::Button::builder()
            .label("Deselect All")
            .sensitive(false)
            .tooltip_text("Clear all scatter partition selections")
            .build();
        {
            let sender = sender.clone();
            deselect_all_btn
                .connect_clicked(move |_| sender.input(AppMsg::SetAllScatterSelected(false)));
        }

        let spacer = gtk4::Box::builder().hexpand(true).build();

        let flash_btn = gtk4::Button::builder()
            .label("Flash Selected (0)")
            .sensitive(false)
            .css_classes(["destructive-action"])
            .tooltip_text("Flash all checked scatter partitions after confirmation")
            .build();
        {
            let sender = sender.clone();
            flash_btn.connect_clicked(move |_| sender.input(AppMsg::RequestFlashScatter));
        }

        toolbar.append(&select_all_btn);
        toolbar.append(&deselect_all_btn);
        toolbar.append(&spacer);
        toolbar.append(&flash_btn);

        let table_card = gtk4::Box::builder()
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

        let check_pad = gtk4::Label::builder()
            .label("")
            .width_request(24)
            .build();
        let name_col = header_label("PARTITION", 150, true);
        let file_col = header_label("IMAGE FILE", 180, true);
        let offset_col = header_label("START OFFSET", 130, false);
        let size_col = header_label("SIZE", 84, false);
        let status_col = header_label("STATUS", 96, false);

        header.append(&check_pad);
        header.append(&name_col);
        header.append(&file_col);
        header.append(&offset_col);
        header.append(&size_col);
        header.append(&status_col);

        let list_box = gtk4::ListBox::builder()
            .selection_mode(gtk4::SelectionMode::None)
            .build();

        let empty_label = gtk4::Label::builder()
            .label("No scatter file loaded yet. Click Browse... to open a MediaTek .txt or .xml scatter file.")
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
            .label("0 entries | 0 flashable | 0 selected")
            .halign(gtk4::Align::Start)
            .hexpand(true)
            .css_classes(["dim-meta", "mono-sm"])
            .build();
        footer.append(&footer_summary);

        table_card.append(&header);
        table_card.append(&scrolled);
        table_card.append(&footer);

        container.append(&picker_group);
        container.append(&error_label);
        container.append(&summary_strip);
        container.append(&toolbar);
        container.append(&table_card);

        Self {
            container,
            browse_btn,
            clear_btn,
            file_row,
            summary_label,
            missing_badge,
            error_label,
            select_all_btn,
            deselect_all_btn,
            flash_btn,
            list_box,
            empty_label,
            footer_summary,
            sender: sender.clone(),
            last_render_sig: Cell::new(0),
        }
    }

    pub fn update(
        &self,
        doc: Option<&ScatterDocument>,
        error: Option<&str>,
        connected: bool,
        busy: bool,
    ) {
        self.browse_btn.set_sensitive(!busy);
        self.clear_btn.set_visible(doc.is_some());
        self.clear_btn.set_sensitive(!busy);

        if let Some(err) = error {
            self.error_label.set_label(err);
            self.error_label.set_visible(true);
        } else {
            self.error_label.set_visible(false);
        }

        if let Some(doc) = doc {
            let file_name = doc
                .scatter_path
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_else(|| doc.scatter_path.display().to_string());
            self.file_row
                .set_subtitle(&format!("{} ({})", file_name, doc.format_label));

            let total = doc.total_count();
            let flashable = doc.flashable_count();
            let missing = doc.missing_download_count();
            let selected = doc.selected_count();
            let selected_bytes = doc.selected_total_bytes();

            self.summary_label.set_label(&format!(
                "{total} partitions parsed ({}) | {flashable} image file(s) found on disk",
                doc.format_label
            ));
            if missing > 0 {
                self.missing_badge
                    .set_label(&format!("{missing} missing image(s)"));
                self.missing_badge.set_visible(true);
            } else {
                self.missing_badge.set_visible(false);
            }

            self.select_all_btn
                .set_sensitive(!busy && flashable > 0 && selected < flashable);
            self.deselect_all_btn.set_sensitive(!busy && selected > 0);
            self.flash_btn
                .set_label(&format!("Flash Selected ({selected})"));
            self.flash_btn
                .set_sensitive(connected && !busy && selected > 0);

            if selected > 0 {
                self.footer_summary.set_label(&format!(
                    "{total} entries | {flashable} flashable | {selected} selected ({})",
                    human_bytes(selected_bytes as f64)
                ));
            } else {
                self.footer_summary.set_label(&format!(
                    "{total} entries | {flashable} flashable | 0 selected"
                ));
            }
        } else {
            self.file_row.set_subtitle("No scatter file loaded");
            self.summary_label
                .set_label("Select a .txt or .xml scatter file to inspect flashable partitions.");
            self.missing_badge.set_visible(false);
            self.select_all_btn.set_sensitive(false);
            self.deselect_all_btn.set_sensitive(false);
            self.flash_btn.set_label("Flash Selected (0)");
            self.flash_btn.set_sensitive(false);
            self.footer_summary
                .set_label("0 entries | 0 flashable | 0 selected");
        }

        if busy {
            self.list_box.set_sensitive(false);
            self.list_box.add_css_class("partition-row-locked");
        } else {
            self.list_box.set_sensitive(true);
            self.list_box.remove_css_class("partition-row-locked");
        }

        let sig = compute_scatter_signature(doc, busy);
        if sig == self.last_render_sig.get() {
            return;
        }
        self.last_render_sig.set(sig);

        while let Some(child) = self.list_box.first_child() {
            self.list_box.remove(&child);
        }

        if let Some(doc) = doc {
            for (idx, entry) in doc.entries.iter().enumerate() {
                let row = self.build_entry_row(idx, entry, busy);
                self.list_box.append(&row);
            }
        }
    }

    fn build_entry_row(
        &self,
        index: usize,
        entry: &ScatterEntry,
        busy: bool,
    ) -> gtk4::ListBoxRow {
        let hbox = gtk4::Box::builder()
            .orientation(gtk4::Orientation::Horizontal)
            .spacing(12)
            .css_classes(["partition-row"])
            .build();

        let flashable = entry.is_flashable();
        if busy || !flashable {
            hbox.add_css_class("partition-row-locked");
        }

        let check = gtk4::CheckButton::builder()
            .active(entry.selected && flashable)
            .sensitive(!busy && flashable)
            .build();
        check.update_property(&[gtk4::accessible::Property::Label(&format!(
            "Select scatter partition {}",
            entry.partition_name
        ))]);
        {
            let sender = self.sender.clone();
            check.connect_toggled(move |btn| {
                sender.input(AppMsg::ToggleScatterEntry {
                    index,
                    selected: btn.is_active(),
                });
            });
        }

        let name_label = gtk4::Label::builder()
            .label(&entry.partition_name)
            .halign(gtk4::Align::Start)
            .width_request(150)
            .hexpand(true)
            .ellipsize(gtk4::pango::EllipsizeMode::End)
            .css_classes(["mono"])
            .build();

        let file_text = entry
            .file_name
            .as_deref()
            .unwrap_or("NONE");
        let file_label = gtk4::Label::builder()
            .label(file_text)
            .halign(gtk4::Align::Start)
            .width_request(180)
            .hexpand(true)
            .ellipsize(gtk4::pango::EllipsizeMode::Middle)
            .css_classes(["mono-sm", "dim-meta"])
            .build();

        let offset_label = gtk4::Label::builder()
            .label(entry.address_hex())
            .halign(gtk4::Align::Start)
            .width_request(130)
            .css_classes(["mono-sm", "dim-meta"])
            .build();

        let size_label = gtk4::Label::builder()
            .label(entry.size_human())
            .halign(gtk4::Align::Start)
            .width_request(84)
            .css_classes(["mono-sm"])
            .build();

        let (status_text, status_class) = if flashable {
            ("Ready", "badge-valid")
        } else if entry.file_name.is_some() {
            ("Missing", "badge-invalid")
        } else {
            ("No Image", "badge-muted")
        };

        let status_label = gtk4::Label::builder()
            .label(status_text)
            .halign(gtk4::Align::Start)
            .width_request(96)
            .css_classes([status_class, "mono-sm"])
            .build();

        hbox.append(&check);
        hbox.append(&name_label);
        hbox.append(&file_label);
        hbox.append(&offset_label);
        hbox.append(&size_label);
        hbox.append(&status_label);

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

fn compute_scatter_signature(doc: Option<&ScatterDocument>, busy: bool) -> u64 {
    use std::hash::{Hash, Hasher};

    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    busy.hash(&mut hasher);
    if let Some(doc) = doc {
        doc.scatter_path.hash(&mut hasher);
        doc.entries.len().hash(&mut hasher);
        for entry in &doc.entries {
            entry.partition_name.hash(&mut hasher);
            entry.file_exists.hash(&mut hasher);
            entry.file_size.hash(&mut hasher);
            entry.selected.hash(&mut hasher);
        }
    } else {
        0usize.hash(&mut hasher);
    }
    hasher.finish()
}
