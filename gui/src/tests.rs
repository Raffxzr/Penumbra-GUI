// SPDX-License-Identifier: AGPL-3.0-or-later

use std::path::Path;

use penumbra::hacc::LockState;
use penumbra::port::ConnectionType;

use crate::config::{AntumbraConfig, GuiConfig};
use crate::models::{
    BootSlotOption,
    BootloaderAction,
    DaLogLevelOption,
    DevInfoView,
    DeviceConnectionState,
    DeviceKeysReport,
    FileValidationState,
    LogEntry,
    LogFilter,
    LogSeverity,
    PartitionRow,
    PortBackendOption,
    QueueItem,
    QueueItemStatus,
    RpmbRegionOption,
    StorageSectionOption,
    StorageView,
    TransferProgress,
    WindowButtonPosition,
    WindowButtonStyle,
    WindowControlsConfig,
    WorkspaceRoute,
    build_decoration_layout,
    format_bytes_mib,
    format_duration_mmss,
    format_hex_dump,
    format_pgpt_dump,
    format_throughput_mbs,
    parse_optional_hex_u16,
    parse_optional_u32_decimal,
    parse_u32_decimal,
    shorten_hex,
};
use crate::validators::{auth, da, numeric, preloader, scatter};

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

#[test]
fn window_controls_option_indices_round_trip() {
    for style in WindowButtonStyle::ALL {
        assert_eq!(WindowButtonStyle::from_index(style.to_index()), style);
    }
    for pos in WindowButtonPosition::ALL {
        assert_eq!(WindowButtonPosition::from_index(pos.to_index()), pos);
    }
}

#[test]
fn decoration_layout_builder_generates_expected_header_layouts() {
    let sys = build_decoration_layout(WindowButtonPosition::System, true, true);
    assert_eq!(sys.sidebar, None);
    assert_eq!(sys.content, None);
    assert!(sys.show_sidebar_start);
    assert!(!sys.show_sidebar_end);
    assert!(sys.show_content_start);
    assert!(sys.show_content_end);

    let left_all = build_decoration_layout(WindowButtonPosition::Left, true, true);
    assert_eq!(left_all.sidebar.as_deref(), Some("close,minimize,maximize:"));
    assert_eq!(left_all.content.as_deref(), Some(""));
    assert!(left_all.show_sidebar_start);
    assert!(!left_all.show_sidebar_end);
    assert!(!left_all.show_content_start);
    assert!(!left_all.show_content_end);

    let left_min = build_decoration_layout(WindowButtonPosition::Left, true, false);
    assert_eq!(left_min.sidebar.as_deref(), Some("close,minimize:"));
    assert_eq!(left_min.content.as_deref(), Some(""));

    let left_max = build_decoration_layout(WindowButtonPosition::Left, false, true);
    assert_eq!(left_max.sidebar.as_deref(), Some("close,maximize:"));

    let left_close_only = build_decoration_layout(WindowButtonPosition::Left, false, false);
    assert_eq!(left_close_only.sidebar.as_deref(), Some("close:"));

    let right_all = build_decoration_layout(WindowButtonPosition::Right, true, true);
    assert_eq!(right_all.sidebar.as_deref(), Some(""));
    assert_eq!(right_all.content.as_deref(), Some(":minimize,maximize,close"));
    assert!(!right_all.show_sidebar_start);
    assert!(!right_all.show_sidebar_end);
    assert!(!right_all.show_content_start);
    assert!(right_all.show_content_end);

    let right_min = build_decoration_layout(WindowButtonPosition::Right, true, false);
    assert_eq!(right_min.content.as_deref(), Some(":minimize,close"));

    let right_max = build_decoration_layout(WindowButtonPosition::Right, false, true);
    assert_eq!(right_max.content.as_deref(), Some(":maximize,close"));

    let right_close_only = build_decoration_layout(WindowButtonPosition::Right, false, false);
    assert_eq!(right_close_only.content.as_deref(), Some(":close"));
}

#[test]
fn gui_config_window_controls_saves_and_reloads_round_trip() {
    let temp_path = std::env::temp_dir().join(format!(
        "penumbra-gui-window-controls-test-{}.toml",
        std::process::id()
    ));

    let cfg = GuiConfig {
        window_controls: WindowControlsConfig {
            button_style: WindowButtonStyle::MacOS,
            button_position: WindowButtonPosition::Left,
            show_minimize: false,
            show_maximize: true,
        },
    };

    cfg.save_to_path(&temp_path)
        .expect("save GUI config to temp file");
    let loaded = GuiConfig::load_from_path(&temp_path);
    let _ = std::fs::remove_file(&temp_path);

    assert_eq!(loaded, cfg);
    assert_eq!(
        loaded.window_controls.header_layouts().sidebar.as_deref(),
        Some("close,maximize:")
    );
}

