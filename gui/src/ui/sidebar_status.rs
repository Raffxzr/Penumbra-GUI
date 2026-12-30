// SPDX-License-Identifier: AGPL-3.0-or-later

#![allow(dead_code)]

use gtk4::prelude::*;
use penumbra::BootMode;
use penumbra::activity::Activity;
use relm4::ComponentSender;

use crate::app::{AppMsg, PenumbraApp};
use crate::models::{DevInfoView, DeviceConnectionState, PortBackendOption};

pub struct SidebarStatusWidgets {
    pub status_card: gtk4::Box,
    pub status_pill: gtk4::Label,
    pub primary_label: gtk4::Label,
    pub secondary_label: gtk4::Label,
    pub power_footer: gtk4::Box,
    pub reboot_button: gtk4::MenuButton,
    pub shutdown_button: gtk4::Button,
}

impl SidebarStatusWidgets {
    pub fn new(sender: &ComponentSender<PenumbraApp>) -> Self {
        let status_card = gtk4::Box::builder()
            .orientation(gtk4::Orientation::Vertical)
            .spacing(6)
            .css_classes(["sidebar-status-card"])
            .build();

        let status_pill = gtk4::Label::builder()
            .label(DeviceConnectionState::Disconnected.pill_label())
            .halign(gtk4::Align::Start)
            .css_classes(["status-pill", "status-waiting"])
            .build();

        let primary_label = gtk4::Label::builder()
            .label("No device connected")
            .halign(gtk4::Align::Start)
            .ellipsize(gtk4::pango::EllipsizeMode::End)
            .css_classes(["heading"])
            .build();

        let secondary_label = gtk4::Label::builder()
            .label("Port backend: Auto")
            .halign(gtk4::Align::Start)
            .ellipsize(gtk4::pango::EllipsizeMode::End)
            .css_classes(["dim-meta", "mono-sm"])
            .build();

        status_card.append(&status_pill);
        status_card.append(&primary_label);
        status_card.append(&secondary_label);

        let power_footer = gtk4::Box::builder()
            .orientation(gtk4::Orientation::Horizontal)
            .spacing(8)
            .homogeneous(true)
            .margin_top(6)
            .build();

        let reboot_popover_box = gtk4::Box::builder()
            .orientation(gtk4::Orientation::Vertical)
            .spacing(2)
            .margin_top(6)
            .margin_bottom(6)
            .margin_start(6)
            .margin_end(6)
            .build();

        let popover = gtk4::Popover::builder()
            .child(&reboot_popover_box)
            .build();

        let boot_modes: [(&str, BootMode); 5] = [
            ("Normal Boot", BootMode::Normal),
            ("Home Screen", BootMode::HomeScreen),
            ("Fastboot Mode", BootMode::Fastboot),
            ("META Mode", BootMode::Meta),
            ("Android Test Mode", BootMode::Test),
        ];

        for (label, mode) in boot_modes {
            let item = gtk4::Button::builder()
                .label(label)
                .halign(gtk4::Align::Fill)
                .css_classes(["flat"])
                .build();
            let sender = sender.clone();
            let popover_ref = popover.clone();
            item.connect_clicked(move |_| {
                popover_ref.popdown();
                sender.input(AppMsg::RebootDevice(mode));
            });
            reboot_popover_box.append(&item);
        }

        let reboot_button = gtk4::MenuButton::builder()
            .label("Reboot")
            .icon_name("system-reboot-symbolic")
            .popover(&popover)
            .sensitive(false)
            .tooltip_text("Reboot connected device into selected boot mode")
            .build();

        let shutdown_button = gtk4::Button::builder()
            .label("Shutdown")
            .icon_name("system-shutdown-symbolic")
            .sensitive(false)
            .tooltip_text("Power off connected device")
            .build();
        {
            let sender = sender.clone();
            shutdown_button.connect_clicked(move |_| sender.input(AppMsg::ShutdownDevice));
        }

        power_footer.append(&reboot_button);
        power_footer.append(&shutdown_button);

        Self {
            status_card,
            status_pill,
            primary_label,
            secondary_label,
            power_footer,
            reboot_button,
            shutdown_button,
        }
    }

    pub fn update(
        &self,
        state: DeviceConnectionState,
        busy: bool,
        activity: &Activity,
        devinfo: Option<&DevInfoView>,
        backend: PortBackendOption,
        port_name: Option<&str>,
    ) {
        for class in [
            "status-waiting",
            "status-connecting",
            "status-connected",
            "status-busy",
        ] {
            self.status_pill.remove_css_class(class);
        }

        if busy {
            let busy_text = match activity {
                Activity::Flashing { .. } => "Busy: Flashing (DA)",
                Activity::Reading { .. } => "Busy: Reading (DA)",
                Activity::Erasing { .. } => "Busy: Erasing (DA)",
                Activity::UploadingDa => "Busy: Uploading DA",
                _ => "Busy: Transfer Active",
            };
            self.status_pill.set_label(busy_text);
            self.status_pill.add_css_class("status-busy");
        } else {
            self.status_pill.set_label(state.pill_label());
            match state {
                DeviceConnectionState::Disconnected => {
                    self.status_pill.add_css_class("status-waiting");
                }
                DeviceConnectionState::Connecting => {
                    self.status_pill.add_css_class("status-connecting");
                }
                DeviceConnectionState::Connected(_) => {
                    self.status_pill.add_css_class("status-connected");
                }
            }
        }

        if let Some(info) = devinfo {
            self.primary_label.set_label(&info.chipset_name);
            let detail = match &info.storage {
                Some(storage) => format!("{} | {}", info.hw_code_hex(), storage.summary_line()),
                None => match port_name {
                    Some(port) => format!("{} | {port}", info.hw_code_hex()),
                    None => info.hw_code_hex(),
                },
            };
            self.secondary_label.set_label(&detail);
        } else if matches!(state, DeviceConnectionState::Connecting) {
            self.primary_label.set_label("Listening on USB...");
            self.secondary_label
                .set_label(&format!("Backend: {}", backend.short_label()));
        } else {
            self.primary_label.set_label("No device connected");
            self.secondary_label
                .set_label(&format!("Port backend: {}", backend.short_label()));
        }

        let power_enabled = state.is_connected() && !busy;
        self.reboot_button.set_sensitive(power_enabled);
        self.shutdown_button.set_sensitive(power_enabled);
    }
}
