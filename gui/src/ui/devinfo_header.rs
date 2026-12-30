// SPDX-License-Identifier: AGPL-3.0-or-later

#![allow(dead_code)]

use gtk4::prelude::*;

use crate::models::DevInfoView;

pub struct DevInfoHeaderWidgets {
    pub container: gtk4::Box,
    chipset_value: gtk4::Label,
    soc_id_value: gtk4::Label,
    meid_value: gtk4::Label,
    sbc_badge: gtk4::Label,
    sla_badge: gtk4::Label,
    daa_badge: gtk4::Label,
}

impl DevInfoHeaderWidgets {
    pub fn new() -> Self {
        let container = gtk4::Box::builder()
            .orientation(gtk4::Orientation::Horizontal)
            .spacing(16)
            .homogeneous(false)
            .css_classes(["summary-strip"])
            .build();

        let (chipset_col, chipset_value) = Self::metric_column("CHIPSET / HW CODE", "Not connected", false);
        chipset_col.set_hexpand(true);

        let (soc_col, soc_id_value) = Self::metric_column("SOC ID", "Unavailable", true);
        soc_col.set_hexpand(true);

        let (meid_col, meid_value) = Self::metric_column("MEID", "Unavailable", true);
        meid_col.set_hexpand(true);

        let sec_col = gtk4::Box::builder()
            .orientation(gtk4::Orientation::Vertical)
            .spacing(6)
            .build();
        let sec_caption = gtk4::Label::builder()
            .label("SECURITY CONFIG")
            .halign(gtk4::Align::Start)
            .css_classes(["section-caption"])
            .build();

        let flags_row = gtk4::Box::builder()
            .orientation(gtk4::Orientation::Horizontal)
            .spacing(6)
            .build();

        let sbc_badge = Self::flag_badge("SBC: OFF");
        let sla_badge = Self::flag_badge("SLA: OFF");
        let daa_badge = Self::flag_badge("DAA: OFF");
        flags_row.append(&sbc_badge);
        flags_row.append(&sla_badge);
        flags_row.append(&daa_badge);

        sec_col.append(&sec_caption);
        sec_col.append(&flags_row);

        container.append(&chipset_col);
        container.append(&soc_col);
        container.append(&meid_col);
        container.append(&sec_col);

        Self {
            container,
            chipset_value,
            soc_id_value,
            meid_value,
            sbc_badge,
            sla_badge,
            daa_badge,
        }
    }

    fn metric_column(caption: &str, initial: &str, mono: bool) -> (gtk4::Box, gtk4::Label) {
        let col = gtk4::Box::builder()
            .orientation(gtk4::Orientation::Vertical)
            .spacing(4)
            .build();

        let title = gtk4::Label::builder()
            .label(caption)
            .halign(gtk4::Align::Start)
            .css_classes(["section-caption"])
            .build();

        let value = gtk4::Label::builder()
            .label(initial)
            .halign(gtk4::Align::Start)
            .selectable(true)
            .ellipsize(gtk4::pango::EllipsizeMode::End)
            .build();
        if mono {
            value.add_css_class("mono");
        } else {
            value.add_css_class("heading");
        }

        col.append(&title);
        col.append(&value);
        (col, value)
    }

    fn flag_badge(label: &str) -> gtk4::Label {
        gtk4::Label::builder()
            .label(label)
            .css_classes(["security-flag-off", "mono-sm"])
            .build()
    }

    fn update_flag(badge: &gtk4::Label, name: &str, enabled: bool) {
        badge.remove_css_class("security-flag-on");
        badge.remove_css_class("security-flag-off");
        if enabled {
            badge.set_label(&format!("{name}: ON"));
            badge.add_css_class("security-flag-on");
        } else {
            badge.set_label(&format!("{name}: OFF"));
            badge.add_css_class("security-flag-off");
        }
    }

    pub fn update(&self, devinfo: Option<&DevInfoView>) {
        let Some(info) = devinfo else {
            self.chipset_value.set_label("Not connected");
            self.soc_id_value.set_label("Unavailable");
            self.meid_value.set_label("Unavailable");
            Self::update_flag(&self.sbc_badge, "SBC", false);
            Self::update_flag(&self.sla_badge, "SLA", false);
            Self::update_flag(&self.daa_badge, "DAA", false);
            return;
        };

        self.chipset_value
            .set_label(&format!("{} ({})", info.chipset_name, info.hw_code_hex()));
        self.soc_id_value.set_label(&info.soc_id_short());
        self.soc_id_value.set_tooltip_text(Some(&info.soc_id_hex));
        self.meid_value.set_label(&info.meid_short());
        self.meid_value.set_tooltip_text(Some(&info.meid_hex));

        Self::update_flag(&self.sbc_badge, "SBC", info.sbc);
        Self::update_flag(&self.sla_badge, "SLA", info.sla);
        Self::update_flag(&self.daa_badge, "DAA", info.daa);
    }
}
