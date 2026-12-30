//! The switch of a SQLite file to WAL mode, shared by every opener of a codescout SQLite file.

use rusqlite::Connection;
use std::time::{Duration, Instant};

/// Put the connection's database in WAL mode, retrying a busy switch for up to `budget`.
///
/// The `journal_mode = WAL` switch of a file that is not WAL yet (a fresh file) takes a lock the
/// busy handler does not wait on, so openers that start together fail with "database is locked".
/// An already-WAL file needs no switch. Pass the connection's own busy timeout as `budget`, so a
/// short timeout stays short. Every opener of a file that may be fresh goes through here.
pub(crate) fn switch_to_wal(conn: &Connection, budget: Duration) -> rusqlite::Result<()> {
    let is_wal = |conn: &Connection| {
        conn.pragma_query_value(None, "journal_mode", |r| r.get::<_, String>(0))
            .map(|m| m.eq_ignore_ascii_case("wal"))
    };
    let deadline = Instant::now() + budget;
    loop {
        if is_wal(conn).unwrap_or(false) {
            return Ok(());
        }
        match conn.query_row("PRAGMA journal_mode = WAL", [], |_| Ok(())) {
            Ok(()) => return Ok(()),
            Err(rusqlite::Error::SqliteFailure(e, _))
                if matches!(
                    e.code,
                    rusqlite::ErrorCode::DatabaseBusy | rusqlite::ErrorCode::DatabaseLocked
                ) && Instant::now() < deadline =>
            {
                std::thread::sleep(Duration::from_millis(20));
            }
            Err(e) => return Err(e),
        }
    }
}

#[cfg(test)]
pub(crate) mod test_support {
    use std::path::Path;
    use std::sync::Barrier;
    use std::time::Duration;

    /// The busy timeout for a test that many openers of one file must all succeed. An open that does
    /// not wait fails at once, whatever the timeout. With the 5 s of production, one holder of the
    /// lock that a loaded machine stalls for 5 s fails all the others. An opener that others pass
    /// over for 5 to 60 s goes unseen here.
    /// docs/boxes/quality/bugs/2026-12-30-three-simultaneous-open-tests-of-the-derived-index-fail-with.md
    pub(crate) const PATIENT: Duration = Duration::from_secs(60);

    /// Release 8 threads at once onto each of 60 files that do not exist yet, every thread calling
    /// `open(path)`, and fail if any open fails. `open` waits for [`PATIENT`]. The
    /// `journal_mode = WAL` switch of a fresh file takes a lock the busy handler does not wait on,
    /// so an opener that switches unguarded fails with "database is locked" in a few of the 480
    /// opens.
    /// docs/boxes/quality/bugs/2026-11-23-two-codescout-cli-processes-that-start-together-can-fail.md
    pub(crate) fn assert_simultaneous_fresh_opens<E: std::fmt::Display + Send>(
        what: &str,
        open: impl Fn(&Path) -> Result<(), E> + Sync,
    ) {
        let dir = tempfile::tempdir().unwrap();
        let (rounds, openers) = (60, 8);
        let mut failures = Vec::new();
        for round in 0..rounds {
            let path = dir.path().join(format!("fresh-{round}")).join("file.db");
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            let barrier = Barrier::new(openers);
            let results: Vec<Result<(), E>> = std::thread::scope(|s| {
                let handles: Vec<_> = (0..openers)
                    .map(|_| {
                        s.spawn(|| {
                            barrier.wait();
                            open(&path)
                        })
                    })
                    .collect();
                handles.into_iter().map(|h| h.join().unwrap()).collect()
            });
            for r in results {
                if let Err(e) = r {
                    failures.push(format!("round {round}: {e}"));
                }
            }
            // One failed round tells: the rest could wait out the timeout 59 times more.
            if !failures.is_empty() {
                break;
            }
        }
        assert!(
            failures.is_empty(),
            "{what}: {} of {openers} opens failed in one round; first: {:?}",
            failures.len(),
            failures.first()
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sqlite_wal::test_support::PATIENT;
    use std::sync::{Arc, Barrier};

    /// The WAL switch of a fresh file waits for a peer that holds the file, instead of failing at
    /// once with "database is locked". Every opener of a codescout SQLite file switches through
    /// this helper.
    /// docs/boxes/quality/bugs/2026-11-23-two-codescout-cli-processes-that-start-together-can-fail.md
    #[test]
    fn the_wal_switch_waits_for_a_peer_that_holds_a_fresh_file() {
        let dir = tempfile::tempdir().unwrap();
        let (rounds, openers) = (60, 8);
        let mut failures = Vec::new();
        for round in 0..rounds {
            let path = dir.path().join(format!("fresh-{round}.sqlite"));
            let barrier = Arc::new(Barrier::new(openers));
            let handles: Vec<_> = (0..openers)
                .map(|_| {
                    let (path, barrier) = (path.clone(), Arc::clone(&barrier));
                    std::thread::spawn(move || {
                        barrier.wait();
                        let conn = Connection::open(&path).unwrap();
                        conn.busy_timeout(PATIENT).unwrap();
                        switch_to_wal(&conn, PATIENT).map(|()| conn)
                    })
                })
                .collect();
            for h in handles {
                match h.join().unwrap() {
                    Ok(conn) => {
                        let mode: String = conn
                            .pragma_query_value(None, "journal_mode", |r| r.get(0))
                            .unwrap();
                        assert_eq!(mode, "wal");
                    }
                    Err(e) => failures.push(format!("round {round}: {e}")),
                }
            }
            if !failures.is_empty() {
                break;
            }
        }
        assert!(
            failures.is_empty(),
            "{} of {openers} switches failed in one round; first: {:?}",
            failures.len(),
            failures.first()
        );
    }
}
