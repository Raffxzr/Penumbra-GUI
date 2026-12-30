// SPDX-License-Identifier: AGPL-3.0-or-later

#![allow(dead_code)]

use adw::prelude::*;
use libadwaita as adw;
use relm4::ComponentSender;

use crate::app::PenumbraApp;
use crate::models::WorkspaceRoute;
use crate::ui::bootloader_view::BootloaderViewWidgets;
use crate::ui::device_info_view::DeviceInfoPageWidgets;
use crate::ui::rpmb_view::RpmbViewWidgets;
use crate::ui::scatter_view::ScatterViewWidgets;

pub struct SecondaryViews {
    pub scatter: ScatterViewWidgets,
    pub rpmb: RpmbViewWidgets,
    pub bootloader: BootloaderViewWidgets,
    pub device_info: DeviceInfoPageWidgets,
    pub advanced: gtk4::Widget,
}

impl SecondaryViews {
    pub fn new(window: &adw::ApplicationWindow, sender: &ComponentSender<PenumbraApp>) -> Self {
        let scatter = ScatterViewWidgets::new(window, sender);
        let rpmb = RpmbViewWidgets::new(sender);
        let bootloader = BootloaderViewWidgets::new(sender);
        let device_info = DeviceInfoPageWidgets::new(sender);

        let advanced = build_milestone_stub(
            "utilities-terminal-symbolic",
            "Advanced CLI Tools (Coming Soon)",
            "Planned for Milestone 2B. Organizes raw offset I/O, memory peek/poke, A/B slot switching, eFuse, and offline patch-da.",
            &[
                "Raw Offset Flash (read-offset, write-offset, erase-offset)",
                "Memory & Registers (peek, poke, peek32, poke32) and A/B boot slots",
                "Keys, eFuse read/write, and offline patch-da utility",
            ],
        );

        Self {
            scatter,
            rpmb,
            bootloader,
            device_info,
            advanced,
        }
    }

    pub fn register_in_stack(&self, stack: &gtk4::Stack) {
        stack.add_named(
            &self.scatter.container,
            Some(route_stack_name(WorkspaceRoute::Scatter)),
        );
        stack.add_named(&self.rpmb.root, Some(route_stack_name(WorkspaceRoute::Rpmb)));
        stack.add_named(
            &self.bootloader.root,
            Some(route_stack_name(WorkspaceRoute::Bootloader)),
        );
        stack.add_named(
            &self.device_info.root,
            Some(route_stack_name(WorkspaceRoute::DeviceInfo)),
        );
        stack.add_named(
            &self.advanced,
            Some(route_stack_name(WorkspaceRoute::Advanced)),
        );
    }
}

pub const fn route_stack_name(route: WorkspaceRoute) -> &'static str {
    match route {
        WorkspaceRoute::Connection => "connection",
        WorkspaceRoute::Partitions => "partitions",
        WorkspaceRoute::Scatter => "scatter",
        WorkspaceRoute::Rpmb => "rpmb",
        WorkspaceRoute::Bootloader => "bootloader",
        WorkspaceRoute::DeviceInfo => "device_info",
        WorkspaceRoute::Advanced => "advanced",
    }
}

fn build_milestone_stub(
    icon_name: &str,
    title: &str,
    description: &str,
    items: &[&str],
) -> gtk4::Widget {
    // TODO: Replace Milestone 2B Advanced CLI placeholder with interactive tools in Milestone 2B.
    let group = adw::PreferencesGroup::builder()
        .title("Planned Capabilities")
        .build();

    for item in items {
        let row = adw::ActionRow::builder().title(*item).build();
        group.add(&row);
    }

    let clamp = adw::Clamp::builder()
        .maximum_size(580)
        .child(&group)
        .build();

    let status = adw::StatusPage::builder()
        .icon_name(icon_name)
        .title(title)
        .description(description)
        .child(&clamp)
        .build();

    gtk4::ScrolledWindow::builder()
        .hscrollbar_policy(gtk4::PolicyType::Never)
        .hexpand(true)
        .vexpand(true)
        .child(&status)
        .build()
        .upcast()
}
