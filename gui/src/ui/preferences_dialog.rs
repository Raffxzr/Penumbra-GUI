// SPDX-License-Identifier: AGPL-3.0-or-later

#![allow(dead_code)]

use std::cell::Cell;
use std::rc::Rc;

use adw::prelude::*;
use libadwaita as adw;
use relm4::ComponentSender;

use crate::app::{AppMsg, PenumbraApp};
use crate::config::AntumbraConfig;
use crate::models::{
    DaLogLevelOption,
    SessionConfig,
    WindowButtonPosition,
    WindowButtonStyle,
    WindowControlsConfig,
    parse_optional_hex_u16,
};

pub fn present_preferences_dialog(
    window: &adw::ApplicationWindow,
    config: &AntumbraConfig,
    window_controls: WindowControlsConfig,
    session: &SessionConfig,
    sender: &ComponentSender<PenumbraApp>,
) {
    let dialog = adw::PreferencesDialog::builder()
        .title("Auth & Preferences")
        .content_width(520)
        .content_height(620)
        .build();

    let page = adw::PreferencesPage::new();

    let window_controls_group = adw::PreferencesGroup::builder()
        .title("Window Controls")
        .description("Changes apply immediately to the main window and are saved locally.")
        .build();

    let style_labels: Vec<&str> = WindowButtonStyle::ALL.iter().map(|s| s.label()).collect();
    let style_model = gtk4::StringList::new(&style_labels);
    let button_style_row = adw::ComboRow::builder()
        .title("Button Style")
        .subtitle("Choose native Adwaita buttons or macOS traffic lights")
        .model(&style_model)
        .selected(window_controls.button_style.to_index())
        .build();

    let position_labels: Vec<&str> = WindowButtonPosition::ALL.iter().map(|p| p.label()).collect();
    let position_model = gtk4::StringList::new(&position_labels);
    let button_position_row = adw::ComboRow::builder()
        .title("Button Position")
        .subtitle("Place window controls on the sidebar or content header")
        .model(&position_model)
        .selected(window_controls.button_position.to_index())
        .build();

    let custom_position = window_controls.button_position != WindowButtonPosition::System;
    let show_minimize_row = adw::SwitchRow::builder()
        .title("Show Minimize Button")
        .subtitle("Available when Button Position is set to Left or Right")
        .active(window_controls.show_minimize)
        .sensitive(custom_position)
        .build();

    let show_maximize_row = adw::SwitchRow::builder()
        .title("Show Maximize Button")
        .subtitle("Available when Button Position is set to Left or Right")
        .active(window_controls.show_maximize)
        .sensitive(custom_position)
        .build();

    window_controls_group.add(&button_style_row);
    window_controls_group.add(&button_position_row);
    window_controls_group.add(&show_minimize_row);
    window_controls_group.add(&show_maximize_row);

    let live_controls = Rc::new(Cell::new(window_controls));
    {
        let live_controls = Rc::clone(&live_controls);
        let sender = sender.clone();
        button_style_row.connect_selected_notify(move |row| {
            let mut next = live_controls.get();
            next.button_style = WindowButtonStyle::from_index(row.selected());
            live_controls.set(next);
            sender.input(AppMsg::UpdateWindowControls(next));
        });
    }
    {
        let live_controls = Rc::clone(&live_controls);
        let sender = sender.clone();
        let min_row = show_minimize_row.clone();
        let max_row = show_maximize_row.clone();
        button_position_row.connect_selected_notify(move |row| {
            let mut next = live_controls.get();
            next.button_position = WindowButtonPosition::from_index(row.selected());
            let custom = next.button_position != WindowButtonPosition::System;
            min_row.set_sensitive(custom);
            max_row.set_sensitive(custom);
            live_controls.set(next);
            sender.input(AppMsg::UpdateWindowControls(next));
        });
    }
    {
        let live_controls = Rc::clone(&live_controls);
        let sender = sender.clone();
        show_minimize_row.connect_active_notify(move |row| {
            let mut next = live_controls.get();
            next.show_minimize = row.is_active();
            live_controls.set(next);
            sender.input(AppMsg::UpdateWindowControls(next));
        });
    }
    {
        let live_controls = Rc::clone(&live_controls);
        let sender = sender.clone();
        show_maximize_row.connect_active_notify(move |row| {
            let mut next = live_controls.get();
            next.show_maximize = row.is_active();
            live_controls.set(next);
            sender.input(AppMsg::UpdateWindowControls(next));
        });
    }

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

    page.add(&window_controls_group);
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
