//! Persistent, bounded alert journal for continuous autonomous system watching.
//!
//! Decouples deterministic observation from any optional AI explainer:
//! - In-memory pending queue is strictly bounded so an unresponsive/unloaded model can never
//!   cause unbounded memory growth.
//! - Critical alerts (`severity >= 2`) are appended to a size-capped rotating JSONL journal so
//!   events survive LLM crashes, unloads, and shell restarts.

use serde::{Deserialize, Serialize};
use std::collections::{HashMap, VecDeque};
use std::fs::{self, OpenOptions};
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};

pub const DEFAULT_MAX_PENDING: usize = 128;
pub const DEFAULT_MAX_JOURNAL_BYTES: u64 = 512 * 1024;
pub const DEFAULT_DEDUPE_COOLDOWN_SECS: i64 = 60;

/// Single persisted watcher alert ready for UI display or optional downstream AI explanation.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AlertEntry {
    pub seq: u64,
    pub timestamp_unix: i64,
    pub severity: u8,
    pub process_name: String,
    pub badge: String,
    pub reason: String,
}

/// Bounded in-memory alert queue backed by a size-capped, rotating JSONL file.
#[derive(Debug)]
pub struct AlertJournal {
    path: Option<PathBuf>,
    max_pending: usize,
    max_file_bytes: u64,
    next_seq: u64,
    dropped_count: u64,
    pending: VecDeque<AlertEntry>,
    last_seen: HashMap<(String, String), i64>,
}

impl AlertJournal {
    pub fn new(path: Option<PathBuf>, max_pending: usize, max_file_bytes: u64) -> Self {
        let mut next_seq = 1;
        if let Some(p) = path.as_deref()
            && let Some(last) = read_tail_entries(p, 1).into_iter().last()
        {
            next_seq = last.seq.saturating_add(1);
        }
        Self {
            path,
            max_pending: max_pending.max(1),
            max_file_bytes: max_file_bytes.max(1024),
            next_seq,
            dropped_count: 0,
            pending: VecDeque::new(),
            last_seen: HashMap::new(),
        }
    }

    pub fn persistent(path: PathBuf) -> Self {
        Self::new(Some(path), DEFAULT_MAX_PENDING, DEFAULT_MAX_JOURNAL_BYTES)
    }

    pub fn in_memory(max_pending: usize) -> Self {
        Self::new(None, max_pending, DEFAULT_MAX_JOURNAL_BYTES)
    }

    pub fn pending_len(&self) -> usize {
        self.pending.len()
    }

    pub fn dropped_count(&self) -> u64 {
        self.dropped_count
    }

    /// Records an alert if its `(process_name, badge)` key has not fired within `cooldown_secs`.
    pub fn record_deduped(
        &mut self,
        timestamp_unix: i64,
        severity: u8,
        process_name: String,
        badge: String,
        reason: String,
        cooldown_secs: i64,
    ) -> Option<AlertEntry> {
        let key = (process_name.clone(), badge.clone());
        if let Some(&prev_ts) = self.last_seen.get(&key)
            && timestamp_unix.saturating_sub(prev_ts) < cooldown_secs
        {
            return None;
        }
        self.last_seen.insert(key, timestamp_unix);
        // Bound dedupe cache so churned process names cannot leak memory.
        if self.last_seen.len() > 512 {
            self.last_seen
                .retain(|_, &mut ts| timestamp_unix.saturating_sub(ts) < cooldown_secs.max(1));
        }

        let entry = AlertEntry {
            seq: self.next_seq,
            timestamp_unix,
            severity,
            process_name,
            badge,
            reason,
        };
        self.next_seq = self.next_seq.saturating_add(1);

        if self.pending.len() >= self.max_pending {
            let _ = self.pending.pop_front();
            self.dropped_count = self.dropped_count.saturating_add(1);
        }
        self.pending.push_back(entry.clone());

        if let Some(path) = self.path.clone() {
            let _ = self.append_to_disk(&path, &entry);
        }

        Some(entry)
    }

    /// Drains up to `max` oldest pending alerts for an optional downstream explainer module.
    pub fn drain_pending(&mut self, max: usize) -> Vec<AlertEntry> {
        let take = max.min(self.pending.len());
        self.pending.drain(..take).collect()
    }

    /// Reads up to `limit` most recent persisted entries (used after restarts/outages).
    pub fn recent_persisted(&self, limit: usize) -> Vec<AlertEntry> {
        match self.path.as_deref() {
            Some(p) => read_tail_entries(p, limit),
            None => self.pending.iter().rev().take(limit).cloned().rev().collect(),
        }
    }

