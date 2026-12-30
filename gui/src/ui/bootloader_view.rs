// SPDX-License-Identifier: AGPL-3.0-or-later

#![allow(dead_code)]

use adw::prelude::*;
use libadwaita as adw;
use relm4::ComponentSender;

use crate::app::{AppMsg, PenumbraApp};
use crate::models::{BootloaderAction, DevInfoView};

pub struct BootloaderViewWidgets {
    pub root: gtk4::ScrolledWindow,
    device_row: adw::ActionRow,
    security_row: adw::ActionRow,
    last_status_row: adw::ActionRow,
    unlock_btn: gtk4::Button,
    lock_btn: gtk4::Button,
}

impl BootloaderViewWidgets {
    pub fn new(sender: &ComponentSender<PenumbraApp>) -> Self {
        let info_group = adw::PreferencesGroup::builder()
            .title("Bootloader & Security Context")
            .description(
                "Changing seccfg requires DA extensions on vulnerable or unfused devices. Some devices also enforce RPMB lock or auto-relock on boot.",
            )
            .build();

        let device_row = adw::ActionRow::builder()
            .title("Connected Device")
            .subtitle("Waiting for connected device")
            .build();

        let security_row = adw::ActionRow::builder()
            .title("Hardware Security Flags")
            .subtitle("SBC / SLA / DAA status unavailable")
            .build();

        let last_status_row = adw::ActionRow::builder()
            .title("Session Status")
            .subtitle("No seccfg operation performed in this session.")
            .build();

        info_group.add(&device_row);
        info_group.add(&security_row);
        info_group.add(&last_status_row);

        let actions_group = adw::PreferencesGroup::builder()
            .title("Bootloader Lock State (seccfg)")
            .description(
                "Both operations modify the seccfg partition and require explicit confirmation before execution.",
            )
            .build();

        let unlock_btn = gtk4::Button::builder()
            .label("Unlock Bootloader")
            .valign(gtk4::Align::Center)
            .sensitive(false)
            .css_classes(["destructive-action"])
            .tooltip_text("Set seccfg lock state to unlocked after confirmation")
            .build();
        {
            let sender = sender.clone();
            unlock_btn.connect_clicked(move |_| {
                sender.input(AppMsg::RequestBootloaderAction(BootloaderAction::Unlock));
            });
        }

        let unlock_row = adw::ActionRow::builder()
            .title("Unlock Bootloader")
            .subtitle("Disables verified boot enforcement; may trigger factory reset on next boot")
            .build();
        unlock_row.add_suffix(&unlock_btn);

        let lock_btn = gtk4::Button::builder()
            .label("Lock Bootloader")
            .valign(gtk4::Align::Center)
            .sensitive(false)
            .css_classes(["destructive-action"])
            .tooltip_text("Set seccfg lock state to locked after confirmation")
            .build();
        {
            let sender = sender.clone();
            lock_btn.connect_clicked(move |_| {
                sender.input(AppMsg::RequestBootloaderAction(BootloaderAction::Lock));
            });
        }

        let lock_row = adw::ActionRow::builder()
            .title("Lock Bootloader")
            .subtitle("Re-enables verified boot; locking with modified firmware can prevent boot")
            .build();
        lock_row.add_suffix(&lock_btn);

        actions_group.add(&unlock_row);
        actions_group.add(&lock_row);

        let page = adw::PreferencesPage::new();
        page.add(&info_group);
        page.add(&actions_group);

        let root = gtk4::ScrolledWindow::builder()
            .hscrollbar_policy(gtk4::PolicyType::Never)
            .hexpand(true)
            .vexpand(true)
            .child(&page)
            .build();

        Self {
            root,
            device_row,
            security_row,
            last_status_row,
            unlock_btn,
            lock_btn,
        }
    }

    pub fn update(
        &self,
        info: Option<&DevInfoView>,
        last_status: Option<&str>,
        connected: bool,
        busy: bool,
    ) {
        let interactive = connected && !busy;
        self.unlock_btn.set_sensitive(interactive);
        self.lock_btn.set_sensitive(interactive);

        if let Some(info) = info {
            self.device_row.set_subtitle(&format!(
                "{} (HW {})",
                info.chipset_name,
                info.hw_code_hex()
            ));
            let on_off = |b: bool| if b { "ON" } else { "OFF" };
            self.security_row.set_subtitle(&format!(
                "SBC: {} | SLA: {} | DAA: {}",
                on_off(info.sbc),
                on_off(info.sla),
                on_off(info.daa)
            ));
        } else {
            self.device_row.set_subtitle("No device connected");
            self.security_row
                .set_subtitle("Connect a device in DA mode to inspect security flags");
        }

        if let Some(status) = last_status {
            self.last_status_row.set_subtitle(status);
        } else {
            self.last_status_row
                .set_subtitle("No seccfg operation performed in this session.");
        }
    }
}
