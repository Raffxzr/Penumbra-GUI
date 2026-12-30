// SPDX-License-Identifier: AGPL-3.0-or-later

#![allow(dead_code)]

use adw::prelude::*;
use libadwaita as adw;
use relm4::ComponentSender;

use crate::app::{AppMsg, PenumbraApp};
use crate::models::{PortBackendOption, SessionConfig};

pub struct PortLoggingWidgets {
    pub group: adw::PreferencesGroup,
    pub backend_row: adw::ComboRow,
    pub usb_log_row: adw::SwitchRow,
}

impl PortLoggingWidgets {
    pub fn new(sender: &ComponentSender<PenumbraApp>) -> Self {
        let group = adw::PreferencesGroup::builder()
            .title("Port & Logging")
            .build();

        let labels: Vec<&str> = PortBackendOption::ALL.iter().map(|b| b.label()).collect();
        let model = gtk4::StringList::new(&labels);

        let backend_row = adw::ComboRow::builder()
            .title("Port Backend")
            .subtitle("Transport used when probing MediaTek BROM/Preloader devices")
            .model(&model)
            .selected(PortBackendOption::Auto.to_index())
            .build();

        {
            let sender = sender.clone();
            backend_row.connect_selected_notify(move |row| {
                let backend = PortBackendOption::from_index(row.selected());
                sender.input(AppMsg::SetPortBackend(backend));
            });
        }

        let usb_log_row = adw::SwitchRow::builder()
            .title("USB DA Logging")
            .subtitle("Stream Download Agent diagnostics over USB and append to da.log")
            .active(false)
            .build();

        {
            let sender = sender.clone();
            usb_log_row.connect_active_notify(move |row| {
                sender.input(AppMsg::SetUsbLog(row.is_active()));
            });
        }

        group.add(&backend_row);
        group.add(&usb_log_row);

        Self {
            group,
            backend_row,
            usb_log_row,
        }
    }

    pub fn update(&self, session: &SessionConfig, locked: bool) {
        self.backend_row.set_sensitive(!locked);
        self.usb_log_row.set_sensitive(!locked);

        let desired_idx = session.port_backend.to_index();
        if self.backend_row.selected() != desired_idx {
            self.backend_row.set_selected(desired_idx);
        }

        if self.usb_log_row.is_active() != session.usb_log {
            self.usb_log_row.set_active(session.usb_log);
        }
    }
}