    fn append_to_disk(&self, path: &Path, entry: &AlertEntry) -> std::io::Result<()> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let line = serde_json::to_string(entry)
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
        let line_bytes = line.len() as u64 + 1;

        if let Ok(meta) = fs::metadata(path)
            && meta.len().saturating_add(line_bytes) > self.max_file_bytes
        {
            let backup = rotated_path(path);
            let _ = fs::remove_file(&backup);
            let _ = fs::rename(path, &backup);
        }

        let mut file = OpenOptions::new().create(true).append(true).open(path)?;
        file.write_all(line.as_bytes())?;
        file.write_all(b"\n")?;
        Ok(())
    }
}

fn rotated_path(path: &Path) -> PathBuf {
    let mut os = path.as_os_str().to_os_string();
    os.push(".1");
    PathBuf::from(os)
}

fn read_tail_entries(path: &Path, limit: usize) -> Vec<AlertEntry> {
    if limit == 0 {
        return Vec::new();
    }
    let Ok(file) = fs::File::open(path) else {
        return Vec::new();
    };
    let mut ring: VecDeque<AlertEntry> = VecDeque::with_capacity(limit);
    for line in BufReader::new(file).lines().map_while(Result::ok) {
        if let Ok(entry) = serde_json::from_str::<AlertEntry>(&line) {
            if ring.len() >= limit {
                let _ = ring.pop_front();
            }
            ring.push_back(entry);
        }
    }
    ring.into_iter().collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn temp_journal_path(tag: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos());
        std::env::temp_dir().join(format!(
            "redemption-journal-{tag}-{}-{nanos}.jsonl",
            std::process::id()
        ))
    }

    #[test]
    fn bounded_queue_drops_oldest_and_persists_across_restart() {
        let path = temp_journal_path("persist");
        let _ = fs::remove_file(&path);
        let _ = fs::remove_file(rotated_path(&path));

        let mut j = AlertJournal::new(Some(path.clone()), 2, 64 * 1024);
        assert!(
            j.record_deduped(100, 3, "a.exe".into(), "SPIKE".into(), "CPU surge".into(), 60)
                .is_some()
        );
        assert!(
            j.record_deduped(101, 3, "b.exe".into(), "LEAK?".into(), "RAM climb".into(), 60)
                .is_some()
        );
        assert!(
            j.record_deduped(102, 3, "c.exe".into(), "TEMP".into(), "Path check".into(), 60)
                .is_some()
        );
        assert_eq!(j.pending_len(), 2);
        assert_eq!(j.dropped_count(), 1);
        let drained = j.drain_pending(10);
        assert_eq!(drained.len(), 2);
        assert_eq!(drained[0].process_name, "b.exe");
        assert_eq!(drained[1].process_name, "c.exe");
        assert_eq!(j.pending_len(), 0);

        let reopened = AlertJournal::new(Some(path.clone()), 4, 64 * 1024);
        let recent = reopened.recent_persisted(3);
        assert_eq!(recent.len(), 3);
        assert_eq!(recent[2].seq, 3);
        assert_eq!(recent[0].process_name, "a.exe");

        let _ = fs::remove_file(&path);
        let _ = fs::remove_file(rotated_path(&path));
    }

    #[test]
    fn rotates_journal_when_size_limit_exceeded() {
        let path = temp_journal_path("rotate");
        let _ = fs::remove_file(&path);
        let _ = fs::remove_file(rotated_path(&path));

        let mut j = AlertJournal::new(Some(path.clone()), 16, 1024);
        for i in 0..20 {
            let name = format!("proc_{i}.exe");
            let reason = format!("sustained anomaly event payload number {i}");
            let _ = j.record_deduped(1000 + i, 3, name, "SPIKE".into(), reason, 0);
        }
        assert!(rotated_path(&path).exists());
        assert!(path.exists());

        let _ = fs::remove_file(&path);
        let _ = fs::remove_file(rotated_path(&path));
    }

    #[test]
    fn dedupes_repeated_alert_within_cooldown() {
        let mut j = AlertJournal::in_memory(8);
        let first = j.record_deduped(200, 2, "x.exe".into(), "SPIKE".into(), "r1".into(), 60);
        let dup = j.record_deduped(230, 2, "x.exe".into(), "SPIKE".into(), "r2".into(), 60);
        let after = j.record_deduped(261, 2, "x.exe".into(), "SPIKE".into(), "r3".into(), 60);
        assert!(first.is_some());
        assert!(dup.is_none());
        assert!(after.is_some());
        assert_eq!(j.pending_len(), 2);
    }
}
