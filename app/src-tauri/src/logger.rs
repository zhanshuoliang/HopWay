//! Size-bounded persistent JSONL ring logger (`<app_data_dir>/logs/hopway.log`).
//!
//! Automatically caps disk usage at 1 MB (trimming oldest lines down to ~512 KB whenever
//! the threshold is exceeded) and keeps the latest 600 entries in memory for instant UI viewing
//! across restarts. Never writes proxy credentials or subscription secrets.
use serde::{Deserialize, Serialize};
use std::{
    collections::VecDeque,
    fs::{self, OpenOptions},
    io::Write,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::{
        atomic::{AtomicU64, Ordering},
        Arc, Mutex,
    },
    time::{SystemTime, UNIX_EPOCH},
};

pub const MAX_LOG_FILE_BYTES: u64 = 1024 * 1024; // 1 MB hard cap
const TRIM_TO_BYTES: usize = 512 * 1024;         // trim oldest lines down to 512 KB
const MAX_MEMORY_ENTRIES: usize = 600;

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LogEntry {
    pub id: u64,
    pub timestamp: u64,
    /// `"ok"` | `"info"` | `"warn"` | `"err"`
    pub level: String,
    /// `"core"` | `"cage"` | `"proxy"` | `"firewall"` | `"sub"` | `"system"`
    pub category: String,
    pub message: String,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LogsSnapshot {
    pub entries: Vec<LogEntry>,
    pub file_path: String,
    pub file_bytes: u64,
    pub max_bytes: u64,
}

pub struct PersistentLogger {
    file_path: PathBuf,
    entries: Mutex<VecDeque<LogEntry>>,
    file_lock: Mutex<()>,
    next_id: AtomicU64,
}

fn now_unix() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

pub fn infer_category(message: &str) -> &'static str {
    if message.contains("防火墙") || message.contains("Net Cage") || message.contains("AI Cage") || message.contains("启动 ") || message.contains("关闭 ") {
        "cage"
    } else if message.contains("Mihomo") || message.contains("内核") || message.contains("MRS") || message.contains("TUN") {
        "core"
    } else if message.contains("订阅") {
        "sub"
    } else if message.contains("中转") || message.contains("出口") || message.contains("测速") || message.contains("系统代理") || message.contains("熔断") {
        "proxy"
    } else {
        "system"
    }
}

impl PersistentLogger {
    pub fn open(app_data_dir: &Path) -> Arc<Self> {
        let log_dir = app_data_dir.join("logs");
        let _ = fs::create_dir_all(&log_dir);
        let file_path = log_dir.join("hopway.log");

        let mut loaded = VecDeque::with_capacity(MAX_MEMORY_ENTRIES);
        let mut max_id = 0u64;
        if let Ok(content) = fs::read_to_string(&file_path) {
            for line in content.lines() {
                let trimmed = line.trim();
                if trimmed.is_empty() {
                    continue;
                }
                if let Ok(entry) = serde_json::from_str::<LogEntry>(trimmed) {
                    if entry.id > max_id {
                        max_id = entry.id;
                    }
                    loaded.push_front(entry);
                    while loaded.len() > MAX_MEMORY_ENTRIES {
                        loaded.pop_back();
                    }
                }
            }
        }

        Arc::new(Self {
            file_path,
            entries: Mutex::new(loaded),
            file_lock: Mutex::new(()),
            next_id: AtomicU64::new(max_id + 1),
        })
    }

    pub fn append(&self, level: &str, category: Option<&str>, message: impl Into<String>) -> LogEntry {
        let msg = message.into();
        let cat = category.unwrap_or_else(|| infer_category(&msg)).to_owned();
        let entry = LogEntry {
            id: self.next_id.fetch_add(1, Ordering::Relaxed),
            timestamp: now_unix(),
            level: level.to_owned(),
            category: cat,
            message: msg,
        };

        {
            let mut g = self.entries.lock().unwrap();
            g.push_front(entry.clone());
            while g.len() > MAX_MEMORY_ENTRIES {
                g.pop_back();
            }
        }

        if let Ok(line) = serde_json::to_string(&entry) {
            let _guard = self.file_lock.lock().unwrap();
            if let Some(parent) = self.file_path.parent() {
                let _ = fs::create_dir_all(parent);
            }
            if let Ok(mut f) = OpenOptions::new().create(true).append(true).open(&self.file_path) {
                let _ = writeln!(f, "{line}");
            }
            self.enforce_size_limit_locked();
        }

        entry
    }

