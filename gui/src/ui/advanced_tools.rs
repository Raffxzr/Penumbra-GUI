// SPDX-License-Identifier: AGPL-3.0-or-later

#![allow(dead_code)]

use std::cell::RefCell;
use std::rc::Rc;

use adw::prelude::*;
use libadwaita as adw;
use relm4::ComponentSender;

use crate::app::{AppMsg, PenumbraApp};
use crate::models::DeviceKeysReport;
use crate::validators::numeric::parse_optional_u32_hex_or_dec;

pub struct LowLevelToolsPanelWidgets {
    pub root: gtk4::ScrolledWindow,
    read_keys_btn: gtk4::Button,
    copy_keys_btn: gtk4::Button,
    keys_buffer: gtk4::TextBuffer,
    last_keys: Rc<RefCell<String>>,
    efuse_read_btn: gtk4::Button,
    efuse_write_btn: gtk4::Button,
    rsc_part_row: adw::EntryRow,
    rsc_flash_btn: gtk4::Button,
    rsc_error_label: gtk4::Label,
    crash_exploit_row: adw::SwitchRow,
    crash_btn: gtk4::Button,
    boot_pl_addr_row: adw::EntryRow,
    boot_pl_raw_row: adw::SwitchRow,
    boot_pl_btn: gtk4::Button,
    boot_pl_error_label: gtk4::Label,
    patch_da_btn: gtk4::Button,
    tool_output_buffer: gtk4::TextBuffer,
    copy_tool_output_btn: gtk4::Button,
    last_tool_output: Rc<RefCell<String>>,
}

