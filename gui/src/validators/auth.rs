// SPDX-License-Identifier: AGPL-3.0-or-later

#![allow(dead_code)]

use std::fs;
use std::path::Path;

use human_bytes::human_bytes;
use penumbra::hacc::TryRead;
use penumbra::hacc::gfh::{GfhFile, GfhType};

use crate::models::FileValidationState;
use crate::validators::da::ValidatedBinary;

pub fn validate_auth_bytes(bytes: &[u8]) -> FileValidationState {
    if bytes.is_empty() {
        return FileValidationState::Invalid {
            reason: "Auth file is empty".to_string(),
        };
    }

    let gfh = match GfhFile::try_read(bytes) {
        Ok(file) => file,
        Err(err) => {
            return FileValidationState::Invalid {
                reason: format!("Invalid GFH auth binary: {err}"),
            };
        }
    };

    if gfh.get_gfh(GfhType::ToolAuth).is_none() {
        return FileValidationState::Invalid {
            reason: "Missing ToolAuth GFH header".to_string(),
        };
    }

    let size_text = human_bytes(bytes.len() as f64);
    FileValidationState::Valid {
        summary: format!("Valid Auth ({size_text})"),
    }
}

pub fn validate_auth_file(path: &Path) -> ValidatedBinary {
    match fs::read(path) {
        Ok(bytes) => {
            let state = validate_auth_bytes(&bytes);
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
