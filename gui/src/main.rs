// SPDX-License-Identifier: AGPL-3.0-or-later

mod config;
mod logger;
mod models;
mod validators;
mod worker;

use std::fs;
use std::path::PathBuf;

use adw::prelude::*;
use gtk4::{gdk, glib};
use relm4::prelude::*;

pub const APP_ID: &str = "my.itssho.PenumbraGui";
pub const APP_ICON_NAME: &str = "penumbra-gui";
pub const LOGO_PRIMARY_SVG: &[u8] = include_bytes!("../../assets/logo/logo-primary.svg");
pub const APP_STYLESHEET: &str = include_str!("style.css");

pub fn load_stylesheet() {
    let Some(display) = gdk::Display::default() else {
        return;
    };

    let provider = gtk4::CssProvider::new();
    provider.load_from_string(APP_STYLESHEET);
    gtk4::style_context_add_provider_for_display(
        &display,
        &provider,
        gtk4::STYLE_PROVIDER_PRIORITY_APPLICATION,
    );
}

pub fn logo_texture() -> Option<gdk::Texture> {
    let bytes = glib::Bytes::from_static(LOGO_PRIMARY_SVG);
    gdk::Texture::from_bytes(&bytes).ok()
}

pub fn register_app_icon() {
    let Some(display) = gdk::Display::default() else {
        return;
    };

    if let Some(icon_root) = ensure_runtime_icon_theme() {
        let theme = gtk4::IconTheme::for_display(&display);
        theme.add_search_path(&icon_root);
        gtk4::Window::set_default_icon_name(APP_ICON_NAME);
    }
}

/// Writes the embedded primary SVG into a hicolor icon directory under the
/// user's cache path so GTK's icon theme resolves `APP_ICON_NAME` regardless
/// of the working directory.
fn ensure_runtime_icon_theme() -> Option<PathBuf> {
    let root = dirs::cache_dir()?.join("penumbra-gui").join("icons");
    let svg_dir = root.join("hicolor").join("scalable").join("apps");
    fs::create_dir_all(&svg_dir).ok()?;

    let svg_path = svg_dir.join(format!("{APP_ICON_NAME}.svg"));
    if !svg_path.exists() {
        fs::write(&svg_path, LOGO_PRIMARY_SVG).ok()?;
    }

    Some(root)
}

struct BootstrapApp;

#[relm4::component]
impl SimpleComponent for BootstrapApp {
    type Init = ();
    type Input = ();
    type Output = ();

    view! {
        adw::ApplicationWindow {
            set_title: Some("Penumbra"),
            set_default_width: 1100,
            set_default_height: 720,

            adw::ToolbarView {
                add_top_bar = &adw::HeaderBar {},

                #[wrap(Some)]
                set_content = &adw::StatusPage {
                    set_paintable: logo_texture().as_ref(),
                    set_title: "Penumbra",
                    set_description: Some("MediaTek BROM, Preloader, and Download Agent workstation."),
                },
            }
        }
    }

    fn init(
        _init: Self::Init,
        root: Self::Root,
        _sender: ComponentSender<Self>,
    ) -> ComponentParts<Self> {
        adw::StyleManager::default().set_color_scheme(adw::ColorScheme::ForceDark);
        load_stylesheet();
        register_app_icon();

        let model = Self;
        let widgets = view_output!();
        ComponentParts { model, widgets }
    }
}

fn main() {
    let app = RelmApp::new(APP_ID);
    app.run::<BootstrapApp>(());
}