#[test]
fn gui_config_defaults_and_partial_toml_deserialize_cleanly() {
    let missing = GuiConfig::load_from_path(Path::new("/nonexistent/penumbra_missing_gui.toml"));
    assert_eq!(missing, GuiConfig::default());
    assert_eq!(missing.window_controls.button_style, WindowButtonStyle::System);
    assert_eq!(missing.window_controls.button_position, WindowButtonPosition::System);
    assert!(missing.window_controls.show_minimize);
    assert!(missing.window_controls.show_maximize);

    let partial: GuiConfig = toml::from_str(
        r#"
[window_controls]
button_style = "macos"
"#,
    )
    .expect("parse partial GuiConfig TOML");
    assert_eq!(partial.window_controls.button_style, WindowButtonStyle::MacOS);
    assert_eq!(partial.window_controls.button_position, WindowButtonPosition::System);
    assert!(partial.window_controls.show_minimize);
    assert!(partial.window_controls.show_maximize);
}

#[test]
fn scatter_parser_reads_yaml_txt_and_checks_image_existence() {
    let dir = std::env::temp_dir().join(format!(
        "penumbra-gui-scatter-yaml-test-{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("create temp scatter dir");
    std::fs::write(dir.join("boot.img"), [0x5Au8; 64]).expect("write boot image");

    let yaml = r#"
- partition_index: SYS0
  partition_name: boot
  file_name: boot.img
  is_download: true
  linear_start_addr: 0x10000
  partition_size: 0x2000000
  region: EMMC_USER
  operation_type: UPDATE
- partition_index: SYS1
  partition_name: system
  file_name: system.img
  is_download: true
  linear_start_addr: 0x2010000
  partition_size: 0x40000000
  region: EMMC_USER
  operation_type: UPDATE
- partition_index: SYS2
  partition_name: userdata
  file_name: NONE
  is_download: false
  linear_start_addr: 0x42010000
  partition_size: 0x80000000
  region: EMMC_USER
  operation_type: INVISIBLE
"#;

    let doc = scatter::parse_scatter_str(yaml, &dir, dir.join("MT6768_Android_scatter.txt"))
        .expect("parse YAML scatter");
    let _ = std::fs::remove_dir_all(&dir);

    assert_eq!(doc.format_label, "TXT/YAML");
    assert_eq!(doc.total_count(), 3);
    assert_eq!(doc.flashable_count(), 1);
    assert_eq!(doc.missing_download_count(), 1);
    assert_eq!(doc.selected_count(), 1);
    assert_eq!(doc.selected_total_bytes(), 64);

    assert_eq!(doc.entries[0].partition_name, "boot");
    assert!(doc.entries[0].file_exists);
    assert!(doc.entries[0].selected);
    assert_eq!(doc.entries[1].partition_name, "system");
    assert!(!doc.entries[1].file_exists);
    assert!(!doc.entries[1].selected);
    assert_eq!(doc.entries[2].file_name, None);
}

#[test]
fn scatter_parser_reads_xml_scatter_and_resolves_paths() {
    let dir = std::env::temp_dir().join(format!(
        "penumbra-gui-scatter-xml-test-{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("create temp xml scatter dir");
    std::fs::write(dir.join("lk.bin"), [0xA5u8; 128]).expect("write lk image");

    let xml = r#"
<scatter>
  <storage_type>
    <partition_index>
      <partition_name>lk</partition_name>
      <file_name>lk.bin</file_name>
      <is_download>true</is_download>
      <linear_start_addr>0x20000</linear_start_addr>
      <partition_size>0x100000</partition_size>
      <region>UFS_LU2</region>
      <operation_type>UPDATE</operation_type>
    </partition_index>
  </storage_type>
</scatter>
"#;

    let doc = scatter::parse_scatter_str(xml, &dir, dir.join("MT6893_Android_scatter.xml"))
        .expect("parse XML scatter");
    let _ = std::fs::remove_dir_all(&dir);

    assert_eq!(doc.format_label, "XML");
    assert_eq!(doc.total_count(), 1);
    assert_eq!(doc.flashable_count(), 1);
    assert_eq!(doc.entries[0].partition_name, "lk");
    assert_eq!(doc.entries[0].address, 0x20000);
    assert_eq!(doc.entries[0].file_size, 128);
    assert!(doc.entries[0].selected);
}

#[test]
fn scatter_parser_rejects_empty_and_invalid_inputs() {
    let dir = Path::new("/tmp");
    assert!(scatter::parse_scatter_str("", dir, dir.join("empty.txt")).is_err());
    assert!(scatter::parse_scatter_str("   \n", dir, dir.join("blank.xml")).is_err());
    assert!(scatter::parse_scatter_str("<broken", dir, dir.join("bad.xml")).is_err());
    assert!(scatter::parse_scatter_str("key: value", dir, dir.join("noparts.txt")).is_err());
}

#[test]
fn rpmb_region_bootloader_and_decimal_parsers_validate_inputs() {
    for region in RpmbRegionOption::ALL {
        assert_eq!(RpmbRegionOption::from_index(region.to_index()), region);
    }
    assert_eq!(BootloaderAction::Unlock.to_lock_state(), LockState::Unlock);
    assert_eq!(BootloaderAction::Lock.to_lock_state(), LockState::Lock);

    assert_eq!(parse_u32_decimal("", "Start Sector"), Ok(0));
    assert_eq!(parse_u32_decimal(" 16 ", "Start Sector"), Ok(16));
    assert!(parse_u32_decimal("-1", "Start Sector").is_err());
    assert!(parse_u32_decimal("0x10", "Start Sector").is_err());

    assert_eq!(parse_optional_u32_decimal("", "Sector Count"), Ok(None));
    assert_eq!(parse_optional_u32_decimal("64", "Sector Count"), Ok(Some(64)));
    assert!(parse_optional_u32_decimal("0", "Sector Count").is_err());
    assert!(parse_optional_u32_decimal("abc", "Sector Count").is_err());
}

#[test]
fn device_info_full_report_formats_hardware_and_storage_details() {
    let info = DevInfoView {
        chipset_name: "MT6768 (Helio G85)".to_string(),
        hw_code: 0x0707,
        hw_subcode: 0x8A00,
        hw_ver: 0xCA00,
        sw_ver: 0x0000,
        soc_id_hex: "0123456789ABCDEF".to_string(),
        meid_hex: "FEDCBA9876543210".to_string(),
        sbc: true,
        sla: false,
        daa: true,
        storage: Some(StorageView {
            kind_name: "EMMC".to_string(),
            block_size: 512,
            total_size: 64 * 1024 * 1024 * 1024,
            pl1_size: 4 * 1024 * 1024,
            pl2_size: 4 * 1024 * 1024,
            user_size: 63 * 1024 * 1024 * 1024,
            rpmb_size: 4 * 1024 * 1024,
            cid_hex: "AABBCCDD11223344".to_string(),
            gp_sizes: Some([0, 0, 0, 0]),
        }),
    };

    assert_eq!(info.storage.as_ref().unwrap().rpmb_max_sectors(), 16384);

    let report = info.format_full_report(
        DeviceConnectionState::Connected(ConnectionType::Da),
        Some("/dev/ttyACM0"),
        42,
    );
    assert!(report.contains("Connected (DA)"));
    assert!(report.contains("/dev/ttyACM0"));
    assert!(report.contains("Partition Count: 42"));
    assert!(report.contains("MT6768 (Helio G85)"));
    assert!(report.contains("0x0707 / 0x8A00"));
    assert!(report.contains("0123456789ABCDEF"));
    assert!(report.contains("FEDCBA9876543210"));
    assert!(report.contains("SBC=ON SLA=OFF DAA=ON"));
    assert!(report.contains("Storage Type: EMMC (block size 512 bytes)"));
    assert!(report.contains("Storage CID: AABBCCDD11223344"));
}

#[test]
fn numeric_hex_and_decimal_parsers_handle_valid_and_invalid_inputs() {
    assert_eq!(numeric::parse_u64_hex_or_dec("0", "Offset"), Ok(0));
    assert_eq!(numeric::parse_u64_hex_or_dec("4096", "Offset"), Ok(4096));
    assert_eq!(numeric::parse_u64_hex_or_dec("0x10_00", "Offset"), Ok(0x1000));
    assert_eq!(numeric::parse_u64_hex_or_dec("0XFF", "Offset"), Ok(255));
    assert!(numeric::parse_u64_hex_or_dec("", "Offset").is_err());
    assert!(numeric::parse_u64_hex_or_dec("-4", "Offset").is_err());
    assert!(numeric::parse_u64_hex_or_dec("0x", "Offset").is_err());
    assert!(numeric::parse_u64_hex_or_dec("0xZZ", "Offset").is_err());

    assert!(numeric::parse_positive_u64_hex_or_dec("0", "Length").is_err());
    assert_eq!(numeric::parse_positive_u64_hex_or_dec("0x400", "Length"), Ok(1024));

    assert_eq!(
        numeric::parse_u32_hex_or_dec("0xFFFF_FFFF", "Value"),
        Ok(u32::MAX)
    );
    assert!(numeric::parse_u32_hex_or_dec("0x1_0000_0000", "Value").is_err());

    assert_eq!(numeric::parse_optional_u32_hex_or_dec("  ", "Jump"), Ok(None));
    assert_eq!(
        numeric::parse_optional_u32_hex_or_dec("0x201000", "Jump"),
        Ok(Some(0x201000))
    );
}

#[test]
fn advanced_range_register_peek_and_boot_pl_validators_enforce_bounds() {
    assert!(numeric::validate_offset_range(0x1000, 0x2000, Some(0x4000)).is_ok());
    assert!(numeric::validate_offset_range(0x1000, 0, Some(0x4000)).is_err());
    assert!(numeric::validate_offset_range(u64::MAX - 8, 16, None).is_err());
    assert!(numeric::validate_offset_range(0x3000, 0x2000, Some(0x4000)).is_err());

    assert_eq!(numeric::validate_register_address(0x1000_A000), Ok(0x1000_A000));
    let misaligned = numeric::validate_register_address(0x1000_A002).unwrap_err();
    assert!(misaligned.contains("0x1000A000"));

    assert!(numeric::validate_peek_preview_length(0).is_err());
    assert!(numeric::validate_peek_preview_length(numeric::MAX_PEEK_PREVIEW_BYTES).is_ok());
    assert!(numeric::validate_peek_preview_length(numeric::MAX_PEEK_PREVIEW_BYTES + 1).is_err());

    assert!(numeric::validate_boot_pl_args(false, false, None).is_err());
    assert!(numeric::validate_boot_pl_args(true, true, None).is_err());
    assert!(numeric::validate_boot_pl_args(true, true, Some(0x201000)).is_ok());
    assert!(numeric::validate_boot_pl_args(true, false, None).is_ok());
}

#[test]
fn advanced_formatters_and_option_enums_work_cleanly() {
    for sec in StorageSectionOption::ALL {
        assert_eq!(StorageSectionOption::from_index(sec.to_index()), sec);
    }
    assert_eq!(
        BootSlotOption::from_boot_partition(BootSlotOption::A.to_boot_partition()),
        BootSlotOption::A
    );
    assert_eq!(
        BootSlotOption::from_boot_partition(BootSlotOption::B.to_boot_partition()),
        BootSlotOption::B
    );
    assert!(!WorkspaceRoute::Advanced.requires_device());
    assert!(WorkspaceRoute::Partitions.requires_device());

    assert_eq!(format_hex_dump(0x1000, &[], 64), "(0 bytes)");
    let dump = format_hex_dump(0x1000, b"Hello\x00World!", 8);
    assert!(dump.contains("0x00001000"));
    assert!(dump.contains("48 65 6C 6C 6F 00 57 6F"));
    assert!(dump.contains("showing 8 of 12 bytes"));

    assert_eq!(format_pgpt_dump(&[]), "Partition table is empty.");
    let pgpt = format_pgpt_dump(&[PartitionRow {
        name: "boot_a".to_string(),
        address: 0x40000,
        size: 32 * 1024 * 1024,
        section: "EMMC-USER".to_string(),
        selected: false,
    }]);
    assert!(pgpt.contains("boot_a"));
    assert!(pgpt.contains("0x0000000000040000"));
    assert!(pgpt.contains("EMMC-USER"));

    let keys = DeviceKeysReport {
        sec_fuse: 0x0000_0007,
        soc_id_hex: "1122".to_string(),
        hrid_hex: "3344".to_string(),
        meid_hex: "5566".to_string(),
        pubk_hex: "7788".to_string(),
        rpmb_key_hex: "AA".to_string(),
        fde_key_hex: "BB".to_string(),
        tee_key_hex: "CC".to_string(),
        rot_key_hex: "DD".to_string(),
    };
    let text = keys.format_report();
    assert!(text.contains("SEC Fuse   : 0x00000007"));
    assert!(text.contains("RPMB Key   : AA"));
    assert!(text.contains("ROT Key    : DD"));
}
