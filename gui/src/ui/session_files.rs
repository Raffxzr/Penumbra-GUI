// SPDX-License-Identifier: AGPL-3.0-or-later

#![allow(dead_code)]

use std::path::PathBuf;

use adw::prelude::*;
use gtk4::gio;
use libadwaita as adw;
use relm4::ComponentSender;

use crate::app::{AppMsg, PenumbraApp};
use crate::models::{FileValidationState, SessionConfig};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SessionFileSlot {
    Da,
    Preloader,
    Auth,
}

impl SessionFileSlot {
    pub const fn dialog_title(self) -> &'static str {
        match self {
            Self::Da => "Select Download Agent (DA) Binary",
            Self::Preloader => "Select Preloader Binary",
            Self::Auth => "Select Auth File (ToolAuth GFH)",
        }
    }

    pub const fn empty_badge(self) -> &'static str {
        match self {
            Self::Da => "Required",
            Self::Preloader | Self::Auth => "Optional",
        }
    }

    pub const fn default_subtitle(self) -> &'static str {
        match self {
            Self::Da => "No DA binary selected (.bin)",
            Self::Preloader => "Optional, needed for XFlash BROM EMI setup",
            Self::Auth => "Optional, required for DAA/SLA secure devices",
        }
    }
}

struct FileRowWidgets {
    row: adw::ActionRow,
    badge: gtk4::Label,
    browse_btn: gtk4::Button,
    clear_btn: gtk4::Button,
}

pub struct SessionFilesWidgets {
    pub group: adw::PreferencesGroup,
    da: FileRowWidgets,
    preloader: FileRowWidgets,
    auth: FileRowWidgets,
}

impl SessionFilesWidgets {
    pub fn new(window: &adw::ApplicationWindow, sender: &ComponentSender<PenumbraApp>) -> Self {
        let group = adw::PreferencesGroup::builder()
            .title("Session Files")
            .description("Binaries are validated with Penumbra HACC headers before connecting.")
            .build();

        let da = Self::build_row(
            window,
            sender,
            SessionFileSlot::Da,
            "Download Agent (DA)",
            SessionFileSlot::Da.default_subtitle(),
        );
        let preloader = Self::build_row(
            window,
            sender,
            SessionFileSlot::Preloader,
            "Preloader",
            SessionFileSlot::Preloader.default_subtitle(),
        );
        let auth = Self::build_row(
            window,
            sender,
            SessionFileSlot::Auth,
            "Auth File",
            SessionFileSlot::Auth.default_subtitle(),
        );

        group.add(&da.row);
        group.add(&preloader.row);
        group.add(&auth.row);

        Self {
            group,
            da,
            preloader,
            auth,
        }
    }

    fn build_row(
        window: &adw::ApplicationWindow,
        sender: &ComponentSender<PenumbraApp>,
        slot: SessionFileSlot,
        title: &str,
        subtitle: &str,
    ) -> FileRowWidgets {
        let row = adw::ActionRow::builder()
            .title(title)
            .subtitle(subtitle)
            .build();

        let badge = gtk4::Label::builder()
            .label(slot.empty_badge())
            .valign(gtk4::Align::Center)
            .css_classes(["badge-muted"])
            .build();

        let clear_btn = gtk4::Button::builder()
            .icon_name("edit-clear-symbolic")
            .valign(gtk4::Align::Center)
            .visible(false)
            .tooltip_text("Clear selected file")
            .css_classes(["flat"])
            .build();
        clear_btn.update_property(&[gtk4::accessible::Property::Label("Clear selected file")]);
        {
            let sender = sender.clone();
            clear_btn.connect_clicked(move |_| sender.input(AppMsg::ClearSessionFile(slot)));
        }

        let browse_btn = gtk4::Button::builder()
            .label("Browse...")
            .valign(gtk4::Align::Center)
            .build();
        {
            let window = window.clone();
            let sender = sender.clone();
            browse_btn.connect_clicked(move |_| {
                open_binary_chooser(&window, slot, sender.clone());
            });
        }

        let suffix = gtk4::Box::builder()
            .orientation(gtk4::Orientation::Horizontal)
            .spacing(8)
            .valign(gtk4::Align::Center)
            .build();
        suffix.append(&badge);
        suffix.append(&clear_btn);
        suffix.append(&browse_btn);
        row.add_suffix(&suffix);

        FileRowWidgets {
            row,
            badge,
            browse_btn,
            clear_btn,
        }
    }

    pub fn update(&self, session: &SessionConfig, locked: bool) {
        Self::sync_row(
            &self.da,
            SessionFileSlot::Da,
            session.da_path.as_ref(),
            &session.da_state,
            locked,
        );
        Self::sync_row(
            &self.preloader,
            SessionFileSlot::Preloader,
            session.preloader_path.as_ref(),
            &session.preloader_state,
            locked,
        );
        Self::sync_row(
            &self.auth,
            SessionFileSlot::Auth,
            session.auth_path.as_ref(),
            &session.auth_state,
            locked,
        );
    }

    fn sync_row(
        widgets: &FileRowWidgets,
        slot: SessionFileSlot,
        path: Option<&PathBuf>,
        state: &FileValidationState,
        locked: bool,
    ) {
        for class in ["badge-valid", "badge-invalid", "badge-muted"] {
            widgets.badge.remove_css_class(class);
        }

        match state {
            FileValidationState::Unset => {
                widgets.row.set_subtitle(slot.default_subtitle());
                widgets.badge.set_label(slot.empty_badge());
                widgets.badge.add_css_class("badge-muted");
                widgets.clear_btn.set_visible(false);
            }
            FileValidationState::Valid { summary } => {
                let filename = path
                    .and_then(|p| p.file_name())
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_else(|| "Selected binary".to_string());
                widgets.row.set_subtitle(&format!("{filename} | {summary}"));
                widgets.badge.set_label("Valid");
                widgets.badge.add_css_class("badge-valid");
                widgets.clear_btn.set_visible(true);
            }
            FileValidationState::Invalid { reason } => {
                let filename = path
                    .and_then(|p| p.file_name())
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_else(|| "Invalid file".to_string());
                widgets.row.set_subtitle(&format!("{filename}: {reason}"));
                widgets.badge.set_label("Invalid");
                widgets.badge.add_css_class("badge-invalid");
                widgets.clear_btn.set_visible(true);
            }
        }

        widgets.browse_btn.set_sensitive(!locked);
        widgets.clear_btn.set_sensitive(!locked);
    }
}

fn open_binary_chooser(
    window: &adw::ApplicationWindow,
    slot: SessionFileSlot,
    sender: ComponentSender<PenumbraApp>,
) {
    let filter = gtk4::FileFilter::new();
    filter.set_name(Some("MediaTek binaries (*.bin, *.img, *.auth)"));
    filter.add_pattern("*.bin");
    filter.add_pattern("*.img");
    filter.add_pattern("*.auth");

    let all_filter = gtk4::FileFilter::new();
    all_filter.set_name(Some("All files"));
    all_filter.add_pattern("*");

    let filters = gio::ListStore::new::<gtk4::FileFilter>();
    filters.append(&filter);
    filters.append(&all_filter);

    let dialog = gtk4::FileDialog::builder()
        .title(slot.dialog_title())
        .modal(true)
        .filters(&filters)
        .build();

    dialog.open(Some(window), gio::Cancellable::NONE, move |res| {
        if let Ok(file) = res
            && let Some(path) = file.path()
        {
            sender.input(AppMsg::SelectSessionFile { slot, path });
        }
    });
}
