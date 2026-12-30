// SPDX-License-Identifier: AGPL-3.0-or-later

#![allow(dead_code)]

use std::cell::RefCell;
use std::rc::Rc;

use adw::prelude::*;
use libadwaita as adw;
use relm4::ComponentSender;

use crate::app::{AppMsg, PenumbraApp};
use crate::models::BootSlotOption;

pub struct SlotsStoragePanelWidgets {
    pub root: gtk4::ScrolledWindow,
    slot_status_row: adw::ActionRow,
    slot_badge: gtk4::Label,
    check_slot_btn: gtk4::Button,
    set_slot_a_btn: gtk4::Button,
    set_slot_b_btn: gtk4::Button,
    dump_pgpt_btn: gtk4::Button,
    copy_pgpt_btn: gtk4::Button,
    save_pgpt_btn: gtk4::Button,
    pgpt_buffer: gtk4::TextBuffer,
    last_pgpt: Rc<RefCell<String>>,
    format_part_row: adw::EntryRow,
    format_error_label: gtk4::Label,
    format_btn: gtk4::Button,
}

impl SlotsStoragePanelWidgets {
    pub fn new(sender: &ComponentSender<PenumbraApp>) -> Self {
        let slots_group = adw::PreferencesGroup::builder()
            .title("A/B Boot Slots (get-active-slot / set-active-slot)")
            .description(
                "Reads and modifies the BootControl metadata in misc or para. Only supported on A/B devices.",
            )
            .build();

        let slot_badge = gtk4::Label::builder()
            .label("Unknown")
            .valign(gtk4::Align::Center)
            .css_classes(["badge-muted", "mono-sm"])
            .build();

        let slot_status_row = adw::ActionRow::builder()
            .title("Active Boot Slot")
            .subtitle("Click Check Active Slot after connecting a device.")
            .build();
        slot_status_row.add_suffix(&slot_badge);

        let slot_actions = gtk4::Box::builder()
            .orientation(gtk4::Orientation::Horizontal)
            .spacing(8)
            .margin_top(8)
            .build();

        let check_slot_btn = gtk4::Button::builder()
            .label("Check Active Slot")
            .sensitive(false)
            .css_classes(["suggested-action"])
            .tooltip_text("Query the current active A/B boot slot")
            .build();
        {
            let sender = sender.clone();
            check_slot_btn.connect_clicked(move |_| sender.input(AppMsg::RequestGetActiveSlot));
        }

        let set_slot_a_btn = gtk4::Button::builder()
            .label("Switch to Slot A")
            .sensitive(false)
            .tooltip_text("Set Slot A as the active boot slot after confirmation")
            .build();
        {
            let sender = sender.clone();
            set_slot_a_btn.connect_clicked(move |_| {
                sender.input(AppMsg::RequestSetActiveSlot(BootSlotOption::A));
            });
        }

        let set_slot_b_btn = gtk4::Button::builder()
            .label("Switch to Slot B")
            .sensitive(false)
            .tooltip_text("Set Slot B as the active boot slot after confirmation")
            .build();
        {
            let sender = sender.clone();
            set_slot_b_btn.connect_clicked(move |_| {
                sender.input(AppMsg::RequestSetActiveSlot(BootSlotOption::B));
            });
        }

        slot_actions.append(&check_slot_btn);
        slot_actions.append(&set_slot_a_btn);
        slot_actions.append(&set_slot_b_btn);

        slots_group.add(&slot_status_row);
        slots_group.add(&slot_actions);

        let last_pgpt = Rc::new(RefCell::new(String::new()));
        let pgpt_header_actions = gtk4::Box::builder()
            .orientation(gtk4::Orientation::Horizontal)
            .spacing(6)
            .valign(gtk4::Align::Center)
            .build();

        let dump_pgpt_btn = gtk4::Button::builder()
            .label("Dump PGPT")
            .sensitive(false)
            .css_classes(["suggested-action"])
            .tooltip_text("Reload and display formatted GPT partition table")
            .build();
        {
            let sender = sender.clone();
            dump_pgpt_btn.connect_clicked(move |_| sender.input(AppMsg::RequestDumpPgpt));
        }

        let copy_pgpt_btn = gtk4::Button::builder()
            .label("Copy")
            .sensitive(false)
            .tooltip_text("Copy formatted PGPT table to clipboard")
            .build();
        {
            let sender = sender.clone();
            let last_pgpt = Rc::clone(&last_pgpt);
            copy_pgpt_btn.connect_clicked(move |_| {
                let text = last_pgpt.borrow().clone();
                if !text.is_empty() {
                    sender.input(AppMsg::CopyText {
                        label: "PGPT dump",
                        value: text,
                    });
                }
            });
        }

        let save_pgpt_btn = gtk4::Button::builder()
            .label("Save...")
            .sensitive(false)
            .tooltip_text("Export formatted PGPT dump to a text file")
            .build();
        {
            let sender = sender.clone();
            save_pgpt_btn.connect_clicked(move |_| sender.input(AppMsg::RequestSavePgpt));
        }

        pgpt_header_actions.append(&dump_pgpt_btn);
        pgpt_header_actions.append(&copy_pgpt_btn);
        pgpt_header_actions.append(&save_pgpt_btn);

        let pgpt_group = adw::PreferencesGroup::builder()
            .title("Partition Table Inspector (pgpt)")
            .description("Refreshes the device GPT table and renders full hex offsets and sections.")
            .header_suffix(&pgpt_header_actions)
            .build();

        let pgpt_buffer = gtk4::TextBuffer::new(None);
        pgpt_buffer.set_text("No PGPT dump captured yet.");

        let pgpt_view = gtk4::TextView::builder()
            .buffer(&pgpt_buffer)
            .editable(false)
            .cursor_visible(false)
            .monospace(true)
            .wrap_mode(gtk4::WrapMode::None)
            .css_classes(["mono-output-view"])
            .build();

        let pgpt_scroll = gtk4::ScrolledWindow::builder()
            .min_content_height(180)
            .max_content_height(260)
            .vexpand(false)
            .hexpand(true)
            .child(&pgpt_view)
            .css_classes(["mono-output-frame"])
            .build();
        pgpt_group.add(&pgpt_scroll);

        let format_group = adw::PreferencesGroup::builder()
            .title("Format Partition (format / ft)")
            .description(
                "Resolves active A/B slot automatically and permanently formats the named partition.",
            )
            .build();

        let format_part_row = adw::EntryRow::builder()
            .title("Partition Name (e.g. userdata, cache, metadata)")
            .text("")
            .build();

        let format_btn = gtk4::Button::builder()
            .label("Format Partition")
            .valign(gtk4::Align::Center)
            .sensitive(false)
            .css_classes(["destructive-action"])
            .tooltip_text("Format the specified partition after destructive confirmation")
            .build();
        format_part_row.add_suffix(&format_btn);

        let format_error_label = gtk4::Label::builder()
            .label("")
            .visible(false)
            .wrap(true)
            .halign(gtk4::Align::Start)
            .margin_top(6)
            .css_classes(["badge-invalid"])
            .build();

        {
            let sender = sender.clone();
            let part_row = format_part_row.clone();
            let err_label = format_error_label.clone();
            format_btn.connect_clicked(move |_| {
                let name = part_row.text().trim().to_string();
                if name.is_empty() {
                    err_label.set_label("Enter a partition name to format.");
                    err_label.set_visible(true);
                    return;
                }
                err_label.set_visible(false);
                sender.input(AppMsg::RequestFormatPartition { partition: name });
            });
        }

        format_group.add(&format_part_row);
        format_group.add(&format_error_label);

        let page = adw::PreferencesPage::new();
        page.add(&slots_group);
        page.add(&pgpt_group);
        page.add(&format_group);

        let root = gtk4::ScrolledWindow::builder()
            .hscrollbar_policy(gtk4::PolicyType::Never)
            .hexpand(true)
            .vexpand(true)
            .child(&page)
            .build();

        Self {
            root,
            slot_status_row,
            slot_badge,
            check_slot_btn,
            set_slot_a_btn,
            set_slot_b_btn,
            dump_pgpt_btn,
            copy_pgpt_btn,
            save_pgpt_btn,
            pgpt_buffer,
            last_pgpt,
            format_part_row,
            format_error_label,
            format_btn,
        }
    }

