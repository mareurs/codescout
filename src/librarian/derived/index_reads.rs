//! The reads that one command makes of a checkout's derived index, each of one state of the file.
//!
//! A read that writes nothing opens the index with no lock and no snapshot
//! ([`readonly_uris`](super::reader::readonly_uris)). When another process refreshes the index
//! between two queries, the first answers from the old rows and the second from the new ones. So
//! [`IndexReads::read`] compares the files before and after, and reads again after a change.

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use rusqlite::Connection;

use super::memory_copy::stamp;
use super::reader::open_readonly;
use super::schema::derived_catalog_in;

/// The index of one checkout. It is opened at the first read, and again after a change. The
/// connection stays in here: a query outside [`read`](IndexReads::read) can mix two states.
pub(crate) struct IndexReads {
    root: PathBuf,
    /// `Some(None)`: there is no index to read.
    open: RefCell<Option<Option<Opened>>>,
}

struct Opened {
    conn: Connection,
    /// The files before the open; `None` for a copy in memory, which nothing changes.
    before: Option<Files>,
}

/// The size and the time of the index and of its WAL. A writer that commits changes the WAL, and
/// a checkpoint changes the index.
type Files = [Option<(u64, SystemTime)>; 2];

impl IndexReads {
    pub(crate) fn new(root: &Path) -> IndexReads {
        IndexReads {
            root: root.to_path_buf(),
            open: RefCell::new(None),
        }
    }

    /// What `read` answers, all of one state of the index. `None` when there is no index, when
    /// `read` gives `None`, or when the index changed during both tries: the caller reads the
    /// documents itself. `read` can run twice.
    pub(crate) fn read<T>(&self, read: impl Fn(&Connection) -> Option<T>) -> Option<T> {
        let mut open = self.open.borrow_mut();
        for _ in 0..2 {
            let index = open.get_or_insert_with(|| self.open()).as_ref()?;
            let answer = read(&index.conn);
            if index.before.is_none_or(|before| before == self.files()) {
                return answer;
            }
            *open = None;
        }
        None
    }

    fn open(&self) -> Option<Opened> {
        let before = self.files();
        let conn = open_readonly(&self.root)?;
        let on_disk = conn.path().is_some_and(|p| !p.is_empty());
        Some(Opened {
            conn,
            before: on_disk.then_some(before),
        })
    }

    fn files(&self) -> Files {
        let index = derived_catalog_in(&self.root);
        let mut wal = index.as_os_str().to_os_string();
        wal.push("-wal");
        // An empty WAL holds no rows: a process that only opens the index can leave one.
        let wal = stamp(Path::new(&wal)).ok().filter(|(len, _)| *len > 0);
        [stamp(&index).ok(), wal]
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use super::*;
    use crate::librarian::derived::reader::{open_fresh, READONLY_OPENS};
    use crate::librarian::derived::schema::derived_catalog_in;
    use crate::librarian::derived::testkit::opted_in;

    /// A checkout whose index is current: `docs/a.md` holds "Title 0" and cites `b0`.
    fn current_index() -> (tempfile::TempDir, PathBuf) {
        let (tmp, root) = opted_in(&[("docs/a.md", "# Title 0\n\nSee [[b0]].\n")]);
        drop(open_fresh(&root).unwrap());
        (tmp, root)
    }

    /// Another process edits the title and the citation, and refreshes the index.
    fn write_and_refresh(root: &Path, n: usize) {
        let text = format!("# Title {n}\n\nSee [[b{n}]].\n");
        std::fs::write(root.join("docs/a.md"), text).unwrap();
        drop(open_fresh(root).unwrap());
    }

    fn text(conn: &Connection, sql: &str) -> Option<String> {
        conn.query_row(sql, [], |r| r.get(0)).ok()
    }

    fn title(conn: &Connection) -> Option<String> {
        text(conn, "SELECT title FROM document")
    }

    fn cited(conn: &Connection) -> Option<String> {
        text(conn, "SELECT target_key FROM edge")
    }

    /// The title, then `during`, then the citation.
    fn title_and_citation(reads: &IndexReads, during: impl Fn()) -> Option<(String, String)> {
        reads.read(|conn| {
            let title = title(conn)?;
            during();
            Some((title, cited(conn)?))
        })
    }

    fn state(n: usize) -> Option<(String, String)> {
        Some((format!("Title {n}"), format!("b{n}")))
    }

    #[test]
    fn a_refresh_during_a_read_is_seen_and_the_read_is_made_again() {
        let (_tmp, root) = current_index();
        let runs = Cell::new(0);
        let answer = title_and_citation(&IndexReads::new(&root), || {
            runs.set(runs.get() + 1);
            if runs.get() == 1 {
                write_and_refresh(&root, 1);
            }
        });
        assert_eq!(answer, state(1));
        assert_eq!(runs.get(), 2);
    }

    #[test]
    fn a_refresh_between_two_reads_gives_the_second_the_new_state() {
        let (_tmp, root) = current_index();
        let reads = IndexReads::new(&root);
        assert_eq!(title_and_citation(&reads, || {}), state(0));
        write_and_refresh(&root, 1);
        assert_eq!(title_and_citation(&reads, || {}), state(1));
    }

    #[test]
    fn an_index_that_changes_during_each_read_gives_no_answer() {
        let (_tmp, root) = current_index();
        let runs = Cell::new(0);
        let answer = title_and_citation(&IndexReads::new(&root), || {
            runs.set(runs.get() + 1);
            write_and_refresh(&root, runs.get());
        });
        assert_eq!(answer, None);
        assert_eq!(runs.get(), 2);
    }

    /// An index with an active WAL is opened without `immutable`; a commit then changes the WAL
    /// and not the file.
    #[test]
    fn a_commit_into_the_wal_during_a_read_is_seen() {
        let (_tmp, root) = current_index();
        let writer = Connection::open(derived_catalog_in(&root)).unwrap();
        writer.pragma_update(None, "wal_autocheckpoint", 0).unwrap();
        let set = |n: usize| {
            writer
                .execute_batch(&format!(
                    "BEGIN; UPDATE document SET title = 'Title {n}'; \
                     UPDATE edge SET target_key = 'b{n}'; COMMIT;"
                ))
                .unwrap();
        };
        set(1);
        let runs = Cell::new(0);
        let answer = title_and_citation(&IndexReads::new(&root), || {
            runs.set(runs.get() + 1);
            if runs.get() == 1 {
                set(2);
            }
        });
        assert_eq!(answer, state(2));
    }

    #[test]
    fn a_steady_index_is_opened_once_and_read_once() {
        let (_tmp, root) = current_index();
        READONLY_OPENS.with(|n| n.set(0));
        let reads = IndexReads::new(&root);
        let runs = Cell::new(0);
        for _ in 0..2 {
            let answer = title_and_citation(&reads, || runs.set(runs.get() + 1));
            assert_eq!(answer, state(0));
        }
        assert_eq!((READONLY_OPENS.with(Cell::get), runs.get()), (1, 2));
    }
}