    fn enforce_size_limit_locked(&self) {
        let Ok(meta) = fs::metadata(&self.file_path) else { return };
        if meta.len() <= MAX_LOG_FILE_BYTES {
            return;
        }
        let Ok(bytes) = fs::read(&self.file_path) else { return };
        if bytes.len() <= TRIM_TO_BYTES {
            return;
        }
        let start_search = bytes.len().saturating_sub(TRIM_TO_BYTES);
        let cut_pos = bytes[start_search..]
            .iter()
            .position(|b| *b == b'\n')
            .map(|offset| start_search + offset + 1)
            .unwrap_or(start_search);
        let kept = &bytes[cut_pos.min(bytes.len())..];
        let tmp = self.file_path.with_extension("log.tmp");
        if fs::write(&tmp, kept).is_ok() {
            let _ = fs::rename(&tmp, &self.file_path);
        }
    }

    pub fn snapshot(&self) -> LogsSnapshot {
        let entries = self.entries.lock().unwrap().iter().cloned().collect();
        let file_bytes = fs::metadata(&self.file_path).map(|m| m.len()).unwrap_or(0);
        LogsSnapshot {
            entries,
            file_path: self.file_path.to_string_lossy().into_owned(),
            file_bytes,
            max_bytes: MAX_LOG_FILE_BYTES,
        }
    }

    pub fn clear(&self) -> Result<(), String> {
        {
            let mut g = self.entries.lock().unwrap();
            g.clear();
        }
        let _guard = self.file_lock.lock().unwrap();
        if self.file_path.exists() {
            fs::write(&self.file_path, b"").map_err(|_| "清空日志文件失败")?;
        }
        Ok(())
    }

    pub fn open_folder(&self) -> Result<(), String> {
        let dir = self.file_path.parent().ok_or("找不到日志目录")?;
        let _ = fs::create_dir_all(dir);
        #[cfg(windows)]
        {
            Command::new("explorer")
                .arg(dir)
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()
                .map_err(|_| "无法打开日志目录")?;
        }
        #[cfg(target_os = "macos")]
        {
            Command::new("/usr/bin/open")
                .arg(dir)
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()
                .map_err(|_| "无法打开日志目录")?;
        }
        #[cfg(target_os = "android")]
        {
            let _ = dir;
            return Err("安卓端请直接在当前日志页查看或复制日志".into());
        }
        #[cfg(not(target_os = "android"))]
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn persists_logs_across_restarts_and_enforces_1mb_cap() {
        let tmp = tempfile::tempdir().unwrap();
        {
            let logger = PersistentLogger::open(tmp.path());
            logger.append("ok", Some("core"), "boot ok");
            logger.append("warn", Some("cage"), "firewall check");
            assert_eq!(logger.snapshot().entries.len(), 2);
        }
        // Reload from disk
        let reloaded = PersistentLogger::open(tmp.path());
        let snap = reloaded.snapshot();
        assert_eq!(snap.entries.len(), 2);
        assert_eq!(snap.entries[0].message, "firewall check");
        assert_eq!(snap.entries[1].message, "boot ok");

        // Write > 1 MB and verify automatic trim keeps file <= MAX_LOG_FILE_BYTES
        let big = "x".repeat(4096);
        for _ in 0..300 {
            reloaded.append("info", Some("system"), &big);
        }
        let after = reloaded.snapshot();
        assert!(after.file_bytes <= MAX_LOG_FILE_BYTES);
        assert!(after.file_bytes > 0);
    }
}