impl LowLevelToolsPanelWidgets {
    pub fn new(sender: &ComponentSender<PenumbraApp>) -> Self {
        let last_keys = Rc::new(RefCell::new(String::new()));
        let keys_header = gtk4::Box::builder()
            .orientation(gtk4::Orientation::Horizontal)
            .spacing(6)
            .valign(gtk4::Align::Center)
            .build();

        let read_keys_btn = gtk4::Button::builder()
            .label("Read Keys")
            .sensitive(false)
            .css_classes(["suggested-action"])
            .tooltip_text("Extract SEC Fuse, HRID, Public Key, and derived RPMB/FDE/TEE/ROT keys")
            .build();
        {
            let sender = sender.clone();
            read_keys_btn.connect_clicked(move |_| sender.input(AppMsg::RequestReadDeviceKeys));
        }

        let copy_keys_btn = gtk4::Button::builder()
            .label("Copy Keys")
            .sensitive(false)
            .tooltip_text("Copy extracted keys report to clipboard")
            .build();
        {
            let sender = sender.clone();
            let last_keys = Rc::clone(&last_keys);
            copy_keys_btn.connect_clicked(move |_| {
                let text = last_keys.borrow().clone();
                if !text.is_empty() {
                    sender.input(AppMsg::CopyText {
                        label: "device keys",
                        value: text,
                    });
                }
            });
        }

        keys_header.append(&read_keys_btn);
        keys_header.append(&copy_keys_btn);

        let keys_group = adw::PreferencesGroup::builder()
            .title("Device Keys (keys)")
            .description("Reads eFuse identifiers and derives RPMB, FDE, TEE, and ROT keys via DA extensions.")
            .header_suffix(&keys_header)
            .build();

        let keys_buffer = gtk4::TextBuffer::new(None);
        keys_buffer.set_text("No device keys extracted yet.");
        let keys_view = gtk4::TextView::builder()
            .buffer(&keys_buffer)
            .editable(false)
            .cursor_visible(false)
            .monospace(true)
            .wrap_mode(gtk4::WrapMode::None)
            .css_classes(["mono-output-view"])
            .build();
        let keys_scroll = gtk4::ScrolledWindow::builder()
            .min_content_height(150)
            .max_content_height(210)
            .hexpand(true)
            .child(&keys_view)
            .css_classes(["mono-output-frame"])
            .build();
        keys_group.add(&keys_scroll);

        let efuse_group = adw::PreferencesGroup::builder()
            .title("eFuse Read / Write (efuse)")
            .description(
                "Blowing hardware eFuses is permanent and irreversible. Never write back a raw read_efuses dump.",
            )
            .build();

        let efuse_read_btn = gtk4::Button::builder()
            .label("Read eFuses...")
            .valign(gtk4::Align::Center)
            .sensitive(false)
            .css_classes(["suggested-action"])
            .tooltip_text("Dump eFuse data to a binary file")
            .build();
        {
            let sender = sender.clone();
            efuse_read_btn.connect_clicked(move |_| sender.input(AppMsg::RequestReadEfuses));
        }
        let efuse_read_row = adw::ActionRow::builder()
            .title("Read eFuses")
            .subtitle("Save protocol-specific eFuse dump to a local file")
            .build();
        efuse_read_row.add_suffix(&efuse_read_btn);

        let efuse_write_btn = gtk4::Button::builder()
            .label("Write eFuses...")
            .valign(gtk4::Align::Center)
            .sensitive(false)
            .css_classes(["destructive-action"])
            .tooltip_text("Blow hardware eFuses from file after strict confirmation")
            .build();
        {
            let sender = sender.clone();
            efuse_write_btn.connect_clicked(move |_| sender.input(AppMsg::RequestWriteEfuses));
        }
        let efuse_write_row = adw::ActionRow::builder()
            .title("Write eFuses (Permanent)")
            .subtitle("Irreversibly writes eFuse data to the SoC; requires confirmation")
            .build();
        efuse_write_row.add_suffix(&efuse_write_btn);

        efuse_group.add(&efuse_read_row);
        efuse_group.add(&efuse_write_row);

        let xflash_group = adw::PreferencesGroup::builder()
            .title("XFlash V5 RSC Flash (xflash rsc-flash)")
            .description("Writes an RSC image using XFlash V5 set_rsc_info on the active slot.")
            .build();

        let rsc_part_row = adw::EntryRow::builder()
            .title("Target Partition Name (e.g. lk)")
            .text("")
            .build();

        let rsc_flash_btn = gtk4::Button::builder()
            .label("Flash RSC...")
            .valign(gtk4::Align::Center)
            .sensitive(false)
            .tooltip_text("Select an RSC file and flash it to the target partition")
            .build();
        rsc_part_row.add_suffix(&rsc_flash_btn);

        let rsc_error_label = gtk4::Label::builder()
            .label("")
            .visible(false)
            .wrap(true)
            .halign(gtk4::Align::Start)
            .margin_top(6)
            .css_classes(["badge-invalid"])
            .build();

        {
            let sender = sender.clone();
            let part_row = rsc_part_row.clone();
            let err_label = rsc_error_label.clone();
            rsc_flash_btn.connect_clicked(move |_| {
                let partition = part_row.text().trim().to_string();
                if partition.is_empty() {
                    err_label.set_label("Enter a target partition name for XFlash RSC.");
                    err_label.set_visible(true);
                    return;
                }
                err_label.set_visible(false);
                sender.input(AppMsg::RequestXFlashRsc { partition });
            });
        }

        xflash_group.add(&rsc_part_row);
        xflash_group.add(&rsc_error_label);

        let brom_group = adw::PreferencesGroup::builder()
            .title("Preloader / BROM Controls (crash & boot-pl)")
            .description(
                "These low-level commands operate before DA mode. Disconnect any active DA session before running them.",
            )
            .build();

        let crash_exploit_row = adw::SwitchRow::builder()
            .title("Run BROM Exploit After Crash")
            .subtitle("Passes --exploit after the device re-enumerates in BROM")
            .active(false)
            .build();

        let crash_btn = gtk4::Button::builder()
            .label("Crash to BROM")
            .valign(gtk4::Align::Center)
            .css_classes(["destructive-action"])
            .tooltip_text("Crash a device in Preloader mode into BootROM")
            .build();
        {
            let sender = sender.clone();
            let exploit_row = crash_exploit_row.clone();
            crash_btn.connect_clicked(move |_| {
                sender.input(AppMsg::RequestCrashToBrom {
                    exploit: exploit_row.is_active(),
                });
            });
        }

        let crash_row = adw::ActionRow::builder()
            .title("Crash Preloader to BROM (crash)")
            .subtitle("Requires device connected in Preloader mode while DA session is disconnected")
            .build();
        crash_row.add_suffix(&crash_btn);

        let boot_pl_addr_row = adw::EntryRow::builder()
            .title("Optional Jump Address (hex e.g. 0x201000, required in Raw mode)")
            .text("")
            .build();

        let boot_pl_raw_row = adw::SwitchRow::builder()
            .title("Send as Raw Binary (--raw)")
            .subtitle("Skip GFH Preloader header parsing and jump to the explicit address")
            .active(false)
            .build();

        let boot_pl_btn = gtk4::Button::builder()
            .label("Boot Preloader...")
            .valign(gtk4::Align::Center)
            .tooltip_text("Select a preloader or raw payload to boot in BROM mode")
            .build();

        let boot_pl_row = adw::ActionRow::builder()
            .title("Boot Custom Preloader in BROM (boot-pl / plstage)")
            .subtitle("Requires device in BROM mode while DA session is disconnected")
            .build();
        boot_pl_row.add_suffix(&boot_pl_btn);

        let boot_pl_error_label = gtk4::Label::builder()
            .label("")
            .visible(false)
            .wrap(true)
            .halign(gtk4::Align::Start)
            .margin_top(6)
            .css_classes(["badge-invalid"])
            .build();

        {
            let sender = sender.clone();
            let addr_row = boot_pl_addr_row.clone();
            let raw_row = boot_pl_raw_row.clone();
            let err_label = boot_pl_error_label.clone();
            boot_pl_btn.connect_clicked(move |_| {
                let jump_address =
                    match parse_optional_u32_hex_or_dec(&addr_row.text(), "Jump Address") {
                        Ok(v) => v,
                        Err(e) => {
                            err_label.set_label(&e);
                            err_label.set_visible(true);
                            return;
                        }
                    };
                let raw = raw_row.is_active();
                if raw && jump_address.is_none() {
                    err_label.set_label(
                        "Jump Address is required when Send as Raw Binary is enabled.",
                    );
                    err_label.set_visible(true);
                    return;
                }
                err_label.set_visible(false);
                sender.input(AppMsg::RequestBootPreloader { jump_address, raw });
            });
        }

        brom_group.add(&crash_exploit_row);
        brom_group.add(&crash_row);
        brom_group.add(&boot_pl_addr_row);
        brom_group.add(&boot_pl_raw_row);
        brom_group.add(&boot_pl_row);
        brom_group.add(&boot_pl_error_label);

        let offline_group = adw::PreferencesGroup::builder()
            .title("Offline File Utility (patch-da)")
            .description("Works completely offline without any connected MediaTek device.")
            .build();

        let patch_da_btn = gtk4::Button::builder()
            .label("Patch DA File...")
            .valign(gtk4::Align::Center)
            .css_classes(["suggested-action"])
            .tooltip_text("Select an input Download Agent binary and save a patched copy")
            .build();
        {
            let sender = sender.clone();
            patch_da_btn.connect_clicked(move |_| sender.input(AppMsg::RequestPatchDaFile));
        }

        let patch_da_row = adw::ActionRow::builder()
            .title("Patch Download Agent Binary (patch-da)")
            .subtitle("Applies V5 XFlash and V6 XML patches locally and writes a new DA file")
            .build();
        patch_da_row.add_suffix(&patch_da_btn);
        offline_group.add(&patch_da_row);

        let last_tool_output = Rc::new(RefCell::new(String::new()));
        let copy_tool_output_btn = gtk4::Button::builder()
            .label("Copy Output")
            .sensitive(false)
            .valign(gtk4::Align::Center)
            .tooltip_text("Copy latest tool output to clipboard")
            .build();
        {
            let sender = sender.clone();
            let last_tool_output = Rc::clone(&last_tool_output);
            copy_tool_output_btn.connect_clicked(move |_| {
                let text = last_tool_output.borrow().clone();
                if !text.is_empty() {
                    sender.input(AppMsg::CopyText {
                        label: "tool output",
                        value: text,
                    });
                }
            });
        }

        let output_group = adw::PreferencesGroup::builder()
            .title("Tool Output")
            .description("Latest result from eFuse, XFlash RSC, BROM, or offline Patch DA actions.")
            .header_suffix(&copy_tool_output_btn)
            .build();

        let tool_output_buffer = gtk4::TextBuffer::new(None);
        tool_output_buffer.set_text("No low-level or offline tool output yet.");
        let tool_output_view = gtk4::TextView::builder()
            .buffer(&tool_output_buffer)
            .editable(false)
            .cursor_visible(false)
            .monospace(true)
            .wrap_mode(gtk4::WrapMode::WordChar)
            .css_classes(["mono-output-view"])
            .build();
        let tool_output_scroll = gtk4::ScrolledWindow::builder()
            .min_content_height(130)
            .max_content_height(220)
            .hexpand(true)
            .child(&tool_output_view)
            .css_classes(["mono-output-frame"])
            .build();
        output_group.add(&tool_output_scroll);

        let page = adw::PreferencesPage::new();
        page.add(&keys_group);
        page.add(&efuse_group);
        page.add(&xflash_group);
        page.add(&brom_group);
        page.add(&offline_group);
        page.add(&output_group);

        let root = gtk4::ScrolledWindow::builder()
            .hscrollbar_policy(gtk4::PolicyType::Never)
            .hexpand(true)
            .vexpand(true)
            .child(&page)
            .build();

        Self {
            root,
            read_keys_btn,
            copy_keys_btn,
            keys_buffer,
            last_keys,
            efuse_read_btn,
            efuse_write_btn,
            rsc_part_row,
            rsc_flash_btn,
            rsc_error_label,
            crash_exploit_row,
            crash_btn,
            boot_pl_addr_row,
            boot_pl_raw_row,
            boot_pl_btn,
            boot_pl_error_label,
            patch_da_btn,
            tool_output_buffer,
            copy_tool_output_btn,
            last_tool_output,
        }
    }

