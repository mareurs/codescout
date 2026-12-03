//! Records a companion writes to say which agent a call belongs to.
//!
//! Some harness modes give the server no agent identity: the companion cannot
//! rewrite a call's arguments there (Claude Code in auto mode). It writes a small
//! file instead, under `per_user_state_dir()/codescout/`:
//!
//! - `agent_calls/<tool_use_id>` holds `<session_id>/<agent_id>`. Written before
//!   one subagent call, consumed by that call.
//! - `agent_links/<session_id>` holds the parent session id (OpenCode). Kept.
//!
//! The server keeps one record of its own there too:
//!
//! - `agent_roots/<principal>`, with `/` written as `.`, holds the project root a
//!   subagent activated, so a server restart does not send its unpinned calls to
//!   the default project. Kept for a week.
//!
//! A missing, unreadable or refused record is not an error: the caller is then
//! unidentified, as with no companion at all.

use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::Duration;

/// Directory of per-call records, under the codescout state directory.
const CALLS_DIR: &str = "agent_calls";
/// Directory of session-to-parent links, under the codescout state directory.
const LINKS_DIR: &str = "agent_links";
/// Directory of saved subagent roots, under the codescout state directory.
const ROOTS_DIR: &str = "agent_roots";
/// A saved root is one absolute path.
// cap-class: NOT_A_CAP — refuses a foreign record file whole; it truncates no returned content
const MAX_ROOT_BYTES: u64 = 4096;
/// Saved roots older than this are removed at server start. A session can outlive a day.
// cap-class: NOT_A_CAP — retention window for saved roots; it deletes bookkeeping files and no tool result reads it
const MAX_ROOT_AGE: Duration = Duration::from_secs(7 * 24 * 60 * 60);
/// A record is one or two ids. A larger file is not one of ours.
// cap-class: NOT_A_CAP — refuses a foreign record file whole; it truncates no returned content
const MAX_RECORD_BYTES: u64 = 512;
/// Longest key accepted as a file name.
// cap-class: NOT_A_CAP — validates a file-name key; it truncates no returned content
const MAX_KEY_BYTES: usize = 128;
/// Records older than this are removed at server start.
// cap-class: NOT_A_CAP — retention window for call records; it deletes bookkeeping files and no tool result reads it
const MAX_RECORD_AGE: Duration = Duration::from_secs(24 * 60 * 60);

/// Reader of the agent records. `dir` is the codescout state directory; `None`
/// means every lookup finds nothing.
#[derive(Debug, Clone)]
pub struct AgentRecords {
    dir: Option<PathBuf>,
}

impl AgentRecords {
    /// Creates the record directories, so a writer need not, and removes call and
    /// link records older than 24 h and saved roots older than a week.
    pub fn new(state_codescout_dir: Option<PathBuf>) -> Self {
        if let Some(dir) = state_codescout_dir.as_deref() {
            for (sub, max_age) in [
                (CALLS_DIR, MAX_RECORD_AGE),
                (LINKS_DIR, MAX_RECORD_AGE),
                (ROOTS_DIR, MAX_ROOT_AGE),
            ] {
                let sub = dir.join(sub);
                // Best-effort: with no directory there are no records to find.
                let _ = std::fs::create_dir_all(&sub);
                remove_old(&sub, max_age);
            }
        }
        Self {
            dir: state_codescout_dir,
        }
    }

    /// The `<session_id>/<agent_id>` recorded for this tool call, if any. The
    /// record is removed, so it names one call only.
    pub fn take_call(&self, tool_use_id: &str) -> Option<String> {
        let path = self.record_path(CALLS_DIR, tool_use_id)?;
        let record = read_record(&path, MAX_RECORD_BYTES);
        // A record that cannot be removed could name a second call, so it names none.
        std::fs::remove_file(&path).ok()?;
        record
    }

    /// The parent session id recorded for this session, if any. The record stays.
    pub fn parent_of(&self, session_id: &str) -> Option<String> {
        read_record(&self.record_path(LINKS_DIR, session_id)?, MAX_RECORD_BYTES)
    }

