// SPDX-License-Identifier: AGPL-3.0-or-later

#![allow(dead_code)]

use adw::prelude::*;
use libadwaita as adw;
use relm4::ComponentSender;

use crate::app::{AppMsg, PenumbraApp};
use crate::config::AntumbraConfig;
use crate::models::{DaLogLevelOption, SessionConfig, parse_optional_hex_u16};

pub fn present_preferences_dialog(
    window: &adw::ApplicationWindow,
    config: &AntumbraConfig,
    session: &SessionConfig,
    sender: &ComponentSender<PenumbraApp>,
) {
    let dialog = adw::PreferencesDialog::builder()
        .title("Auth & Preferences")
        .content_width(520)
        .content_height(560)
        .build();

    let page = adw::PreferencesPage::new();

    // Online Auth group (AntumbraConfig.auth)
    let auth_group = adw::PreferencesGroup::builder()
        .title("Online Authentication")
        .description("Credentials shared with ~/.config/antumbra/config.toml.")
        .build();

    let online_auth_row = adw::SwitchRow::builder()
        .title("Enable Online Auth")
        .subtitle("Use a remote signing endpoint for SLA/DAA challenges")
        .active(config.auth.online_auth)
        .build();

    let endpoint_row = adw::EntryRow::builder()
        .title("Endpoint URL")
        .text(config.auth.endpoint.as_deref().unwrap_or(""))
        .build();

    let username_row = adw::EntryRow::builder()
        .title("Username")
        .text(config.auth.username.as_deref().unwrap_or(""))
        .build();

    let password_row = adw::PasswordEntryRow::builder()
        .title("Password")
        .text(config.auth.password.as_deref().unwrap_or(""))
        .build();

    auth_group.add(&online_auth_row);
    auth_group.add(&endpoint_row);
    auth_group.add(&username_row);
    auth_group.add(&password_row);

    // Connection overrides group
    let conn_group = adw::PreferencesGroup::builder()
        .title("Connection Options")
        .description("Optional USB device filters and internal Download Agent log level.")
        .build();

    let vid_text = session
        .vid
        .map(|v| format!("0x{v:04X}"))
        .unwrap_or_default();
    let pid_text = session
        .pid
        .map(|p| format!("0x{p:04X}"))
        .unwrap_or_default();

    let vid_row = adw::EntryRow::builder()
        .title("USB VID (optional hex, e.g. 0x0E8D)")
        .text(&vid_text)
        .build();

    let pid_row = adw::EntryRow::builder()
        .title("USB PID (optional hex, e.g. 0x2000)")
        .text(&pid_text)
        .build();

    let level_labels: Vec<&str> = DaLogLevelOption::ALL.iter().map(|l| l.label()).collect();
    let level_model = gtk4::StringList::new(&level_labels);
    let da_log_level_row = adw::ComboRow::builder()
        .title("DA Internal Log Level")
        .subtitle("Verbosity reported by the Download Agent")
        .model(&level_model)
        .selected(session.da_log_level.to_index())
        .build();

    conn_group.add(&vid_row);
    conn_group.add(&pid_row);
    conn_group.add(&da_log_level_row);

    // Validation feedback & Save bar
    let validation_label = gtk4::Label::builder()
        .label("")
        .visible(false)
        .halign(gtk4::Align::Start)
        .css_classes(["badge-invalid"])
        .build();

    let save_button = gtk4::Button::builder()
        .label("Save Preferences")
        .css_classes(["suggested-action", "pill"])
        .halign(gtk4::Align::End)
        .build();

    let footer_box = gtk4::Box::builder()
        .orientation(gtk4::Orientation::Horizontal)
        .spacing(12)
        .margin_top(6)
        .build();
    validation_label.set_hexpand(true);
    footer_box.append(&validation_label);
    footer_box.append(&save_button);

    let actions_group = adw::PreferencesGroup::new();
    actions_group.add(&footer_box);

    page.add(&auth_group);
    page.add(&conn_group);
    page.add(&actions_group);
    dialog.add(&page);

    let base_config = config.clone();
    let dialog_ref = dialog.clone();
    let sender_ref = sender.clone();
    save_button.connect_clicked(move |_| {
        let vid = match parse_optional_hex_u16(&vid_row.text()) {
            Ok(v) => v,
            Err(err) => {
                validation_label.set_label(&err);
                validation_label.set_visible(true);
                return;
            }
        };
        let pid = match parse_optional_hex_u16(&pid_row.text()) {
            Ok(p) => p,
            Err(err) => {
                validation_label.set_label(&err);
                validation_label.set_visible(true);
                return;
            }
        };

        let mut updated = base_config.clone();
        updated.auth.online_auth = online_auth_row.is_active();
        updated.auth.endpoint = non_empty(endpoint_row.text().as_str());
        updated.auth.username = non_empty(username_row.text().as_str());
        updated.auth.password = non_empty(password_row.text().as_str());

        let da_log_level = DaLogLevelOption::from_index(da_log_level_row.selected());

        sender_ref.input(AppMsg::SavePreferences {
            config: updated,
            vid,
            pid,
            da_log_level,
        });
        dialog_ref.close();
    });

    dialog.present(Some(window));
}

fn non_empty(value: &str) -> Option<String> {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed.to_string())
    }
}
