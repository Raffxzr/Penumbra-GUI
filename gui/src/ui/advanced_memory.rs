// SPDX-License-Identifier: AGPL-3.0-or-later

#![allow(dead_code)]

use std::cell::RefCell;
use std::rc::Rc;

use adw::prelude::*;
use libadwaita as adw;
use relm4::ComponentSender;

use crate::app::{AppMsg, PenumbraApp};
use crate::validators::numeric::{
    parse_positive_u64_hex_or_dec,
    parse_u32_hex_or_dec,
    parse_u64_hex_or_dec,
    validate_peek_preview_length,
    validate_register_address,
};

pub struct MemoryPanelWidgets {
    pub root: gtk4::ScrolledWindow,
    mem_addr_row: adw::EntryRow,
    mem_len_row: adw::EntryRow,
    mem_error_label: gtk4::Label,
    peek_hex_btn: gtk4::Button,
    peek_file_btn: gtk4::Button,
    poke_file_btn: gtk4::Button,
    reg_addr_row: adw::EntryRow,
    reg_val_row: adw::EntryRow,
    reg_error_label: gtk4::Label,
    peek32_btn: gtk4::Button,
    poke32_btn: gtk4::Button,
    output_buffer: gtk4::TextBuffer,
    copy_output_btn: gtk4::Button,
    last_output: Rc<RefCell<String>>,
}

