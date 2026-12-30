// SPDX-License-Identifier: AGPL-3.0-or-later

mod app;
mod config;
mod logger;
mod models;
mod ui;
mod validators;
mod worker;

#[cfg(test)]
mod tests;

use std::fs;
use std::path::PathBuf;

use gtk4::gdk;
use gtk4::glib;
use relm4::RelmApp;

use crate::app::PenumbraApp;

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

fn main() {
    let app = RelmApp::new(APP_ID);
    app.run::<PenumbraApp>(());
}