    /// Save `root` as the project of `principal`. Best-effort: the caller keeps it
    /// in memory either way.
    pub fn save_root(&self, principal: &str, root: &Path) {
        let (Some(path), Some(root)) = (self.root_path(principal), root.to_str()) else {
            return;
        };
        // Written beside, then renamed: a reader never sees half a path.
        let tmp = path.with_extension(format!("{}.tmp", std::process::id()));
        if let Err(e) = std::fs::write(&tmp, root).and_then(|()| std::fs::rename(&tmp, &path)) {
            tracing::debug!(error = %e, "agent root not saved");
        }
    }

    /// The project saved for `principal`, whether or not it still exists.
    pub fn saved_root(&self, principal: &str) -> Option<PathBuf> {
        let root = PathBuf::from(read_record(&self.root_path(principal)?, MAX_ROOT_BYTES)?);
        root.is_absolute().then_some(root)
    }

    /// The file of `principal`: `<session_id>` or `<session_id>/<agent_id>`, joined
    /// with `.`, which no id holds.
    fn root_path(&self, principal: &str) -> Option<PathBuf> {
        let ids: Vec<&str> = principal.split('/').collect();
        if ids.len() > 2 || !ids.iter().all(|id| is_safe_key(id)) {
            return None;
        }
        Some(self.dir.as_deref()?.join(ROOTS_DIR).join(ids.join(".")))
    }

    /// `<dir>/<sub>/<key>`, or `None` for a key that is not a safe file name.
    fn record_path(&self, sub: &str, key: &str) -> Option<PathBuf> {
        is_safe_key(key).then(|| self.dir.as_deref().map(|d| d.join(sub).join(key)))?
    }
}