impl MemoryPanelWidgets {
    pub fn new(sender: &ComponentSender<PenumbraApp>) -> Self {
        let mem_group = adw::PreferencesGroup::builder()
            .title("Memory Peek / Poke (DA Extensions)")
            .description(
                "Read memory into the hex dump viewer (up to 64 KiB) or save arbitrary ranges to file. Poke writes binary file contents to memory.",
            )
            .build();

        let mem_addr_row = adw::EntryRow::builder()
            .title("Memory Address (hex e.g. 0x100000 or decimal)")
            .text("0x100000")
            .build();

        let mem_len_row = adw::EntryRow::builder()
            .title("Length in Bytes (for Peek, e.g. 0x100)")
            .text("0x100")
            .build();

        let mem_error_label = gtk4::Label::builder()
            .label("")
            .visible(false)
            .wrap(true)
            .halign(gtk4::Align::Start)
            .margin_top(6)
            .css_classes(["badge-invalid"])
            .build();

        let mem_actions = gtk4::Box::builder()
            .orientation(gtk4::Orientation::Horizontal)
            .spacing(8)
            .margin_top(8)
            .build();

        let peek_hex_btn = gtk4::Button::builder()
            .label("Peek Hex")
            .sensitive(false)
            .css_classes(["suggested-action"])
            .tooltip_text("Read memory and render hex dump below (max 64 KiB)")
            .build();

        let peek_file_btn = gtk4::Button::builder()
            .label("Peek to File...")
            .sensitive(false)
            .tooltip_text("Dump memory range directly to a binary file")
            .build();

        let poke_file_btn = gtk4::Button::builder()
            .label("Poke File...")
            .sensitive(false)
            .css_classes(["destructive-action"])
            .tooltip_text("Write binary file contents to memory after confirmation")
            .build();

        mem_actions.append(&peek_hex_btn);
        mem_actions.append(&peek_file_btn);
        mem_actions.append(&poke_file_btn);

        mem_group.add(&mem_addr_row);
        mem_group.add(&mem_len_row);
        mem_group.add(&mem_error_label);
        mem_group.add(&mem_actions);

        let reg_group = adw::PreferencesGroup::builder()
            .title("32-bit Register Access (peek32 / poke32)")
            .description("Addresses must be 4-byte aligned. Requires DA extensions loaded.")
            .build();

        let reg_addr_row = adw::EntryRow::builder()
            .title("Register Address (4-byte aligned, e.g. 0x1000A000)")
            .text("0x1000A000")
            .build();

        let reg_val_row = adw::EntryRow::builder()
            .title("32-bit Value (for Poke32, e.g. 0x00000001)")
            .text("0x0")
            .build();

        let reg_error_label = gtk4::Label::builder()
            .label("")
            .visible(false)
            .wrap(true)
            .halign(gtk4::Align::Start)
            .margin_top(6)
            .css_classes(["badge-invalid"])
            .build();

        let reg_actions = gtk4::Box::builder()
            .orientation(gtk4::Orientation::Horizontal)
            .spacing(8)
            .margin_top(8)
            .build();

        let peek32_btn = gtk4::Button::builder()
            .label("Read Register (peek32)")
            .sensitive(false)
            .css_classes(["suggested-action"])
            .tooltip_text("Read a 32-bit value from the aligned register address")
            .build();

        let poke32_btn = gtk4::Button::builder()
            .label("Write Register (poke32)")
            .sensitive(false)
            .css_classes(["destructive-action"])
            .tooltip_text("Write a 32-bit value to the aligned register after confirmation")
            .build();

        reg_actions.append(&peek32_btn);
        reg_actions.append(&poke32_btn);

        reg_group.add(&reg_addr_row);
        reg_group.add(&reg_val_row);
        reg_group.add(&reg_error_label);
        reg_group.add(&reg_actions);

        let last_output = Rc::new(RefCell::new(String::new()));
        let copy_output_btn = gtk4::Button::builder()
            .label("Copy Output")
            .sensitive(false)
            .valign(gtk4::Align::Center)
            .tooltip_text("Copy memory or register output to clipboard")
            .build();
        {
            let sender = sender.clone();
            let last_output = Rc::clone(&last_output);
            copy_output_btn.connect_clicked(move |_| {
                let text = last_output.borrow().clone();
                if !text.is_empty() {
                    sender.input(AppMsg::CopyText {
                        label: "memory output",
                        value: text,
                    });
                }
            });
        }

        let output_group = adw::PreferencesGroup::builder()
            .title("Memory & Register Output")
            .description("Latest peek hex dump or register read/write result.")
            .header_suffix(&copy_output_btn)
            .build();

        let output_buffer = gtk4::TextBuffer::new(None);
        output_buffer.set_text("No memory or register output yet.");

        let output_view = gtk4::TextView::builder()
            .buffer(&output_buffer)
            .editable(false)
            .cursor_visible(false)
            .monospace(true)
            .wrap_mode(gtk4::WrapMode::None)
            .css_classes(["mono-output-view"])
            .build();

        let output_scroll = gtk4::ScrolledWindow::builder()
            .min_content_height(180)
            .max_content_height(280)
            .vexpand(false)
            .hexpand(true)
            .child(&output_view)
            .css_classes(["mono-output-frame"])
            .build();
        output_group.add(&output_scroll);

        {
            let sender = sender.clone();
            let addr_row = mem_addr_row.clone();
            let len_row = mem_len_row.clone();
            let err_label = mem_error_label.clone();
            peek_hex_btn.connect_clicked(move |_| {
                let address = match parse_u64_hex_or_dec(&addr_row.text(), "Memory Address") {
                    Ok(v) => v,
                    Err(e) => {
                        err_label.set_label(&e);
                        err_label.set_visible(true);
                        return;
                    }
                };
                let length = match parse_positive_u64_hex_or_dec(&len_row.text(), "Length") {
                    Ok(v) => v,
                    Err(e) => {
                        err_label.set_label(&e);
                        err_label.set_visible(true);
                        return;
                    }
                };
                if let Err(e) = validate_peek_preview_length(length) {
                    err_label.set_label(&e);
                    err_label.set_visible(true);
                    return;
                }
                err_label.set_visible(false);
                sender.input(AppMsg::RequestPeekMemoryHex { address, length });
            });
        }

        {
            let sender = sender.clone();
            let addr_row = mem_addr_row.clone();
            let len_row = mem_len_row.clone();
            let err_label = mem_error_label.clone();
            peek_file_btn.connect_clicked(move |_| {
                let address = match parse_u64_hex_or_dec(&addr_row.text(), "Memory Address") {
                    Ok(v) => v,
                    Err(e) => {
                        err_label.set_label(&e);
                        err_label.set_visible(true);
                        return;
                    }
                };
                let length = match parse_positive_u64_hex_or_dec(&len_row.text(), "Length") {
                    Ok(v) => v,
                    Err(e) => {
                        err_label.set_label(&e);
                        err_label.set_visible(true);
                        return;
                    }
                };
                err_label.set_visible(false);
                sender.input(AppMsg::RequestPeekMemoryFile { address, length });
            });
        }

        {
            let sender = sender.clone();
            let addr_row = mem_addr_row.clone();
            let err_label = mem_error_label.clone();
            poke_file_btn.connect_clicked(move |_| {
                let address = match parse_u64_hex_or_dec(&addr_row.text(), "Memory Address") {
                    Ok(v) => v,
                    Err(e) => {
                        err_label.set_label(&e);
                        err_label.set_visible(true);
                        return;
                    }
                };
                err_label.set_visible(false);
                sender.input(AppMsg::RequestPokeMemory { address });
            });
        }

        {
            let sender = sender.clone();
            let addr_row = reg_addr_row.clone();
            let err_label = reg_error_label.clone();
            peek32_btn.connect_clicked(move |_| {
                let address = match parse_u64_hex_or_dec(&addr_row.text(), "Register Address")
                    .and_then(validate_register_address)
                {
                    Ok(v) => v,
                    Err(e) => {
                        err_label.set_label(&e);
                        err_label.set_visible(true);
                        return;
                    }
                };
                err_label.set_visible(false);
                sender.input(AppMsg::RequestPeek32 { address });
            });
        }

        {
            let sender = sender.clone();
            let addr_row = reg_addr_row.clone();
            let val_row = reg_val_row.clone();
            let err_label = reg_error_label.clone();
            poke32_btn.connect_clicked(move |_| {
                let address = match parse_u64_hex_or_dec(&addr_row.text(), "Register Address")
                    .and_then(validate_register_address)
                {
                    Ok(v) => v,
                    Err(e) => {
                        err_label.set_label(&e);
                        err_label.set_visible(true);
                        return;
                    }
                };
                let value = match parse_u32_hex_or_dec(&val_row.text(), "32-bit Value") {
                    Ok(v) => v,
                    Err(e) => {
                        err_label.set_label(&e);
                        err_label.set_visible(true);
                        return;
                    }
                };
                err_label.set_visible(false);
                sender.input(AppMsg::RequestPoke32 { address, value });
            });
        }

        let page = adw::PreferencesPage::new();
        page.add(&mem_group);
        page.add(&reg_group);
        page.add(&output_group);

        let root = gtk4::ScrolledWindow::builder()
            .hscrollbar_policy(gtk4::PolicyType::Never)
            .hexpand(true)
            .vexpand(true)
            .child(&page)
            .build();

        Self {
            root,
            mem_addr_row,
            mem_len_row,
            mem_error_label,
            peek_hex_btn,
            peek_file_btn,
            poke_file_btn,
            reg_addr_row,
            reg_val_row,
            reg_error_label,
            peek32_btn,
            poke32_btn,
            output_buffer,
            copy_output_btn,
            last_output,
        }
    }

    pub fn update(&self, output: Option<&str>, connected: bool, busy: bool) {
        let interactive = connected && !busy;
        self.mem_addr_row.set_sensitive(interactive);
        self.mem_len_row.set_sensitive(interactive);
        self.peek_hex_btn.set_sensitive(interactive);
        self.peek_file_btn.set_sensitive(interactive);
        self.poke_file_btn.set_sensitive(interactive);
        self.reg_addr_row.set_sensitive(interactive);
        self.reg_val_row.set_sensitive(interactive);
        self.peek32_btn.set_sensitive(interactive);
        self.poke32_btn.set_sensitive(interactive);

        let next = output.unwrap_or("");
        if *self.last_output.borrow() != next {
            *self.last_output.borrow_mut() = next.to_string();
            if next.is_empty() {
                self.output_buffer
                    .set_text("No memory or register output yet.");
            } else {
                self.output_buffer.set_text(next);
            }
        }
        self.copy_output_btn.set_sensitive(!next.is_empty());
    }
}
