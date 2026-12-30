// SPDX-License-Identifier: AGPL-3.0-or-later

#![allow(dead_code)]

use libadwaita as adw;
use relm4::ComponentSender;

use crate::app::PenumbraApp;
use crate::models::WorkspaceRoute;
use crate::ui::advanced_view::AdvancedViewWidgets;
use crate::ui::bootloader_view::BootloaderViewWidgets;
use crate::ui::device_info_view::DeviceInfoPageWidgets;
use crate::ui::rpmb_view::RpmbViewWidgets;
use crate::ui::scatter_view::ScatterViewWidgets;

pub struct SecondaryViews {
    pub scatter: ScatterViewWidgets,
    pub rpmb: RpmbViewWidgets,
    pub bootloader: BootloaderViewWidgets,
    pub device_info: DeviceInfoPageWidgets,
    pub advanced: AdvancedViewWidgets,
}

impl SecondaryViews {
    pub fn new(window: &adw::ApplicationWindow, sender: &ComponentSender<PenumbraApp>) -> Self {
        let scatter = ScatterViewWidgets::new(window, sender);
        let rpmb = RpmbViewWidgets::new(sender);
        let bootloader = BootloaderViewWidgets::new(sender);
        let device_info = DeviceInfoPageWidgets::new(sender);
        let advanced = AdvancedViewWidgets::new(sender);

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
            &self.advanced.container,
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
