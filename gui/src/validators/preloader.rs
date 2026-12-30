// SPDX-License-Identifier: AGPL-3.0-or-later

#![allow(dead_code)]

use std::fs;
use std::path::Path;

use human_bytes::human_bytes;
use penumbra::hacc::{Preloader, TryRead};

use crate::models::FileValidationState;
use crate::validators::da::ValidatedBinary;

pub fn validate_preloader_bytes(bytes: &[u8]) -> FileValidationState {
    if bytes.is_empty() {
        return FileValidationState::Invalid {
            reason: "Preloader file is empty".to_string(),
        };
    }

    match Preloader::try_read(bytes) {
        Ok(_) => {
            let size_text = human_bytes(bytes.len() as f64);
            FileValidationState::Valid {
                summary: format!("Valid Preloader ({size_text})"),
            }
        }
        Err(err) => FileValidationState::Invalid {
            reason: format!("Invalid Preloader binary: {err}"),
        },
    }
}

pub fn validate_preloader_file(path: &Path) -> ValidatedBinary {
    match fs::read(path) {
        Ok(bytes) => {
            let state = validate_preloader_bytes(&bytes);
            ValidatedBinary { bytes, state }
        }
        Err(err) => ValidatedBinary {
            bytes: Vec::new(),
            state: FileValidationState::Invalid {
                reason: format!("Failed to read file: {err}"),
            },
        },
    }
}
