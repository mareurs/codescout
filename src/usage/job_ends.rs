//! The exit of a background `run_command` job, carried from the supervisor that sees it to the
//! `usage.db` row of the call that started it.
//!
//! A background call returns the `@bg_N` handle at once, so its row is written before the job
//! ends and cannot hold the exit (FR-2). The supervisor task sees the end later. Two writers
//! meet here, and either may come first: a job such as `exit 7` ends in milliseconds, before the
//! recorder has inserted the row. So neither writer updates a row on its own. Each leaves what
//! it knows under the job's key, in one map under one lock, and the writer that comes second
//! applies the update. Nothing is lost whichever order they take.
//!
//! The key is the job record path that the start result names under `record`. A start whose
//! record could not be written has no key, and its row stays without an exit, like a call that
//! never reached the recorder.
//!
//! The map lives in memory only. A job that ends after the server stopped is not recorded, and a
//! row whose job never ends keeps `command_exit` NULL, which reads as "not recorded", never
//! "passed". Both sides are capped, so a key that never meets its partner (a recorder that failed
//! to write the row, a job with no exit code) cannot grow the map without bound.

use std::collections::{HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, Mutex};

/// The most keys held at once. The oldest key is dropped first.
// cap-class: NOT_A_CAP — bounds the memory of the map that pairs a job's end with its usage row; a key dropped at the cap leaves that row's `command_exit` NULL, which reads as "not recorded", so no result is shortened and nothing is presented as complete
pub(crate) const JOB_END_CAP: usize = 256;

#[derive(Debug, PartialEq, Eq)]
enum Slot {
    /// The row exists: the database root and the row id, waiting for the end.
    Row { db_root: PathBuf, id: i64 },
    /// The job ended first. `None` is a job with no exit code (killed by a signal).
    Ended(Option<i64>),
}

/// What the writer that comes second must write: the exit `code` into row `id` of the database
/// under `db_root`.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Apply {
    pub(crate) db_root: PathBuf,
    pub(crate) id: i64,
    pub(crate) code: i64,
}

#[derive(Debug, Default)]
pub(crate) struct JobEnds {
    slots: HashMap<String, Slot>,
    order: VecDeque<String>,
}

impl JobEnds {
    fn put(&mut self, key: &str, slot: Slot) {
        if self.slots.insert(key.to_string(), slot).is_none() {
            self.order.push_back(key.to_string());
        }
        while self.order.len() > JOB_END_CAP {
            if let Some(oldest) = self.order.pop_front() {
                self.slots.remove(&oldest);
            }
        }
    }

    fn take(&mut self, key: &str) -> Option<Slot> {
        let slot = self.slots.remove(key)?;
        self.order.retain(|k| k != key);
        Some(slot)
    }

    /// The recorder wrote the row `id` of the job `key`. When the end is already known, the exit
    /// to write is returned; otherwise the row waits for the end.
    pub(crate) fn register_row(&mut self, key: &str, db_root: &Path, id: i64) -> Option<Apply> {
        match self.take(key) {
            Some(Slot::Ended(code)) => code.map(|code| Apply {
                db_root: db_root.to_path_buf(),
                id,
                code,
            }),
            // A second row for one key (cannot happen: a key names one job) replaces the first.
            Some(Slot::Row { .. }) | None => {
                self.put(
                    key,
                    Slot::Row {
                        db_root: db_root.to_path_buf(),
                        id,
                    },
                );
                None
            }
        }
    }

    /// The supervisor saw the job `key` end with `code` (`None`: no exit code). When the row is
    /// already written, the exit to write is returned; otherwise the end waits for the row.
    pub(crate) fn publish_end(&mut self, key: &str, code: Option<i64>) -> Option<Apply> {
        match self.take(key) {
            Some(Slot::Row { db_root, id }) => code.map(|code| Apply { db_root, id, code }),
            Some(Slot::Ended(_)) | None => {
                self.put(key, Slot::Ended(code));
                None
            }
        }
    }
}

static JOB_ENDS: LazyLock<Mutex<JobEnds>> = LazyLock::new(|| Mutex::new(JobEnds::default()));

fn with_registry<T>(f: impl FnOnce(&mut JobEnds) -> T) -> T {
    // A poisoned lock still holds a consistent map: every method leaves it whole before it returns.
    let mut guard = JOB_ENDS.lock().unwrap_or_else(|p| p.into_inner());
    f(&mut guard)
}

/// The recorder wrote row `id` for job `key` into the database under `db_root`: apply the exit
/// at once when the job has already ended.
pub(crate) fn row_written(conn: &rusqlite::Connection, key: &str, db_root: &Path, id: i64) {
    if let Some(apply) = with_registry(|r| r.register_row(key, db_root, id)) {
        if let Err(e) = write_exit(conn, &apply) {
            tracing::warn!("could not record the exit of background job {key}: {e}");
        }
    }
}

