// SPDX-License-Identifier: AGPL-3.0-or-later

#![allow(dead_code)]

use std::fs;
use std::path::{Path, PathBuf};

use penumbra::da::{ScatterFile, ScatterPartition};

use crate::models::{ScatterDocument, ScatterEntry};

pub fn parse_scatter_file(path: &Path) -> Result<ScatterDocument, String> {
    let content = fs::read_to_string(path)
        .map_err(|err| format!("Failed to read scatter file {}: {err}", path.display()))?;
    let base_dir = path.parent().unwrap_or_else(|| Path::new("."));
    parse_scatter_str(&content, base_dir, path.to_path_buf())
}

pub fn parse_scatter_str(
    content: &str,
    base_dir: &Path,
    scatter_path: PathBuf,
) -> Result<ScatterDocument, String> {
    let trimmed = content.trim_start_matches('\u{feff}').trim();
    if trimmed.is_empty() {
        return Err("Scatter file is empty.".to_string());
    }

    let is_xml = scatter_path
        .extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| ext.eq_ignore_ascii_case("xml"))
        || trimmed.starts_with('<');

    let (parsed, format_label) = if is_xml {
        let scatter = ScatterFile::from_xml(trimmed)
            .map_err(|err| format!("Invalid XML scatter file: {err}"))?;
        (scatter, "XML")
    } else {
        let scatter = ScatterFile::from_yaml(trimmed)
            .map_err(|err| format!("Invalid TXT/YAML scatter file: {err}"))?;
        (scatter, "TXT/YAML")
    };

    let entries: Vec<ScatterEntry> = parsed
        .partitions()
        .iter()
        .filter(|part| !part.part.name.trim().is_empty())
        .map(|part| build_scatter_entry(part, base_dir))
        .collect();

    if entries.is_empty() {
        return Err("Scatter file contains no valid partition entries.".to_string());
    }

    Ok(ScatterDocument {
        scatter_path,
        format_label,
        entries,
    })
}

fn build_scatter_entry(part: &ScatterPartition, base_dir: &Path) -> ScatterEntry {
    let (file_name, resolved_path, file_exists, file_size) = match &part.path {
        Some(rel) => {
            let raw_name = rel.to_string_lossy().into_owned();
            let clean = raw_name.trim_start_matches("./");
            let full = if Path::new(clean).is_absolute() {
                PathBuf::from(clean)
            } else {
                base_dir.join(clean)
            };
            match fs::metadata(&full) {
                Ok(meta) if meta.is_file() => (Some(raw_name), Some(full), true, meta.len()),
                _ => (Some(raw_name), Some(full), false, 0),
            }
        }
        None => (None, None, false, 0),
    };

    let op_label: &'static str = part.op.into();

    ScatterEntry {
        partition_name: part.part.name.clone(),
        file_name,
        resolved_path,
        file_exists,
        file_size,
        address: part.part.address,
        partition_size: part.part.size,
        section: part.kind().to_string(),
        operation: op_label.to_string(),
        is_download: part.download,
        selected: part.download && file_exists,
    }
}
