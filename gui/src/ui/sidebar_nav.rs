// SPDX-License-Identifier: AGPL-3.0-or-later

#![allow(dead_code)]

use std::cell::Cell;
use std::rc::Rc;

use gtk4::prelude::*;
use relm4::ComponentSender;

use crate::app::{AppMsg, PenumbraApp};
use crate::models::{DeviceConnectionState, TransferProgress, WorkspaceRoute};

struct NavRowEntry {
    route: WorkspaceRoute,
    row: gtk4::ListBoxRow,
    badge: Option<gtk4::Label>,
}

pub struct SidebarNavWidgets {
    pub container: gtk4::ScrolledWindow,
    pub listbox: gtk4::ListBox,
    rows: Vec<NavRowEntry>,
    syncing: Rc<Cell<bool>>,
}

impl SidebarNavWidgets {
    pub fn new(sender: &ComponentSender<PenumbraApp>) -> Self {
        let listbox = gtk4::ListBox::builder()
            .selection_mode(gtk4::SelectionMode::Single)
            .css_classes(["navigation-sidebar"])
            .build();

        let mut rows = Vec::new();

        rows.push(Self::append_nav_row(
            &listbox,
            WorkspaceRoute::Connection,
            "network-wired-symbolic",
            "Connection",
            false,
        ));

        Self::append_section_header(&listbox, "OPERATIONS");
        rows.push(Self::append_nav_row(
            &listbox,
            WorkspaceRoute::Partitions,
            "drive-harddisk-symbolic",
            "Partitions",
            true,
        ));
        rows.push(Self::append_nav_row(
            &listbox,
            WorkspaceRoute::Scatter,
            "document-properties-symbolic",
            "Scatter Flash",
            false,
        ));
        rows.push(Self::append_nav_row(
            &listbox,
            WorkspaceRoute::Rpmb,
            "dialog-password-symbolic",
            "RPMB",
            false,
        ));
        rows.push(Self::append_nav_row(
            &listbox,
            WorkspaceRoute::Bootloader,
            "security-high-symbolic",
            "Bootloader (seccfg)",
            false,
        ));

        Self::append_section_header(&listbox, "INSPECT & TOOLS");
        rows.push(Self::append_nav_row(
            &listbox,
            WorkspaceRoute::DeviceInfo,
            "computer-symbolic",
            "Device Info",
            false,
        ));
        rows.push(Self::append_nav_row(
            &listbox,
            WorkspaceRoute::Advanced,
            "utilities-terminal-symbolic",
            "Advanced (CLI)",
            false,
        ));

        let syncing = Rc::new(Cell::new(false));
        let route_map: Vec<(i32, WorkspaceRoute)> = rows
            .iter()
            .map(|entry| (entry.row.index(), entry.route))
            .collect();

        {
            let sender = sender.clone();
            let syncing_ref = syncing.clone();
            listbox.connect_row_selected(move |_, maybe_row| {
                if syncing_ref.get() {
                    return;
                }
                if let Some(row) = maybe_row {
                    let idx = row.index();
                    if let Some((_, route)) = route_map.iter().find(|(i, _)| *i == idx) {
                        sender.input(AppMsg::SelectRoute(*route));
                    }
                }
            });
        }

        if let Some(first) = rows.first() {
            syncing.set(true);
            listbox.select_row(Some(&first.row));
            syncing.set(false);
        }

        let container = gtk4::ScrolledWindow::builder()
            .hscrollbar_policy(gtk4::PolicyType::Never)
            .vexpand(true)
            .child(&listbox)
            .build();

        Self {
            container,
            listbox,
            rows,
            syncing,
        }
    }

    fn append_section_header(listbox: &gtk4::ListBox, title: &str) {
        let label = gtk4::Label::builder()
            .label(title)
            .halign(gtk4::Align::Start)
            .margin_top(12)
            .margin_bottom(4)
            .margin_start(10)
            .css_classes(["section-caption"])
            .build();

        let row = gtk4::ListBoxRow::builder()
            .selectable(false)
            .activatable(false)
            .sensitive(false)
            .child(&label)
            .build();
        listbox.append(&row);
    }

    fn append_nav_row(
        listbox: &gtk4::ListBox,
        route: WorkspaceRoute,
        icon_name: &str,
        title: &str,
        with_badge: bool,
    ) -> NavRowEntry {
        let content = gtk4::Box::builder()
            .orientation(gtk4::Orientation::Horizontal)
            .spacing(10)
            .margin_top(6)
            .margin_bottom(6)
            .margin_start(6)
            .margin_end(6)
            .build();

        let icon = gtk4::Image::from_icon_name(icon_name);
        let label = gtk4::Label::builder()
            .label(title)
            .halign(gtk4::Align::Start)
            .hexpand(true)
            .build();

        content.append(&icon);
        content.append(&label);

        let badge = if with_badge {
            let b = gtk4::Label::builder()
                .label("")
                .visible(false)
                .css_classes(["badge-muted", "mono-sm"])
                .build();
            content.append(&b);
            Some(b)
        } else {
            None
        };

        let row = gtk4::ListBoxRow::builder()
            .child(&content)
            .sensitive(!route.requires_device())
            .build();
        listbox.append(&row);

        NavRowEntry { route, row, badge }
    }

    pub fn update(
        &self,
        active_route: WorkspaceRoute,
        connection: DeviceConnectionState,
        busy: bool,
        partition_count: usize,
        active_transfer: Option<&TransferProgress>,
    ) {
        let connected = connection.is_connected();

        self.syncing.set(true);
        for entry in &self.rows {
            let enabled = if busy {
                entry.route == active_route
            } else if entry.route.requires_device() {
                connected
            } else {
                true
            };
            entry.row.set_sensitive(enabled);

            if entry.route == active_route {
                self.listbox.select_row(Some(&entry.row));
            }

            if entry.route == WorkspaceRoute::Partitions
                && let Some(ref badge) = entry.badge
            {
                if let Some(progress) = active_transfer {
                    badge.set_label(&format!("{}%", progress.percent()));
                    badge.remove_css_class("badge-muted");
                    badge.add_css_class("status-busy");
                    badge.set_visible(true);
                } else if connected && partition_count > 0 {
                    badge.set_label(&partition_count.to_string());
                    badge.remove_css_class("status-busy");
                    badge.add_css_class("badge-muted");
                    badge.set_visible(true);
                } else {
                    badge.set_visible(false);
                }
            }
        }
        self.syncing.set(false);
    }
}
