// SPDX-License-Identifier: AGPL-3.0-or-later

#![allow(dead_code)]

use std::fs;
use std::path::{Path, PathBuf};

use anyhow::Result;
use config::{Config, Environment, File};
use serde::{Deserialize, Serialize};

use crate::models::WindowControlsConfig;

#[derive(Debug, Deserialize, Clone, Serialize, PartialEq, Eq)]
pub struct TuiConfig {
    pub theme: String,
    #[serde(default)]
    pub compatibility_mode: bool,
    #[serde(default)]
    pub show_stars: bool,
}

impl Default for TuiConfig {
    fn default() -> Self {
        Self {
            theme: "system".to_string(),
            compatibility_mode: false,
            show_stars: true,
        }
    }
}

#[derive(Debug, Default, Deserialize, Clone, Serialize, PartialEq, Eq)]
pub struct AuthConfig {
    pub online_auth: bool,
    pub endpoint: Option<String>,
    pub username: Option<String>,
    pub password: Option<String>,
}

#[derive(Debug, Default, Deserialize, Clone, Serialize, PartialEq, Eq)]
pub struct AntumbraConfig {
    #[serde(default)]
    pub tui: TuiConfig,
    #[serde(default)]
    pub auth: AuthConfig,
}

impl AntumbraConfig {
    pub fn load() -> Self {
        let Some(path) = Self::default_path() else {
            return Self::default();
        };
        Self::load_from_path(&path)
    }

    pub fn load_from_path(path: &Path) -> Self {
        let mut builder = Config::builder();
        let defaults = Self::default();

        builder = builder
            .set_default("tui.theme", defaults.tui.theme)
            .unwrap_or_else(|_| Config::builder())
            .set_default("tui.compatibility_mode", defaults.tui.compatibility_mode)
            .unwrap_or_else(|_| Config::builder())
            .set_default("tui.show_stars", defaults.tui.show_stars)
            .unwrap_or_else(|_| Config::builder())
            .set_default("auth.online_auth", defaults.auth.online_auth)
            .unwrap_or_else(|_| Config::builder())
            .set_default("auth.endpoint", defaults.auth.endpoint)
            .unwrap_or_else(|_| Config::builder())
            .set_default("auth.username", defaults.auth.username)
            .unwrap_or_else(|_| Config::builder())
            .set_default("auth.password", defaults.auth.password)
            .unwrap_or_else(|_| Config::builder());

        builder = builder.add_source(File::from(path).required(false));
        builder = builder.add_source(Environment::with_prefix("ANTUMBRA"));

        match builder.build().and_then(|c| c.try_deserialize::<Self>()) {
            Ok(cfg) => cfg,
            Err(err) => {
                log::warn!("Could not read config from {}: {err}", path.display());
                Self::default()
            }
        }
    }

    pub fn save(&self) -> Result<()> {
        if let Some(path) = Self::default_path() {
            self.save_to_path(&path)?;
        }
        Ok(())
    }

    pub fn save_to_path(&self, path: &Path) -> Result<()> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }

        let toml_string = toml::to_string_pretty(self)?;
        fs::write(path, toml_string)?;
        Ok(())
    }

    pub fn default_path() -> Option<PathBuf> {
        dirs::config_dir().map(|p| p.join("antumbra").join("config.toml"))
    }
}

#[derive(Debug, Default, Deserialize, Clone, Serialize, PartialEq, Eq)]
pub struct GuiConfig {
    #[serde(default)]
    pub window_controls: WindowControlsConfig,
}

impl GuiConfig {
    pub fn load() -> Self {
        let Some(path) = Self::default_path() else {
            return Self::default();
        };
        Self::load_from_path(&path)
    }

    pub fn load_from_path(path: &Path) -> Self {
        if !path.exists() {
            return Self::default();
        }

        match fs::read_to_string(path).and_then(|raw| {
            toml::from_str::<Self>(&raw).map_err(std::io::Error::other)
        }) {
            Ok(cfg) => cfg,
            Err(err) => {
                log::warn!("Could not read GUI config from {}: {err}", path.display());
                Self::default()
            }
        }
    }

    pub fn save(&self) -> Result<()> {
        if let Some(path) = Self::default_path() {
            self.save_to_path(&path)?;
        }
        Ok(())
    }

    pub fn save_to_path(&self, path: &Path) -> Result<()> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }

        let toml_string = toml::to_string_pretty(self)?;
        fs::write(path, toml_string)?;
        Ok(())
    }

    pub fn default_path() -> Option<PathBuf> {
        dirs::config_dir().map(|p| p.join("penumbra-gui").join("config.toml"))
    }
}
