// SPDX-License-Identifier: AGPL-3.0-or-later

#![allow(dead_code)]

use gtk4::prelude::*;
use libadwaita as adw;
use relm4::ComponentSender;

use crate::app::PenumbraApp;
use crate::models::{BootSlotOption, DevInfoView, DeviceKeysReport};
use crate::ui::advanced_memory::MemoryPanelWidgets;
use crate::ui::advanced_offset::OffsetFlashPanelWidgets;
use crate::ui::advanced_slots::SlotsStoragePanelWidgets;
use crate::ui::advanced_tools::LowLevelToolsPanelWidgets;

pub struct AdvancedViewWidgets {
    pub container: gtk4::Box,
    switcher: adw::ViewSwitcher,
    offline_notice: gtk4::Label,
    pub offset_panel: OffsetFlashPanelWidgets,
    pub memory_panel: MemoryPanelWidgets,
    pub slots_panel: SlotsStoragePanelWidgets,
    pub tools_panel: LowLevelToolsPanelWidgets,
}

impl AdvancedViewWidgets {
    pub fn new(sender: &ComponentSender<PenumbraApp>) -> Self {
        let offset_panel = OffsetFlashPanelWidgets::new(sender);
        let memory_panel = MemoryPanelWidgets::new(sender);
        let slots_panel = SlotsStoragePanelWidgets::new(sender);
        let tools_panel = LowLevelToolsPanelWidgets::new(sender);

        let view_stack = adw::ViewStack::builder()
            .hexpand(true)
            .vexpand(true)
            .build();
        view_stack.add_titled_with_icon(
            &offset_panel.root,
            Some("offset"),
            "Offset Flash",
            "drive-harddisk-symbolic",
        );
        view_stack.add_titled_with_icon(
            &memory_panel.root,
            Some("memory"),
            "Memory",
            "accessories-text-editor-symbolic",
        );
        view_stack.add_titled_with_icon(
            &slots_panel.root,
            Some("slots"),
            "Slots & Storage",
            "view-list-symbolic",
        );
        view_stack.add_titled_with_icon(
            &tools_panel.root,
            Some("tools"),
            "Low-Level & Tools",
            "utilities-terminal-symbolic",
        );

        let switcher = adw::ViewSwitcher::builder()
            .stack(&view_stack)
            .policy(adw::ViewSwitcherPolicy::Wide)
            .halign(gtk4::Align::Center)
            .build();

        let tab_bar = gtk4::Box::builder()
            .orientation(gtk4::Orientation::Vertical)
            .spacing(6)
            .css_classes(["advanced-tab-bar"])
            .build();
        tab_bar.append(&switcher);

        let offline_notice = gtk4::Label::builder()
            .label(
                "No DA session active: Patch DA (Offline), Crash to BROM (Preloader), and Boot Preloader (BROM) are ready in Low-Level & Tools.",
            )
            .wrap(true)
            .justify(gtk4::Justification::Center)
            .halign(gtk4::Align::Center)
            .css_classes(["dim-meta"])
            .build();
        tab_bar.append(&offline_notice);

        let container = gtk4::Box::builder()
            .orientation(gtk4::Orientation::Vertical)
            .hexpand(true)
            .vexpand(true)
            .build();
        container.append(&tab_bar);
        container.append(&view_stack);

        Self {
            container,
            switcher,
            offline_notice,
            offset_panel,
            memory_panel,
            slots_panel,
            tools_panel,
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn update(
        &self,
        info: Option<&DevInfoView>,
        memory_output: Option<&str>,
        active_slot: Option<BootSlotOption>,
        slot_message: Option<&str>,
        pgpt_dump: Option<&str>,
        keys_report: Option<&DeviceKeysReport>,
        tool_output: Option<&str>,
        connected: bool,
        busy: bool,
    ) {
        self.switcher.set_sensitive(!busy);
        self.offline_notice.set_visible(!connected);

        self.offset_panel.update(info, connected, busy);
        self.memory_panel.update(memory_output, connected, busy);
        self.slots_panel
            .update(active_slot, slot_message, pgpt_dump, connected, busy);
        self.tools_panel
            .update(keys_report, tool_output, connected, busy);
    }
}
