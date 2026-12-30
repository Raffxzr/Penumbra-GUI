// SPDX-License-Identifier: AGPL-3.0-or-later

#![allow(dead_code)]

use adw::prelude::*;
use human_bytes::human_bytes;
use libadwaita as adw;

#[derive(Debug, Clone)]
pub struct DestructiveTarget {
    pub name: String,
    pub address: u64,
    pub size: u64,
    pub section: String,
    pub source_note: Option<String>,
}

pub struct DestructivePrompt {
    pub heading: String,
    pub body: String,
    pub confirm_label: String,
    pub backend_note: String,
    pub targets: Vec<DestructiveTarget>,
}

pub fn present_destructive_dialog<F>(
    window: &adw::ApplicationWindow,
    prompt: DestructivePrompt,
    on_confirm: F,
) where
    F: FnOnce() + 'static,
{
    let dialog = adw::AlertDialog::new(Some(&prompt.heading), Some(&prompt.body));
    dialog.add_response("cancel", "Cancel");
    dialog.add_response("confirm", &prompt.confirm_label);
    dialog.set_response_appearance("confirm", adw::ResponseAppearance::Destructive);
    dialog.set_default_response(Some("cancel"));
    dialog.set_close_response("cancel");

    let summary_box = gtk4::Box::builder()
        .orientation(gtk4::Orientation::Vertical)
        .spacing(6)
        .css_classes(["confirm-summary-box"])
        .build();

    let header = gtk4::Label::builder()
        .label(format!("TARGET PARTITIONS ({})", prompt.targets.len()))
        .halign(gtk4::Align::Start)
        .css_classes(["section-caption"])
        .build();
    summary_box.append(&header);

    for target in prompt.targets.iter().take(8) {
        let row = gtk4::Box::builder()
            .orientation(gtk4::Orientation::Horizontal)
            .spacing(10)
            .build();

        let name = gtk4::Label::builder()
            .label(&target.name)
            .halign(gtk4::Align::Start)
            .hexpand(true)
            .css_classes(["mono-sm"])
            .build();

        let meta = if target.size == 0 && target.address == 0 {
            match &target.source_note {
                Some(src) => format!("{} | {}", target.section, src),
                None => target.section.clone(),
            }
        } else {
            match &target.source_note {
                Some(src) => format!(
                    "0x{:012X} | {} | {} | <- {}",
                    target.address,
                    human_bytes(target.size as f64),
                    target.section,
                    src
                ),
                None => format!(
                    "0x{:012X} | {} | {}",
                    target.address,
                    human_bytes(target.size as f64),
                    target.section
                ),
            }
        };

        let meta_label = gtk4::Label::builder()
            .label(&meta)
            .halign(gtk4::Align::End)
            .ellipsize(gtk4::pango::EllipsizeMode::Middle)
            .css_classes(["mono-sm", "dim-meta"])
            .build();

        row.append(&name);
        row.append(&meta_label);
        summary_box.append(&row);
    }

    if prompt.targets.len() > 8 {
        let more = gtk4::Label::builder()
            .label(format!("+ {} more target partition(s)", prompt.targets.len() - 8))
            .halign(gtk4::Align::Start)
            .css_classes(["dim-meta", "mono-sm"])
            .build();
        summary_box.append(&more);
    }

    let note = gtk4::Label::builder()
        .label(&prompt.backend_note)
        .halign(gtk4::Align::Start)
        .wrap(true)
        .margin_top(4)
        .css_classes(["dim-meta", "mono-sm"])
        .build();
    summary_box.append(&note);

    dialog.set_extra_child(Some(&summary_box));

    let callback = std::cell::Cell::new(Some(on_confirm));
    dialog.connect_response(None, move |_, response| {
        if response == "confirm"
            && let Some(cb) = callback.take()
        {
            cb();
        }
    });

    dialog.present(Some(window));
}
