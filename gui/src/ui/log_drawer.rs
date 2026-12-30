// SPDX-License-Identifier: AGPL-3.0-or-later

#![allow(dead_code)]

use std::cell::Cell;

use gtk4::prelude::*;
use relm4::ComponentSender;

use crate::app::{AppMsg, PenumbraApp};
use crate::models::{DaLogLevelOption, LogEntry, LogFilter, LogSeverity};

pub const LOG_DRAWER_HEIGHT: i32 = 260;

pub struct LogDrawerWidgets {
    pub container: gtk4::Box,
    pub collapsed_bar: gtk4::Box,
    pub preview_label: gtk4::Label,
    pub collapsed_level_badge: gtk4::Label,
    pub revealer: gtk4::Revealer,
    pub toolbar_slot: gtk4::Box,
    pub text_view: gtk4::TextView,
    pub buffer: gtk4::TextBuffer,
    last_render_sig: Cell<u64>,
}

impl LogDrawerWidgets {
    pub fn new(sender: &ComponentSender<PenumbraApp>) -> Self {
        let container = gtk4::Box::builder()
            .orientation(gtk4::Orientation::Vertical)
            .hexpand(true)
            .build();

        // Collapsed 38px bar
        let collapsed_bar = gtk4::Box::builder()
            .orientation(gtk4::Orientation::Horizontal)
            .spacing(10)
            .css_classes(["log-bar"])
            .build();

        let preview_label = gtk4::Label::builder()
            .label("[INFO] Penumbra-GUI ready.")
            .halign(gtk4::Align::Start)
            .hexpand(true)
            .ellipsize(gtk4::pango::EllipsizeMode::End)
            .css_classes(["mono-sm", "dim-meta"])
            .build();

        let collapsed_level_badge = gtk4::Label::builder()
            .label("DA: INFO")
            .css_classes(["badge-muted", "mono-sm"])
            .build();

        let expand_btn = gtk4::Button::builder()
            .label("Expand")
            .icon_name("pan-up-symbolic")
            .css_classes(["flat"])
            .tooltip_text("Expand Live Log drawer (Ctrl+L)")
            .build();
        {
            let sender = sender.clone();
            expand_btn.connect_clicked(move |_| sender.input(AppMsg::ToggleLogs(true)));
        }

        collapsed_bar.append(&preview_label);
        collapsed_bar.append(&collapsed_level_badge);
        collapsed_bar.append(&expand_btn);

        // Expanded 260px drawer
        let drawer_box = gtk4::Box::builder()
            .orientation(gtk4::Orientation::Vertical)
            .height_request(LOG_DRAWER_HEIGHT)
            .css_classes(["log-drawer"])
            .build();

        let toolbar_slot = gtk4::Box::builder()
            .orientation(gtk4::Orientation::Horizontal)
            .spacing(8)
            .css_classes(["log-toolbar"])
            .build();

        let buffer = gtk4::TextBuffer::new(None);
        Self::register_tags(&buffer);

        let text_view = gtk4::TextView::builder()
            .buffer(&buffer)
            .editable(false)
            .cursor_visible(false)
            .monospace(true)
            .wrap_mode(gtk4::WrapMode::WordChar)
            .left_margin(12)
            .right_margin(12)
            .top_margin(8)
            .bottom_margin(8)
            .css_classes(["log-view"])
            .build();

        let scrolled = gtk4::ScrolledWindow::builder()
            .hscrollbar_policy(gtk4::PolicyType::Never)
            .vexpand(true)
            .hexpand(true)
            .child(&text_view)
            .build();

        drawer_box.append(&toolbar_slot);
        drawer_box.append(&scrolled);

        let revealer = gtk4::Revealer::builder()
            .transition_type(gtk4::RevealerTransitionType::SlideUp)
            .transition_duration(150)
            .reveal_child(false)
            .child(&drawer_box)
            .build();

        container.append(&collapsed_bar);
        container.append(&revealer);

        Self {
            container,
            collapsed_bar,
            preview_label,
            collapsed_level_badge,
            revealer,
            toolbar_slot,
            text_view,
            buffer,
            last_render_sig: Cell::new(0),
        }
    }

    fn register_tags(buffer: &gtk4::TextBuffer) {
        let table = buffer.tag_table();

        let debug_tag = gtk4::TextTag::builder()
            .name("debug")
            .foreground("#B8B8C0")
            .build();
        let info_tag = gtk4::TextTag::builder()
            .name("info")
            .foreground("#D4D4DC")
            .build();
        let warn_tag = gtk4::TextTag::builder()
            .name("warn")
            .foreground("#F8E45C")
            .build();
        let error_tag = gtk4::TextTag::builder()
            .name("error")
            .foreground("#FF8A75")
            .build();

        table.add(&debug_tag);
        table.add(&info_tag);
        table.add(&warn_tag);
        table.add(&error_tag);
    }

    pub fn update(
        &self,
        open: bool,
        entries: &[LogEntry],
        filter: LogFilter,
        da_log_level: DaLogLevelOption,
    ) {
        self.revealer.set_reveal_child(open);
        self.collapsed_bar.set_visible(!open);
        self.collapsed_level_badge
            .set_label(&format!("DA: {}", da_log_level.label()));

        if let Some(last) = entries.last() {
            self.preview_label.set_label(&last.format_line());
        } else {
            self.preview_label.set_label("No log entries yet.");
        }

        let sig = compute_log_signature(entries.len(), entries.last(), filter);
        if sig == self.last_render_sig.get() {
            return;
        }
        self.last_render_sig.set(sig);

        self.buffer.set_text("");
        let mut iter = self.buffer.end_iter();
        for entry in entries.iter().filter(|e| e.severity.matches_filter(filter)) {
            let tag_name = match entry.severity {
                LogSeverity::Debug => "debug",
                LogSeverity::Info => "info",
                LogSeverity::Warn => "warn",
                LogSeverity::Error => "error",
            };
            let line = format!("{}\n", entry.format_line());
            self.buffer.insert_with_tags_by_name(&mut iter, &line, &[tag_name]);
        }

        let mark = self.buffer.create_mark(None, &self.buffer.end_iter(), false);
        self.text_view.scroll_to_mark(&mark, 0.0, false, 0.0, 1.0);
    }
}

fn compute_log_signature(len: usize, last: Option<&LogEntry>, filter: LogFilter) -> u64 {
    use std::hash::{Hash, Hasher};

    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    len.hash(&mut hasher);
    (filter as u8).hash(&mut hasher);
    if let Some(entry) = last {
        entry.timestamp.hash(&mut hasher);
        entry.message.hash(&mut hasher);
    }
    hasher.finish()
}
