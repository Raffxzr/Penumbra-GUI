// SPDX-License-Identifier: AGPL-3.0-or-later

#![allow(dead_code)]

use gtk4::prelude::*;
use libadwaita as adw;
use relm4::ComponentSender;

use crate::app::{AppMsg, PenumbraApp};
use crate::models::{DeviceConnectionState, SessionConfig};

pub struct WaitingViewWidgets {
    pub root: gtk4::ScrolledWindow,
    pub groups_box: gtk4::Box,
    pub hero_box: gtk4::Box,
    pub enter_da_button: gtk4::Button,
    pub cancel_wait_button: gtk4::Button,
    pub prefs_button: gtk4::Button,
    pub status_hint: gtk4::Label,
}

impl WaitingViewWidgets {
    pub fn new(sender: &ComponentSender<PenumbraApp>) -> Self {
        let enter_da_button = gtk4::Button::builder()
            .label("Enter DA Mode")
            .css_classes(["suggested-action", "pill"])
            .sensitive(false)
            .tooltip_text("Select a valid Download Agent binary first")
            .build();
        {
            let sender = sender.clone();
            enter_da_button.connect_clicked(move |_| sender.input(AppMsg::StartConnect));
        }

        let cancel_wait_button = gtk4::Button::builder()
            .label("Cancel Wait")
            .css_classes(["destructive-action", "pill"])
            .visible(false)
            .tooltip_text("Abort waiting for a MediaTek USB device")
            .build();
        {
            let sender = sender.clone();
            cancel_wait_button.connect_clicked(move |_| sender.input(AppMsg::CancelOperation));
        }

        let prefs_button = gtk4::Button::builder()
            .label("Auth & Preferences")
            .css_classes(["pill"])
            .tooltip_text("Configure Online Auth endpoint, window controls, VID/PID filters, and DA log level")
            .build();
        {
            let sender = sender.clone();
            prefs_button.connect_clicked(move |_| sender.input(AppMsg::OpenPreferences));
        }

        let cta_row = gtk4::Box::builder()
            .orientation(gtk4::Orientation::Horizontal)
            .spacing(12)
            .margin_top(6)
            .halign(gtk4::Align::Center)
            .build();
        cta_row.append(&enter_da_button);
        cta_row.append(&cancel_wait_button);
        cta_row.append(&prefs_button);

        let status_hint = gtk4::Label::builder()
            .label("Select a valid Download Agent (.bin) to enable connection.")
            .wrap(true)
            .justify(gtk4::Justification::Center)
            .css_classes(["dim-meta"])
            .build();

        // Plain box hero avoids nesting AdwStatusPage's internal ScrolledWindow inside root.
        let hero_box = gtk4::Box::builder()
            .orientation(gtk4::Orientation::Vertical)
            .spacing(10)
            .margin_top(12)
            .margin_bottom(8)
            .halign(gtk4::Align::Fill)
            .build();

        if let Some(texture) = crate::logo_texture() {
            let logo = gtk4::Image::from_paintable(Some(&texture));
            logo.set_pixel_size(64);
            logo.set_halign(gtk4::Align::Center);
            logo.set_margin_bottom(4);
            logo.update_property(&[gtk4::accessible::Property::Label("Penumbra logo")]);
            hero_box.append(&logo);
        }

        let title_label = gtk4::Label::builder()
            .label("Connect MediaTek Device")
            .wrap(true)
            .justify(gtk4::Justification::Center)
            .halign(gtk4::Align::Center)
            .css_classes(["title-1"])
            .build();

        let description_label = gtk4::Label::builder()
            .label(
                "Power off the device, hold Volume Up or Down, and connect USB to enter BROM or Preloader mode.",
            )
            .wrap(true)
            .max_width_chars(56)
            .justify(gtk4::Justification::Center)
            .halign(gtk4::Align::Center)
            .css_classes(["dim-meta"])
            .build();

        hero_box.append(&title_label);
        hero_box.append(&description_label);
        hero_box.append(&cta_row);
        hero_box.append(&status_hint);

        let groups_box = gtk4::Box::builder()
            .orientation(gtk4::Orientation::Vertical)
            .spacing(18)
            .build();

        let page_column = gtk4::Box::builder()
            .orientation(gtk4::Orientation::Vertical)
            .spacing(20)
            .margin_top(16)
            .margin_bottom(24)
            .margin_start(24)
            .margin_end(24)
            .build();
        page_column.append(&hero_box);
        page_column.append(&groups_box);

        let clamp = adw::Clamp::builder()
            .maximum_size(580)
            .tightening_threshold(480)
            .child(&page_column)
            .build();

        let root = gtk4::ScrolledWindow::builder()
            .hscrollbar_policy(gtk4::PolicyType::Never)
            .vexpand(true)
            .hexpand(true)
            .child(&clamp)
            .build();

        Self {
            root,
            groups_box,
            hero_box,
            enter_da_button,
            cancel_wait_button,
            prefs_button,
            status_hint,
        }
    }

    pub fn update(
        &self,
        connection: DeviceConnectionState,
        session: &SessionConfig,
        banner: &str,
    ) {
        let is_connecting = matches!(connection, DeviceConnectionState::Connecting);
        let is_connected = connection.is_connected();

        self.enter_da_button.set_visible(!is_connecting);
        self.cancel_wait_button.set_visible(is_connecting);

        if is_connected {
            self.enter_da_button.set_label("Reconnect DA Mode");
            self.enter_da_button.set_sensitive(false);
            self.enter_da_button
                .set_tooltip_text(Some("Device is already connected in DA mode"));
        } else {
            self.enter_da_button.set_label("Enter DA Mode");
            self.enter_da_button.set_sensitive(session.has_valid_da());
            if session.has_valid_da() {
                self.enter_da_button
                    .set_tooltip_text(Some("Wait for USB device and upload Download Agent"));
            } else {
                self.enter_da_button
                    .set_tooltip_text(Some("Select a valid Download Agent binary first"));
            }
        }

        self.prefs_button.set_sensitive(!is_connecting);
        self.status_hint.set_label(banner);
    }
}