/// Whether `key` can be a file name here.
fn is_safe_key(key: &str) -> bool {
    (1..=MAX_KEY_BYTES).contains(&key.len())
        && key
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

/// The trimmed text of a regular record file of at most `max_bytes`.
fn read_record(path: &Path, max_bytes: u64) -> Option<String> {
    // Checked before the open: opening a FIFO would block the call.
    if !std::fs::symlink_metadata(path).ok()?.is_file() {
        return None;
    }
    let mut text = String::new();
    std::fs::File::open(path)
        .ok()?
        .take(max_bytes + 1)
        .read_to_string(&mut text)
        .ok()?;
    if text.len() as u64 > max_bytes {
        return None;
    }
    let text = text.trim();
    (!text.is_empty()).then(|| text.to_string())
}

/// Removes the files in `dir` last written more than `max_age` ago.
fn remove_old(dir: &Path, max_age: Duration) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.filter_map(|e| e.ok()) {
        let age = entry
            .metadata()
            .and_then(|m| m.modified())
            .ok()
            .and_then(|t| t.elapsed().ok());
        if age.is_some_and(|age| age > max_age) {
            let _ = std::fs::remove_file(entry.path());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    fn write(state: &Path, sub: &str, name: &str, body: &str) -> PathBuf {
        let dir = state.join(sub);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join(name);
        std::fs::write(&path, body).unwrap();
        path
    }

    fn records(state: &Path) -> AgentRecords {
        AgentRecords::new(Some(state.to_path_buf()))
    }

    #[test]
    fn take_call_returns_the_record_once() {
        let state = tempfile::tempdir().unwrap();
        let records = records(state.path());
        let path = write(state.path(), "agent_calls", "toolu_1", "sess/agent-a\n");

        assert_eq!(records.take_call("toolu_other"), None);
        assert_eq!(
            records.take_call("toolu_1").as_deref(),
            Some("sess/agent-a")
        );
        assert!(!path.exists(), "a call record is consumed on read");
        assert_eq!(records.take_call("toolu_1"), None);
    }

    #[test]
    fn take_call_ignores_a_key_with_a_path_separator() {
        let state = tempfile::tempdir().unwrap();
        let records = records(state.path());
        // Each file exists where an unchecked join would find it.
        let outside = write(state.path(), ".", "secret", "sess/agent-a");
        let nested = write(state.path(), "agent_calls/sub", "id", "sess/agent-b");
        let long = "a".repeat(129);
        let too_long = write(state.path(), "agent_calls", &long, "sess/agent-c");

        assert_eq!(records.take_call("../secret"), None);
        assert_eq!(records.take_call("sub/id"), None);
        assert_eq!(records.take_call(&long), None);
        assert_eq!(records.take_call(""), None);
        assert_eq!(records.parent_of("../secret"), None);
        assert!(outside.exists() && nested.exists() && too_long.exists());

        // The longest and widest accepted key.
        let key = format!("A-_9{}", "a".repeat(124));
        write(state.path(), "agent_calls", &key, "sess/agent-d");
        assert_eq!(records.take_call(&key).as_deref(), Some("sess/agent-d"));
    }

    #[test]
    fn an_oversized_record_is_ignored() {
        let state = tempfile::tempdir().unwrap();
        let records = records(state.path());
        write(state.path(), "agent_calls", "at_limit", &"a".repeat(512));
        write(state.path(), "agent_calls", "over", &"a".repeat(513));
        write(state.path(), "agent_links", "over", &"a".repeat(513));

        assert_eq!(records.take_call("at_limit"), Some("a".repeat(512)));
        assert_eq!(records.take_call("over"), None);
        assert_eq!(records.parent_of("over"), None);
    }

    #[test]
    fn parent_of_keeps_the_record() {
        let state = tempfile::tempdir().unwrap();
        let records = records(state.path());
        write(state.path(), "agent_links", "ses_child", "ses_parent\n");

        assert_eq!(
            records.parent_of("ses_child").as_deref(),
            Some("ses_parent")
        );
        assert_eq!(
            records.parent_of("ses_child").as_deref(),
            Some("ses_parent")
        );
        assert_eq!(records.parent_of("ses_parent"), None);
    }

    #[test]
    fn new_removes_records_older_than_a_day() {
        let state = tempfile::tempdir().unwrap();
        let age = |path: &Path, hours: u64| {
            let then = std::time::SystemTime::now() - Duration::from_secs(hours * 60 * 60);
            filetime::set_file_mtime(path, filetime::FileTime::from_system_time(then)).unwrap();
        };
        let old_call = write(state.path(), "agent_calls", "old", "s/a");
        let old_link = write(state.path(), "agent_links", "old", "p");
        let new_call = write(state.path(), "agent_calls", "new", "s/a");
        let new_link = write(state.path(), "agent_links", "new", "p");
        age(&old_call, 25);
        age(&old_link, 25);
        age(&new_call, 23);
        age(&new_link, 23);

        records(state.path());

        assert!(!old_call.exists() && !old_link.exists());
        assert!(new_call.exists() && new_link.exists());
    }

    #[test]
    fn a_saved_root_is_kept_for_a_week() {
        let state = tempfile::tempdir().unwrap();
        let age = |name: &str, days: u64| {
            let then = std::time::SystemTime::now() - Duration::from_secs(days * 24 * 60 * 60);
            let path = state.path().join("agent_roots").join(name);
            filetime::set_file_mtime(path, filetime::FileTime::from_system_time(then)).unwrap();
        };
        records(state.path()).save_root("sess/old", Path::new("/old"));
        records(state.path()).save_root("sess/new", Path::new("/new"));
        age("sess.old", 8);
        age("sess.new", 6);

        let after = records(state.path());

        assert_eq!(after.saved_root("sess/old"), None);
        assert_eq!(after.saved_root("sess/new"), Some(PathBuf::from("/new")));
    }

    #[test]
    fn no_directory_finds_nothing() {
        let records = AgentRecords::new(None);
        assert_eq!(records.take_call("toolu_1"), None);
        assert_eq!(records.parent_of("ses_1"), None);
    }
}