    pub fn update(
        &self,
        active_slot: Option<BootSlotOption>,
        slot_message: Option<&str>,
        pgpt_dump: Option<&str>,
        connected: bool,
        busy: bool,
    ) {
        let interactive = connected && !busy;
        self.check_slot_btn.set_sensitive(interactive);
        self.set_slot_a_btn.set_sensitive(interactive);
        self.set_slot_b_btn.set_sensitive(interactive);
        self.dump_pgpt_btn.set_sensitive(interactive);
        self.format_part_row.set_sensitive(interactive);
        self.format_btn.set_sensitive(interactive);

        self.slot_badge.remove_css_class("badge-valid");
        self.slot_badge.remove_css_class("badge-muted");
        if let Some(slot) = active_slot {
            self.slot_badge.set_label(slot.label());
            self.slot_badge.add_css_class("badge-valid");
        } else {
            self.slot_badge.set_label("Unknown");
            self.slot_badge.add_css_class("badge-muted");
        }

        if let Some(msg) = slot_message {
            self.slot_status_row.set_subtitle(msg);
        } else if connected {
            self.slot_status_row
                .set_subtitle("Click Check Active Slot to read BootControl metadata.");
        } else {
            self.slot_status_row
                .set_subtitle("Connect a device in DA mode to inspect or switch A/B slots.");
        }

        let next = pgpt_dump.unwrap_or("");
        if *self.last_pgpt.borrow() != next {
            *self.last_pgpt.borrow_mut() = next.to_string();
            if next.is_empty() {
                self.pgpt_buffer.set_text("No PGPT dump captured yet.");
            } else {
                self.pgpt_buffer.set_text(next);
            }
        }
        self.copy_pgpt_btn.set_sensitive(!next.is_empty());
        self.save_pgpt_btn.set_sensitive(!next.is_empty() && !busy);
    }
}