    pub fn update(
        &self,
        keys_report: Option<&DeviceKeysReport>,
        tool_output: Option<&str>,
        connected: bool,
        busy: bool,
    ) {
        let da_ready = connected && !busy;
        self.read_keys_btn.set_sensitive(da_ready);
        self.efuse_read_btn.set_sensitive(da_ready);
        self.efuse_write_btn.set_sensitive(da_ready);
        self.rsc_part_row.set_sensitive(da_ready);
        self.rsc_flash_btn.set_sensitive(da_ready);

        // Preloader / BROM commands run before DA mode; lock them while in DA mode.
        let pre_da_ready = !connected && !busy;
        self.crash_exploit_row.set_sensitive(pre_da_ready);
        self.crash_btn.set_sensitive(pre_da_ready);
        self.boot_pl_addr_row.set_sensitive(pre_da_ready);
        self.boot_pl_raw_row.set_sensitive(pre_da_ready);
        self.boot_pl_btn.set_sensitive(pre_da_ready);

        // Offline DA patcher works regardless of USB connection state.
        self.patch_da_btn.set_sensitive(!busy);

        let keys_text = keys_report
            .map(DeviceKeysReport::format_report)
            .unwrap_or_default();
        if *self.last_keys.borrow() != keys_text {
            *self.last_keys.borrow_mut() = keys_text.clone();
            if keys_text.is_empty() {
                self.keys_buffer.set_text("No device keys extracted yet.");
            } else {
                self.keys_buffer.set_text(&keys_text);
            }
        }
        self.copy_keys_btn.set_sensitive(!keys_text.is_empty());

        let next_tool = tool_output.unwrap_or("");
        if *self.last_tool_output.borrow() != next_tool {
            *self.last_tool_output.borrow_mut() = next_tool.to_string();
            if next_tool.is_empty() {
                self.tool_output_buffer
                    .set_text("No low-level or offline tool output yet.");
            } else {
                self.tool_output_buffer.set_text(next_tool);
            }
        }
        self.copy_tool_output_btn
            .set_sensitive(!next_tool.is_empty());
    }
}
