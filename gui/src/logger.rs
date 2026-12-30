// SPDX-License-Identifier: AGPL-3.0-or-later

#![allow(dead_code)]

use std::collections::VecDeque;
use std::fs::OpenOptions;
use std::io::Write;
use std::path::Path;
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex, OnceLock};
use std::thread;

use chrono::Local;
use log::{Level, LevelFilter, Log, Metadata, Record};
use penumbra::DeviceLog;

use crate::models::{LogEntry, LogSeverity};

pub const DA_LOG_FILE: &str = "da.log";
const MAX_BUFFER_ENTRIES: usize = 2000;

struct LoggerHub {
    entries: Mutex<VecDeque<LogEntry>>,
    subscribers: Mutex<Vec<Sender<LogEntry>>>,
}

impl LoggerHub {
    fn new() -> Self {
        Self {
            entries: Mutex::new(VecDeque::with_capacity(256)),
            subscribers: Mutex::new(Vec::new()),
        }
    }

    fn push(&self, entry: LogEntry) {
        if let Ok(mut buf) = self.entries.lock() {
            if buf.len() >= MAX_BUFFER_ENTRIES {
                buf.pop_front();
            }
            buf.push_back(entry.clone());
        }

        if let Ok(mut subs) = self.subscribers.lock() {
            subs.retain(|tx| tx.send(entry.clone()).is_ok());
        }
    }

    fn subscribe(&self) -> (Vec<LogEntry>, Receiver<LogEntry>) {
        let (tx, rx) = mpsc::channel();
        let snapshot = self
            .entries
            .lock()
            .map(|buf| buf.iter().cloned().collect())
            .unwrap_or_default();
        if let Ok(mut subs) = self.subscribers.lock() {
            subs.push(tx);
        }
        (snapshot, rx)
    }

    fn clear(&self) {
        if let Ok(mut buf) = self.entries.lock() {
            buf.clear();
        }
    }
}

struct UiLogBridge {
    hub: Arc<LoggerHub>,
}

impl Log for UiLogBridge {
    fn enabled(&self, metadata: &Metadata<'_>) -> bool {
        if metadata.target().starts_with("nusb") {
            return false;
        }
        metadata.level() <= Level::Debug
    }

    fn log(&self, record: &Record<'_>) {
        if !self.enabled(record.metadata()) {
            return;
        }

        let severity = match record.level() {
            Level::Error => LogSeverity::Error,
            Level::Warn => LogSeverity::Warn,
            Level::Info => LogSeverity::Info,
            Level::Debug | Level::Trace => LogSeverity::Debug,
        };

        let entry = LogEntry {
            timestamp: Local::now().format("%H:%M:%S").to_string(),
            severity,
            source: "CORE",
            message: format!("{}", record.args()),
        };

        self.hub.push(entry);
    }

    fn flush(&self) {}
}

static GLOBAL_HUB: OnceLock<Arc<LoggerHub>> = OnceLock::new();

fn hub() -> Arc<LoggerHub> {
    GLOBAL_HUB.get_or_init(|| Arc::new(LoggerHub::new())).clone()
}

pub fn init_logger() {
    let hub_ref = hub();
    let bridge = Box::new(UiLogBridge { hub: hub_ref });
    if log::set_boxed_logger(bridge).is_ok() {
        log::set_max_level(LevelFilter::Debug);
    }
}

pub fn subscribe_logs() -> (Vec<LogEntry>, Receiver<LogEntry>) {
    hub().subscribe()
}

pub fn push_ui_log(severity: LogSeverity, source: &'static str, message: impl Into<String>) {
    let entry = LogEntry {
        timestamp: Local::now().format("%H:%M:%S").to_string(),
        severity,
        source,
        message: message.into(),
    };
    hub().push(entry);
}

pub fn clear_log_buffer() {
    hub().clear();
}

pub fn build_usb_da_logger(enabled: bool, path: &Path) -> Option<DeviceLog> {
    if !enabled {
        return None;
    }

    let file_tx = match OpenOptions::new().create(true).append(true).open(path) {
        Ok(mut file) => {
            let (tx, rx) = mpsc::sync_channel::<String>(256);
            thread::spawn(move || {
                while let Ok(chunk) = rx.recv() {
                    if file.write_all(chunk.as_bytes()).is_err() {
                        break;
                    }
                }
            });
            Some(tx)
        }
        Err(err) => {
            log::warn!("Failed to open {} for USB DA logging: {err}", path.display());
            None
        }
    };

    Some(DeviceLog::with_on_push(Box::new(move |raw| {
        if let Some(ref tx) = file_tx {
            let _ = tx.try_send(raw.to_string());
        }
        for line in raw.lines() {
            let trimmed = line.trim();
            if !trimmed.is_empty() {
                push_ui_log(LogSeverity::Debug, "DA", trimmed);
            }
        }
    })))
}

pub fn export_entries_to_file(path: &Path, entries: &[LogEntry]) -> std::io::Result<()> {
    let mut file = OpenOptions::new()
        .create(true)
        .write(true)
        .truncate(true)
        .open(path)?;
    for entry in entries {
        writeln!(file, "{}", entry.format_line())?;
    }
    Ok(())
}
