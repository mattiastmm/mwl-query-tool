use std::collections::VecDeque;
use std::sync::{Mutex, OnceLock};

use chrono::Local;
use log::{Level, LevelFilter, Log, Metadata, Record};

const MAX_LOG_ENTRIES: usize = 2_000;
const MAX_LOG_MESSAGE_CHARS: usize = 1_024;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LogCategory {
    Dicom,
    Info,
    Warn,
    Error,
}

#[derive(Debug, Clone)]
pub struct LogEntry {
    pub timestamp: String,
    pub category: LogCategory,
    pub source: String,
    pub message: String,
}

impl LogEntry {
    pub fn format_line(&self) -> String {
        let tag = match self.category {
            LogCategory::Dicom => "DICOM",
            LogCategory::Info => "INFO ",
            LogCategory::Warn => "WARN ",
            LogCategory::Error => "ERROR",
        };
        if self.source.is_empty() {
            format!("[{}] [{}] {}", self.timestamp, tag, self.message)
        } else {
            format!(
                "[{}] [{}] ({}) {}",
                self.timestamp, tag, self.source, self.message
            )
        }
    }
}

static STORE: OnceLock<Mutex<VecDeque<LogEntry>>> = OnceLock::new();
static LOGGER: AppLogger = AppLogger;

fn store() -> &'static Mutex<VecDeque<LogEntry>> {
    STORE.get_or_init(|| Mutex::new(VecDeque::with_capacity(256)))
}

struct AppLogger;

impl Log for AppLogger {
    fn enabled(&self, metadata: &Metadata) -> bool {
        let target = metadata.target();
        let is_ours = target == "dicom" || target.starts_with(env!("CARGO_PKG_NAME"));

        if is_ours {
            metadata.level() <= Level::Info
        } else {
            metadata.level() <= Level::Warn
        }
    }

    fn log(&self, record: &Record) {
        if !self.enabled(record.metadata()) {
            return;
        }

        let target = record.target();
        let category = match record.level() {
            Level::Error => LogCategory::Error,
            Level::Warn => LogCategory::Warn,
            _ if target == "dicom" => LogCategory::Dicom,
            _ => LogCategory::Info,
        };

        let source = if target == "dicom" || target.starts_with(env!("CARGO_PKG_NAME")) {
            String::new()
        } else {
            target.to_string()
        };

        push_entry(category, source, record.args().to_string(), false);
    }

    fn flush(&self) {}
}

fn truncate_message(message: String) -> String {
    if message.chars().count() <= MAX_LOG_MESSAGE_CHARS {
        return message;
    }
    let mut out: String = message.chars().take(MAX_LOG_MESSAGE_CHARS).collect();
    out.push_str("... [truncated]");
    out
}

fn push_entry(category: LogCategory, source: String, message: String, non_blocking: bool) {
    let entry = LogEntry {
        timestamp: Local::now().format("%H:%M:%S%.3f").to_string(),
        category,
        source,
        message: truncate_message(message),
    };

    let guard = if non_blocking {
        store().try_lock().ok()
    } else {
        store().lock().ok()
    };

    if let Some(mut buf) = guard {
        if buf.len() >= MAX_LOG_ENTRIES {
            buf.pop_front();
        }
        buf.push_back(entry);
    }
}

/// Initializes the global logger and installs a deadlock-safe panic hook.
pub fn init() {
    let _ = store();
    if log::set_logger(&LOGGER).is_ok() {
        log::set_max_level(LevelFilter::Info);
    }

    let prev_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |panic_info| {
        push_entry(
            LogCategory::Error,
            "panic".to_string(),
            panic_info.to_string(),
            true,
        );
        prev_hook(panic_info);
    }));
}

pub fn len() -> usize {
    store().lock().map(|buf| buf.len()).unwrap_or(0)
}

pub fn entries() -> Vec<LogEntry> {
    store()
        .lock()
        .map(|buf| buf.iter().cloned().collect())
        .unwrap_or_default()
}

pub fn clear() {
    if let Ok(mut buf) = store().lock() {
        buf.clear();
    }
}