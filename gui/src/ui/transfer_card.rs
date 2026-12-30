// SPDX-License-Identifier: AGPL-3.0-or-later

#![allow(dead_code)]

use gtk4::prelude::*;
use human_bytes::human_bytes;
use relm4::ComponentSender;

use crate::app::{AppMsg, PenumbraApp};
use crate::models::{QueueItemStatus, TransferProgress};

pub struct ActiveTransferCardWidgets {
    pub container: gtk4::Box,
    title_label: gtk4::Label,
    item_badge: gtk4::Label,
    detail_label: gtk4::Label,
    cancel_button: gtk4::Button,
    progress_bar: gtk4::ProgressBar,
    mib_label: gtk4::Label,
    speed_label: gtk4::Label,
    timing_label: gtk4::Label,
    queue_box: gtk4::Box,
}

impl ActiveTransferCardWidgets {
    pub fn new(sender: &ComponentSender<PenumbraApp>) -> Self {
        let container = gtk4::Box::builder()
            .orientation(gtk4::Orientation::Vertical)
            .spacing(10)
            .visible(false)
            .css_classes(["active-transfer-card"])
            .build();

        let top_row = gtk4::Box::builder()
            .orientation(gtk4::Orientation::Horizontal)
            .spacing(10)
            .build();

        let title_col = gtk4::Box::builder()
            .orientation(gtk4::Orientation::Vertical)
            .spacing(2)
            .hexpand(true)
            .build();

        let title_line = gtk4::Box::builder()
            .orientation(gtk4::Orientation::Horizontal)
            .spacing(8)
            .build();

        let title_label = gtk4::Label::builder()
            .label("Transfer Active")
            .halign(gtk4::Align::Start)
            .css_classes(["heading"])
            .build();

        let item_badge = gtk4::Label::builder()
            .label("Item 1 of 1")
            .css_classes(["status-pill", "status-busy", "mono-sm"])
            .build();

        title_line.append(&title_label);
        title_line.append(&item_badge);

        let detail_label = gtk4::Label::builder()
            .label("")
            .halign(gtk4::Align::Start)
            .ellipsize(gtk4::pango::EllipsizeMode::Middle)
            .css_classes(["dim-meta", "mono-sm"])
            .build();

        title_col.append(&title_line);
        title_col.append(&detail_label);

        let cancel_button = gtk4::Button::builder()
            .label("Cancel")
            .valign(gtk4::Align::Center)
            .css_classes(["destructive-action"])
            .tooltip_text("Request cancellation of the active transfer")
            .build();
        {
            let sender = sender.clone();
            cancel_button.connect_clicked(move |_| sender.input(AppMsg::CancelOperation));
        }

        top_row.append(&title_col);
        top_row.append(&cancel_button);

        let progress_bar = gtk4::ProgressBar::builder()
            .hexpand(true)
            .fraction(0.0)
            .build();

        let metrics_row = gtk4::Box::builder()
            .orientation(gtk4::Orientation::Horizontal)
            .spacing(16)
            .build();

        let mib_label = gtk4::Label::builder()
            .label("0 B / 0 B (0%)")
            .halign(gtk4::Align::Start)
            .hexpand(true)
            .css_classes(["mono-sm", "brand-accent-text"])
            .build();

        let speed_label = gtk4::Label::builder()
            .label("0.0 MB/s")
            .css_classes(["mono-sm"])
            .build();

        let timing_label = gtk4::Label::builder()
            .label("Elapsed 00:00 | ETA --:--")
            .css_classes(["mono-sm", "dim-meta"])
            .build();

        metrics_row.append(&mib_label);
        metrics_row.append(&speed_label);
        metrics_row.append(&timing_label);

        let queue_box = gtk4::Box::builder()
            .orientation(gtk4::Orientation::Vertical)
            .spacing(4)
            .css_classes(["queue-inset"])
            .build();

        container.append(&top_row);
        container.append(&progress_bar);
        container.append(&metrics_row);
        container.append(&queue_box);

        Self {
            container,
            title_label,
            item_badge,
            detail_label,
            cancel_button,
            progress_bar,
            mib_label,
            speed_label,
            timing_label,
            queue_box,
        }
    }

    pub fn update(&self, transfer: Option<&TransferProgress>) {
        let Some(progress) = transfer else {
            self.container.set_visible(false);
            return;
        };

        self.container.set_visible(true);
        self.title_label.set_label(&progress.operation_title);
        let display_idx = (progress.current_index + 1).min(progress.total_items.max(1));
        self.item_badge
            .set_label(&format!("Item {display_idx} of {}", progress.total_items.max(1)));
        self.detail_label.set_label(&progress.detail_path);

        self.progress_bar.set_fraction(progress.fraction());
        self.mib_label.set_label(&progress.format_progress_mib());
        self.speed_label.set_label(&progress.format_speed());
        self.timing_label.set_label(&format!(
            "Elapsed {} | ETA {}",
            progress.format_elapsed(),
            progress.format_eta()
        ));

        if progress.cancelling {
            self.cancel_button.set_label("Cancelling...");
            self.cancel_button.set_sensitive(false);
        } else {
            self.cancel_button.set_label("Cancel");
            self.cancel_button.set_sensitive(true);
        }

        while let Some(child) = self.queue_box.first_child() {
            self.queue_box.remove(&child);
        }

        for item in progress.queue.iter().take(6) {
            let row = gtk4::Box::builder()
                .orientation(gtk4::Orientation::Horizontal)
                .spacing(10)
                .build();

            let name = gtk4::Label::builder()
                .label(&item.name)
                .halign(gtk4::Align::Start)
                .hexpand(true)
                .css_classes(["mono-sm"])
                .build();

            let offset = gtk4::Label::builder()
                .label(&format!(
                    "0x{:012X} ({})",
                    item.address,
                    human_bytes(item.size as f64)
                ))
                .css_classes(["mono-sm", "dim-meta"])
                .build();

            let state_text = match &item.status {
                QueueItemStatus::Active => format!("Running... {}%", item.percent()),
                QueueItemStatus::Queued => "Queued".to_string(),
                QueueItemStatus::Done => "Done".to_string(),
                QueueItemStatus::Cancelled => "Cancelled".to_string(),
                QueueItemStatus::Failed(_) => "Failed".to_string(),
            };

            let state_class = match &item.status {
                QueueItemStatus::Active => "brand-accent-text",
                QueueItemStatus::Done => "badge-valid",
                QueueItemStatus::Cancelled | QueueItemStatus::Failed(_) => "badge-invalid",
                QueueItemStatus::Queued => "dim-meta",
            };

            let state = gtk4::Label::builder()
                .label(&state_text)
                .css_classes(["mono-sm", state_class])
                .build();

            row.append(&name);
            row.append(&offset);
            row.append(&state);
            self.queue_box.append(&row);
        }

        if progress.queue.len() > 6 {
            let more = gtk4::Label::builder()
                .label(&format!("+ {} more queued partition(s)", progress.queue.len() - 6))
                .halign(gtk4::Align::Start)
                .css_classes(["dim-meta", "mono-sm"])
                .build();
            self.queue_box.append(&more);
        }
    }
}
