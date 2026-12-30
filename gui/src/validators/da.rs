// SPDX-License-Identifier: AGPL-3.0-or-later

#![allow(dead_code)]

use std::fs;
use std::path::Path;

use human_bytes::human_bytes;
use penumbra::hacc::{Da, TryRead};

use crate::models::FileValidationState;

#[derive(Debug, Clone)]
pub struct ValidatedBinary {
    pub bytes: Vec<u8>,
    pub state: FileValidationState,
}

pub fn validate_da_bytes(bytes: &[u8]) -> FileValidationState {
    if bytes.is_empty() {
        return FileValidationState::Invalid {
            reason: "DA file is empty".to_string(),
        };
    }

    match Da::try_read(bytes) {
        Ok(da) => {
            let entry_count = da.entries().count();
            let size_text = human_bytes(bytes.len() as f64);
            FileValidationState::Valid {
                summary: format!("Valid DA ({entry_count} entries, {size_text})"),
            }
        }
        Err(err) => FileValidationState::Invalid {
            reason: format!("Invalid DA binary: {err}"),
        },
    }
}

pub fn validate_da_file(path: &Path) -> ValidatedBinary {
    match fs::read(path) {
        Ok(bytes) => {
            let state = validate_da_bytes(&bytes);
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
