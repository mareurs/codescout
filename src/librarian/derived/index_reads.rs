//! The reads that one command makes of a checkout's derived index, each of one state of the file.
//!
//! A read that writes nothing opens the index with no lock and no snapshot
//! ([`readonly_uris`](super::reader::readonly_uris)). When another process refreshes the index
//! between two queries, the first answers from the old rows and the second from the new ones. So
//! [`IndexReads::read`] compares the files before and after, and reads again after a change.

use std::cell::RefCell;
use std::path::{Path, PathBuf};

use rusqlite::Connection;

use super::reader::{index_files, open_readonly, IndexFiles};

/// One refresh changes the files twice, at its commit and at the checkpoint of its close, so one
/// refresh can spoil two tries.
const TRIES: usize = 3;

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
    before: Option<IndexFiles>,
}

impl Opened {
    fn new(
        files: impl Fn() -> IndexFiles,
        open: impl FnOnce() -> Option<Connection>,
    ) -> Option<Opened> {
        // Taken first: a change while the index opens must count.
        let before = files();
        let conn = open()?;
        let on_disk = conn.path().is_some_and(|p| !p.is_empty());
        Some(Opened {
            conn,
            before: on_disk.then_some(before),
        })
    }
}

impl IndexReads {
    pub(crate) fn new(root: &Path) -> IndexReads {
        IndexReads {
            root: root.to_path_buf(),
            open: RefCell::new(None),
        }
    }

    /// What `read` answers, all of one state of the index. `None` when there is no index, when
    /// `read` gives `None`, or when the index changed during each of [`TRIES`] tries: the caller
    /// reads the documents itself. Two calls can answer from two states. `read` must not call this
    /// again, and can run more than once.
    pub(crate) fn read<T>(&self, read: impl Fn(&Connection) -> Option<T>) -> Option<T> {
        let mut open = self.open.borrow_mut();
        // Changed since the last read: that connection has nothing right to say.
        if matches!(&*open, Some(Some(index)) if self.changed(index)) {
            *open = None;
        }
        for _ in 0..TRIES {
            let index = open.get_or_insert_with(|| self.open()).as_ref()?;
            let answer = read(&index.conn);
            if !self.changed(index) {
                return answer;
            }
            *open = None;
        }
        None
    }

    fn changed(&self, index: &Opened) -> bool {
        index.before.is_some_and(|before| before != self.files())
    }

    fn open(&self) -> Option<Opened> {
        Opened::new(|| self.files(), || open_readonly(&self.root))
    }

    fn files(&self) -> IndexFiles {
        index_files(&self.root)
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
        let runs = Cell::new(0);
        let answer = title_and_citation(&reads, || runs.set(runs.get() + 1));
        assert_eq!(answer, state(1));
        assert_eq!(runs.get(), 1, "the old connection is not read again");
    }

    #[test]
    fn a_refresh_during_the_open_counts_as_a_change() {
        let (_tmp, root) = current_index();
        let reads = IndexReads::new(&root);
        let opened = Opened::new(
            || reads.files(),
            || {
                let conn = open_readonly(&root);
                write_and_refresh(&root, 1);
                conn
            },
        );
        assert_ne!(opened.unwrap().before, Some(reads.files()));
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
        assert_eq!(runs.get(), TRIES);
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
