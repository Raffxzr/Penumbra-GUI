// SPDX-License-Identifier: AGPL-3.0-or-later

use std::path::Path;

use crate::config::AntumbraConfig;
use crate::models::{
    DaLogLevelOption,
    FileValidationState,
    LogEntry,
    LogFilter,
    LogSeverity,
    PortBackendOption,
    QueueItem,
    QueueItemStatus,
    TransferProgress,
    format_bytes_mib,
    format_duration_mmss,
    format_throughput_mbs,
    parse_optional_hex_u16,
    shorten_hex,
};
use crate::validators::{auth, da, preloader};

#[test]
fn da_validator_rejects_empty_and_corrupt_bytes() {
    assert!(matches!(
        da::validate_da_bytes(&[]),
        FileValidationState::Invalid { .. }
    ));
    assert!(matches!(
        da::validate_da_bytes(&[0xDE, 0xAD, 0xBE, 0xEF]),
        FileValidationState::Invalid { .. }
    ));
    let missing = da::validate_da_file(Path::new("/nonexistent/penumbra_missing_da.bin"));
    assert!(missing.bytes.is_empty());
    assert!(matches!(missing.state, FileValidationState::Invalid { .. }));
}

#[test]
fn preloader_validator_rejects_empty_and_corrupt_bytes() {
    assert!(matches!(
        preloader::validate_preloader_bytes(&[]),
        FileValidationState::Invalid { .. }
    ));
    assert!(matches!(
        preloader::validate_preloader_bytes(b"not a mediatek preloader"),
        FileValidationState::Invalid { .. }
    ));
}

#[test]
fn auth_validator_rejects_empty_and_non_gfh_bytes() {
    assert!(matches!(
        auth::validate_auth_bytes(&[]),
        FileValidationState::Invalid { .. }
    ));
    assert!(matches!(
        auth::validate_auth_bytes(&[0u8; 64]),
        FileValidationState::Invalid { .. }
    ));
}

#[test]
fn hex_u16_parser_handles_prefixed_bare_empty_and_invalid_values() {
    assert_eq!(parse_optional_hex_u16(""), Ok(None));
    assert_eq!(parse_optional_hex_u16("   "), Ok(None));
    assert_eq!(parse_optional_hex_u16("0x0E8D"), Ok(Some(0x0E8D)));
    assert_eq!(parse_optional_hex_u16("0X2000"), Ok(Some(0x2000)));
    assert_eq!(parse_optional_hex_u16("0003"), Ok(Some(0x0003)));
    assert!(parse_optional_hex_u16("0x10000").is_err());
    assert!(parse_optional_hex_u16("not-hex").is_err());
}

#[test]
fn byte_speed_and_duration_formatters_output_expected_strings() {
    assert_eq!(format_bytes_mib(512), "512 B");
    assert_eq!(format_bytes_mib(2048), "2.0 KiB");
    assert_eq!(format_bytes_mib(32 * 1024 * 1024), "32.0 MiB");

    assert_eq!(format_throughput_mbs(0.0), "0.0 MB/s");
    assert_eq!(format_throughput_mbs(12.5 * 1024.0 * 1024.0), "12.5 MB/s");

    assert_eq!(format_duration_mmss(0.0), "00:00");
    assert_eq!(format_duration_mmss(65.0), "01:05");
    assert_eq!(format_duration_mmss(-1.0), "00:00");
    assert_eq!(format_duration_mmss(f64::NAN), "00:00");
}

#[test]
fn shorten_hex_handles_empty_zero_short_and_long_ids() {
    assert_eq!(shorten_hex("", 8, 6), "Unavailable");
    assert_eq!(shorten_hex("0000000000000000", 8, 6), "Not reported");
    assert_eq!(shorten_hex("ABCDEF1234", 8, 6), "ABCDEF1234");
    assert_eq!(
        shorten_hex("0123456789ABCDEF0123456789ABCDEF", 8, 6),
        "01234567...ABCDEF"
    );
}

#[test]
fn transfer_progress_calculates_fraction_percent_and_eta() {
    let progress = TransferProgress {
        operation_title: "Flashing Partitions".to_string(),
        detail_path: "/tmp/boot.img".to_string(),
        written_bytes: 50 * 1024 * 1024,
        total_bytes: 100 * 1024 * 1024,
        speed_bytes_per_sec: 10.0 * 1024.0 * 1024.0,
        elapsed_secs: 5.0,
        current_index: 0,
        total_items: 1,
        cancelling: false,
        queue: vec![QueueItem {
            name: "boot".to_string(),
            address: 0x1000,
            size: 100 * 1024 * 1024,
            status: QueueItemStatus::Active,
            written: 50 * 1024 * 1024,
        }],
    };

    assert!((progress.fraction() - 0.5).abs() < 1e-6);
    assert_eq!(progress.percent(), 50);
    assert_eq!(progress.format_progress_mib(), "50.0 MiB / 100.0 MiB (50%)");
    assert_eq!(progress.format_speed(), "10.0 MB/s");
    assert_eq!(progress.format_elapsed(), "00:05");
    assert_eq!(progress.format_eta(), "00:05");
    assert_eq!(progress.queue[0].percent(), 50);
}

#[test]
fn log_filter_and_formatting_include_text_prefixes() {
    let entry = LogEntry {
        timestamp: "12:34:56".to_string(),
        severity: LogSeverity::Warn,
        source: "CORE",
        message: "Port busy".to_string(),
    };
    assert_eq!(entry.format_line(), "[12:34:56] [WARN] [CORE] Port busy");
    assert!(LogSeverity::Warn.matches_filter(LogFilter::All));
    assert!(LogSeverity::Warn.matches_filter(LogFilter::Warn));
    assert!(!LogSeverity::Warn.matches_filter(LogFilter::Error));
    assert!(!LogSeverity::Debug.matches_filter(LogFilter::Info));
}

#[test]
fn backend_and_log_level_option_indices_round_trip() {
    for backend in PortBackendOption::ALL {
        assert_eq!(PortBackendOption::from_index(backend.to_index()), backend);
    }
    for level in DaLogLevelOption::ALL {
        assert_eq!(DaLogLevelOption::from_index(level.to_index()), level);
    }
}

#[test]
fn antumbra_config_saves_and_reloads_round_trip() {
    let temp_path = std::env::temp_dir().join(format!(
        "penumbra-gui-config-test-{}.toml",
        std::process::id()
    ));

    let mut cfg = AntumbraConfig::default();
    cfg.auth.online_auth = true;
    cfg.auth.endpoint = Some("https://auth.example.invalid".to_string());
    cfg.auth.username = Some("tester".to_string());
    cfg.auth.password = Some("secret".to_string());

    cfg.save_to_path(&temp_path).expect("save config to temp file");
    let loaded = AntumbraConfig::load_from_path(&temp_path);
    let _ = std::fs::remove_file(&temp_path);

    assert_eq!(loaded, cfg);
}
