// SPDX-License-Identifier: AGPL-3.0-or-later

#![allow(dead_code)]

pub const MAX_PEEK_PREVIEW_BYTES: u64 = 64 * 1024;

pub fn parse_u64_hex_or_dec(raw: &str, field: &str) -> Result<u64, String> {
    let cleaned = raw.trim().replace('_', "");
    if cleaned.is_empty() {
        return Err(format!("{field} is required."));
    }
    if cleaned.starts_with('-') {
        return Err(format!("{field} cannot be negative."));
    }

    if let Some(hex_digits) = cleaned
        .strip_prefix("0x")
        .or_else(|| cleaned.strip_prefix("0X"))
    {
        if hex_digits.is_empty() {
            return Err(format!("{field} has an empty hex prefix."));
        }
        u64::from_str_radix(hex_digits, 16)
            .map_err(|_| format!("Invalid hex {field}: '{raw}'"))
    } else {
        cleaned
            .parse::<u64>()
            .map_err(|_| format!("Invalid {field}: '{raw}' (use decimal or 0x hex)"))
    }
}

pub fn parse_positive_u64_hex_or_dec(raw: &str, field: &str) -> Result<u64, String> {
    let value = parse_u64_hex_or_dec(raw, field)?;
    if value == 0 {
        return Err(format!("{field} must be greater than 0."));
    }
    Ok(value)
}

pub fn parse_u32_hex_or_dec(raw: &str, field: &str) -> Result<u32, String> {
    let value = parse_u64_hex_or_dec(raw, field)?;
    u32::try_from(value).map_err(|_| format!("{field} exceeds 32-bit unsigned range (max 0xFFFFFFFF)."))
}

pub fn parse_optional_u32_hex_or_dec(raw: &str, field: &str) -> Result<Option<u32>, String> {
    if raw.trim().is_empty() {
        return Ok(None);
    }
    parse_u32_hex_or_dec(raw, field).map(Some)
}

pub fn validate_offset_range(
    address: u64,
    length: u64,
    max_region_size: Option<u64>,
) -> Result<(), String> {
    if length == 0 {
        return Err("Length must be greater than 0 bytes.".to_string());
    }
    let Some(end) = address.checked_add(length) else {
        return Err("Offset + length overflows 64-bit address space.".to_string());
    };
    if let Some(limit) = max_region_size
        && limit > 0
        && end > limit
    {
        return Err(format!(
            "Range 0x{address:X}..0x{end:X} exceeds selected region size (0x{limit:X} bytes)."
        ));
    }
    Ok(())
}

pub fn validate_register_address(address: u64) -> Result<u64, String> {
    if !address.is_multiple_of(4) {
        let aligned = address & !0x3;
        return Err(format!(
            "Register address 0x{address:08X} must be 4-byte aligned (e.g. 0x{aligned:08X})."
        ));
    }
    Ok(address)
}

pub fn validate_peek_preview_length(length: u64) -> Result<(), String> {
    if length == 0 {
        return Err("Peek length must be greater than 0 bytes.".to_string());
    }
    if length > MAX_PEEK_PREVIEW_BYTES {
        return Err(format!(
            "Inline hex preview is capped at {MAX_PEEK_PREVIEW_BYTES} bytes (64 KiB). Use Peek to File for larger dumps."
        ));
    }
    Ok(())
}

pub fn validate_boot_pl_args(
    file_present: bool,
    raw: bool,
    jump_address: Option<u32>,
) -> Result<(), String> {
    if !file_present {
        return Err("Select a preloader or raw binary file first.".to_string());
    }
    if raw && jump_address.is_none() {
        return Err("Jump address (hex/dec) is required when Raw Binary mode is enabled.".to_string());
    }
    Ok(())
}