/// The supervisor saw job `key` end: apply the exit at once when its row is already written.
/// Opens the database as the door does, never creating it, so a project without a `usage.db`
/// gets none.
pub(crate) fn job_ended(key: &str, code: Option<i64>) {
    let Some(apply) = with_registry(|r| r.publish_end(key, code)) else {
        return;
    };
    let result = super::db::open_db_door(&apply.db_root).and_then(|conn| write_exit(&conn, &apply));
    if let Err(e) = result {
        tracing::warn!("could not record the exit of background job {key}: {e}");
    }
}

/// Write the exit into the row. Only a row with no exit takes it: a value already there is a
/// fact of its own and stays.
fn write_exit(conn: &rusqlite::Connection, apply: &Apply) -> anyhow::Result<()> {
    conn.execute(
        "UPDATE tool_calls SET command_exit = ?1 WHERE id = ?2 AND command_exit IS NULL",
        rusqlite::params![apply.code, apply.id],
    )?;
    Ok(())
}

/// Forget a key. Test-only: the registry is process-wide, and a test must not leave a key for
/// another test that reuses it.
#[cfg(test)]
pub(crate) fn forget(key: &str) -> Option<bool> {
    with_registry(|r| r.take(key).map(|s| matches!(s, Slot::Ended(_))))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn apply(root: &str, id: i64, code: i64) -> Option<Apply> {
        Some(Apply {
            db_root: PathBuf::from(root),
            id,
            code,
        })
    }

    /// The job ends before the recorder has written its row: the end waits, and the row's
    /// arrival is what applies it.
    #[test]
    fn an_end_that_comes_first_is_applied_when_the_row_arrives() {
        let mut r = JobEnds::default();
        assert_eq!(r.publish_end("job", Some(7)), None);
        assert_eq!(r.register_row("job", Path::new("/p"), 5), apply("/p", 5, 7));
        // Applied once: the key is gone.
        assert_eq!(r.register_row("job", Path::new("/p"), 6), None);
    }

    /// The row is written first: the row waits, and the end's arrival applies it.
    #[test]
    fn a_row_that_comes_first_is_applied_when_the_end_arrives() {
        let mut r = JobEnds::default();
        assert_eq!(r.register_row("job", Path::new("/p"), 5), None);
        assert_eq!(r.publish_end("job", Some(0)), apply("/p", 5, 0));
        assert_eq!(r.publish_end("job", Some(0)), None);
    }

    /// A job killed by a signal has no exit code: nothing is written, in either order, and
    /// nothing is left waiting.
    #[test]
    fn a_job_without_an_exit_code_writes_nothing_in_either_order() {
        let mut r = JobEnds::default();
        assert_eq!(r.publish_end("a", None), None);
        assert_eq!(r.register_row("a", Path::new("/p"), 1), None);
        assert!(r.slots.is_empty() && r.order.is_empty());

        assert_eq!(r.register_row("b", Path::new("/p"), 2), None);
        assert_eq!(r.publish_end("b", None), None);
        assert!(r.slots.is_empty() && r.order.is_empty());
    }

    /// Two jobs never meet each other's partner.
    #[test]
    fn keys_do_not_cross() {
        let mut r = JobEnds::default();
        assert_eq!(r.publish_end("one", Some(1)), None);
        assert_eq!(r.register_row("two", Path::new("/p"), 9), None);
        assert_eq!(r.register_row("one", Path::new("/p"), 3), apply("/p", 3, 1));
        assert_eq!(r.publish_end("two", Some(2)), apply("/p", 9, 2));
    }

    /// A key that never meets its partner is dropped, oldest first, at the cap.
    #[test]
    fn the_map_forgets_its_oldest_key_past_the_cap() {
        let mut r = JobEnds::default();
        for i in 0..=JOB_END_CAP {
            assert_eq!(r.publish_end(&format!("k{i}"), Some(1)), None);
        }
        assert_eq!(r.slots.len(), JOB_END_CAP);
        // `k1` is still there; `k0` is gone, so its row finds no end. `k1` is asked first because
        // a row that finds no end waits under its key, which may itself push the oldest key out.
        assert_eq!(r.register_row("k1", Path::new("/p"), 2), apply("/p", 2, 1));
        assert_eq!(r.register_row("k0", Path::new("/p"), 1), None);
    }

    /// The write fills a row that has no exit and leaves one that has.
    #[test]
    fn the_exit_is_written_only_into_a_row_that_has_none() {
        let dir = tempfile::TempDir::new().unwrap();
        let conn = super::super::db::open_db(dir.path()).unwrap();
        for (name, exit) in [("empty", None), ("set", Some(0))] {
            conn.execute(
                "INSERT INTO tool_calls (tool_name, latency_ms, outcome, command_exit) \
                 VALUES (?1, 1, 'success', ?2)",
                rusqlite::params![name, exit],
            )
            .unwrap();
        }
        for id in [1, 2] {
            let a = Apply {
                db_root: dir.path().to_path_buf(),
                id,
                code: 7,
            };
            write_exit(&conn, &a).unwrap();
        }
        let got: Vec<Option<i64>> = conn
            .prepare("SELECT command_exit FROM tool_calls ORDER BY id")
            .unwrap()
            .query_map([], |r| r.get(0))
            .unwrap()
            .collect::<rusqlite::Result<_>>()
            .unwrap();
        assert_eq!(got, vec![Some(7), Some(0)]);
    }
}
