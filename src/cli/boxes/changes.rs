//! `codescout box changes`: the pure diff of two snapshots of the boxes.
//!
//! A [`Snapshot`] maps each collection address to its entries, each entry key to what a session
//! saw of it ([`Seen`]: the status and a hash of the file). [`diff`] compares the snapshot a
//! session saw last with the one of the working tree now and says what was added, edited, moved
//! to another status or removed. It does no I/O.

// Task 4 wires these in.
#![allow(dead_code)]

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::librarian::identity::key::key_of;
use crate::librarian::lifecycle::box_folder::collection_addresses;
use crate::librarian::lifecycle::collection::load_collection_lenient;
use crate::librarian::lifecycle::listing::rows;
use crate::markdown::frontmatter;

/// What a session saw of one entry: its status and a hash of its file.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(super) struct Seen {
    /// The status the entry held.
    pub status: String,
    /// The hash of the entry file.
    pub hash: String,
}

/// Collection address to entry key to what was seen of the entry.
pub(super) type Snapshot = BTreeMap<String, BTreeMap<String, Seen>>;

/// What one changed entry prints: its key, kind, title and current status. Never a body.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Line {
    pub key: String,
    pub kind: String,
    pub title: String,
    pub status: String,
}

/// One change to one entry.
#[derive(Debug, Clone, PartialEq)]
pub(super) enum Change {
    /// The entry is in the working tree and not in the baseline.
    Added(Line),
    /// The status is the same and the file differs.
    Edited(Line),
    /// The status differs; `from` is the status the baseline held.
    Moved { line: Line, from: String },
    /// The entry is in the baseline and no longer in the working tree (its key).
    Gone(String),
}

/// The changes of one collection.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct CollectionChange {
    /// The address of the collection.
    pub address: String,
    /// `Some(entry count)` when the collection is absent from the baseline; `changes` is then empty.
    pub new_collection: Option<usize>,
    /// The added, edited and moved entries in key order, then the gone entries in key order.
    pub changes: Vec<Change>,
}

/// Compare the baseline `old` with `now`. `lines` maps (address, key) of the current entries to
/// what is printed for them, and must be keyed by exactly the (address, key) pairs of `now`; the
/// status of a printed line is always the one `now` holds, so the snapshot is the one source of
/// status. A key that `lines` lacks prints with an empty kind and title. Only collections with a
/// change are returned, sorted by address.
///
/// A collection absent from the baseline is one [`CollectionChange`] with its entry count and no
/// entry changes. A collection absent now is not reported: a vanished collection is a `box mv`,
/// and its entries show under the new address. A status change wins over a hash change.
pub(super) fn diff(
    old: &Snapshot,
    now: &Snapshot,
    lines: &BTreeMap<(String, String), Line>,
) -> Vec<CollectionChange> {
    let mut out = Vec::new();
    for (address, entries) in now {
        let Some(before) = old.get(address) else {
            out.push(CollectionChange {
                address: address.clone(),
                new_collection: Some(entries.len()),
                changes: Vec::new(),
            });
            continue;
        };
        let mut changes = Vec::new();
        for (key, seen) in entries {
            let line = || {
                let mut line = lines
                    .get(&(address.clone(), key.clone()))
                    .cloned()
                    .unwrap_or_else(|| Line {
                        key: key.clone(),
                        kind: String::new(),
                        title: String::new(),
                        status: String::new(),
                    });
                line.status = seen.status.clone();
                line
            };
            match before.get(key) {
                None => changes.push(Change::Added(line())),
                Some(was) if was.status != seen.status => changes.push(Change::Moved {
                    line: line(),
                    from: was.status.clone(),
                }),
                Some(was) if was.hash != seen.hash => changes.push(Change::Edited(line())),
                Some(_) => {}
            }
        }
        for key in before.keys().filter(|key| !entries.contains_key(*key)) {
            changes.push(Change::Gone(key.clone()));
        }
        if !changes.is_empty() {
            out.push(CollectionChange {
                address: address.clone(),
                new_collection: None,
                changes,
            });
        }
    }
    out
}

/// What one read of the boxes under a root holds.
#[derive(Debug, Default)]
pub(super) struct Reading {
    /// Every entry that was read, live and terminal, by collection address and entry key.
    pub snapshot: Snapshot,
    /// What is printed for each entry of `snapshot`, keyed by exactly its (address, key) pairs.
    pub lines: BTreeMap<(String, String), Line>,
    /// The number of entries in `snapshot`.
    pub entries: usize,
    /// The number of entry files that could not be read or parsed, summed over the collections:
    /// `unreadable.len()`.
    pub unread: usize,
    /// (collection address, entry key) of each entry file that could not be read or parsed. Such
    /// an entry is absent from `snapshot`: a caller that carries its old [`Seen`] over keeps it
    /// from showing as gone or changed.
    pub unreadable: BTreeSet<(String, String)>,
    /// (collection address, one-line reason) of each collection that `load_collection_lenient`
    /// refused. Such a collection is in neither `snapshot` nor `unreadable`: a caller that carries
    /// its old baseline over wholesale keeps it from showing as gone, and names it to the reader.
    pub unloaded: Vec<(String, String)>,
}

/// Read every box under `root` as the working tree holds it (not `HEAD`): each collection of
/// `collection_addresses`, loaded leniently, with each entry that [`rows`] lists (live, terminal
/// and archived). A collection that does not load is named in `unloaded` with its reason and
/// counts nothing. An entry file that cannot be read or parsed has no row: it is named in
/// `unreadable` and counted in `unread`.
pub(super) fn read_boxes(root: &Path) -> Reading {
    let mut reading = Reading::default();
    for address in collection_addresses(root) {
        let address = address.to_string();
        let loaded = match load_collection_lenient(root, &address) {
            Ok(loaded) => loaded,
            Err(e) => {
                let reason = e.to_string();
                let reason = reason.lines().next().unwrap_or_default().trim().to_string();
                reading.unloaded.push((address, reason));
                continue;
            }
        };
        let mut kept = BTreeMap::new();
        for row in rows(&loaded) {
            let node = row.node;
            let key = node.key.as_str().to_string();
            let Some(hash) = entry_hash(root, &node.rel_path, &node.meta.title) else {
                reading.unreadable.insert((address.clone(), key));
                continue;
            };
            let status = node.meta.status.clone();
            reading.lines.insert(
                (address.clone(), key.clone()),
                Line {
                    key: key.clone(),
                    kind: node.meta.entry_kind.clone(),
                    title: node.meta.title.clone(),
                    status: status.clone(),
                },
            );
            kept.insert(key, Seen { status, hash });
        }
        // `unparsed` holds `unread` too: the set holds each file once.
        let unread = loaded.unread.iter().map(|file| file.rel_path.as_str());
        let unparsed = loaded.node().unparsed.iter().map(String::as_str);
        for rel_path in unread.chain(unparsed) {
            reading
                .unreadable
                .insert((address.clone(), key_of_file(rel_path)));
        }
        reading.entries += kept.len();
        reading.snapshot.insert(address, kept);
    }
    reading.unread = reading.unreadable.len();
    reading
}

/// The entry key of the file at `rel_path`, as a [`Key`](crate::librarian::identity::key::Key)
/// shows it: the lowercase file stem. A name that is no key keeps its lowercase stem.
fn key_of_file(rel_path: &str) -> String {
    key_of(rel_path).map_or_else(
        |_| {
            let name = rel_path.rsplit('/').next().unwrap_or(rel_path);
            let stem = name.strip_suffix(".md").unwrap_or(name);
            stem.to_ascii_lowercase()
        },
        |key| key.as_str().to_string(),
    )
}

/// The first 16 hex characters of the SHA-256 of `title`, a NUL byte and the text of the file at
/// `root/rel_path` after its frontmatter, with each CRLF of the body read as an LF, so a checkout
/// that converts line endings does not show every entry as edited. `None` when the file cannot be
/// read or its frontmatter does not parse.
fn entry_hash(root: &Path, rel_path: &str, title: &str) -> Option<String> {
    let file = std::fs::read_to_string(root.join(rel_path)).ok()?;
    let (_, body) = frontmatter::parse(&file).ok()?;
    let mut hasher = Sha256::new();
    hasher.update(title.as_bytes());
    hasher.update([0u8]);
    hasher.update(body.replace("\r\n", "\n").as_bytes());
    Some(hex::encode(hasher.finalize())[..16].to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn seen(status: &str, hash: &str) -> Seen {
        Seen {
            status: status.into(),
            hash: hash.into(),
        }
    }

    #[allow(clippy::type_complexity)]
    fn snap(collections: &[(&str, &[(&str, &str, &str)])]) -> Snapshot {
        collections
            .iter()
            .map(|(address, entries)| {
                (
                    address.to_string(),
                    entries
                        .iter()
                        .map(|(key, status, hash)| (key.to_string(), seen(status, hash)))
                        .collect(),
                )
            })
            .collect()
    }

    fn line(key: &str, status: &str) -> Line {
        Line {
            key: key.into(),
            kind: "bug".into(),
            title: format!("title of {key}"),
            status: status.into(),
        }
    }

    /// The `lines` map for every entry of `now`, with the status `now` holds.
    fn lines_of(now: &Snapshot) -> BTreeMap<(String, String), Line> {
        now.iter()
            .flat_map(|(address, entries)| {
                entries.iter().map(move |(key, seen)| {
                    ((address.clone(), key.clone()), line(key, &seen.status))
                })
            })
            .collect()
    }

    use crate::cli::boxes::tests::Repo;

    fn entry_text(title: &str, status: &str, since: &str, body: &str) -> String {
        format!(
            "---\nentry_kind: f\ntitle: {title}\nstatus: {status}\nstatus_since: {since}\ncreated: 2026-11-10\n---\n{body}"
        )
    }

    /// The hash of the one entry `e` of the box `k` after writing it with these parts.
    fn hash_of(r: &Repo, title: &str, status: &str, since: &str, body: &str) -> String {
        r.write(
            "docs/boxes/k/k/e.md",
            &entry_text(title, status, since, body),
        );
        read_boxes(r.path()).snapshot["k/k"]["e"].hash.clone()
    }

    #[test]
    fn read_boxes_holds_every_entry_live_and_terminal() {
        let r = Repo::new();
        r.ledger("k");
        r.entry_with("k", "one", "First", "open", "2026-11-10", false);
        r.entry_with("k", "two", "Second", "fixed", "2026-11-11", false);
        let got = read_boxes(r.path());
        let kept = &got.snapshot["k/k"];
        assert_eq!(kept.keys().collect::<Vec<_>>(), ["one", "two"]);
        assert_eq!(kept["one"].status, "open");
        assert_eq!(kept["two"].status, "fixed");
        assert_eq!(got.entries, 2);
        assert_eq!(got.unread, 0);
        assert!(got.unreadable.is_empty());
        assert_eq!(
            got.lines[&("k/k".to_string(), "two".to_string())],
            Line {
                key: "two".into(),
                kind: "f".into(),
                title: "Second".into(),
                status: "fixed".into(),
            }
        );
        let from_lines: BTreeSet<_> = got.lines.keys().cloned().collect();
        let from_snapshot: BTreeSet<_> = got
            .snapshot
            .iter()
            .flat_map(|(address, entries)| {
                entries
                    .keys()
                    .map(move |key| (address.clone(), key.clone()))
            })
            .collect();
        assert_eq!(
            from_lines, from_snapshot,
            "lines is keyed by exactly the (address, key) pairs of the snapshot"
        );
    }

    #[test]
    fn an_archived_entry_is_in_the_snapshot() {
        let r = Repo::new();
        r.ledger("k");
        r.entry_with("k", "live", "Live", "open", "2026-11-10", false);
        r.entry_with("k", "old", "Old", "fixed", "2026-11-11", true);
        let got = read_boxes(r.path());
        assert_eq!(
            got.snapshot["k/k"].keys().collect::<Vec<_>>(),
            ["live", "old"],
            "an archived entry is read like any other"
        );
        assert_eq!(got.snapshot["k/k"]["old"].status, "fixed");
        assert!(got
            .lines
            .contains_key(&("k/k".to_string(), "old".to_string())));
        assert_eq!(got.entries, 2);
    }

    #[test]
    fn a_collection_that_does_not_load_is_named_and_does_not_abort_the_others() {
        let r = Repo::new();
        r.ledger("k");
        r.entry_with("k", "one", "First", "open", "2026-11-10", false);
        // A readme whose frontmatter is broken YAML: the collection does not load.
        r.write(
            "docs/boxes/bad/bad/readme.md",
            "---\ntitle: [unclosed\nlifetime: ledger\n---\nbody\n",
        );
        let got = read_boxes(r.path());
        assert_eq!(got.snapshot.keys().collect::<Vec<_>>(), ["k/k"]);
        assert_eq!(got.snapshot["k/k"].keys().collect::<Vec<_>>(), ["one"]);
        assert_eq!(got.unloaded.len(), 1, "{:?}", got.unloaded);
        assert_eq!(got.unloaded[0].0, "bad/bad");
        assert!(!got.unloaded[0].1.is_empty());
        assert!(
            !got.unloaded[0].1.contains('\n'),
            "the reason is one line: {:?}",
            got.unloaded[0].1
        );
        assert!(got.unreadable.is_empty());
        assert_eq!(got.unread, 0);
        assert_eq!(got.entries, 1);
    }

    #[test]
    fn an_empty_collection_is_in_the_snapshot_with_no_entries() {
        let r = Repo::new();
        r.ledger("k");
        let got = read_boxes(r.path());
        assert_eq!(got.snapshot.keys().collect::<Vec<_>>(), ["k/k"]);
        assert!(got.snapshot["k/k"].is_empty());
        assert_eq!(got.entries, 0);
    }

    #[test]
    fn the_hash_covers_title_and_body_but_not_the_frontmatter_status() {
        let r = Repo::new();
        r.ledger("k");
        let base = hash_of(&r, "T", "open", "2026-11-10", "one word\n");
        assert_eq!(base.len(), 16);
        assert!(base.chars().all(|c| c.is_ascii_hexdigit()), "{base}");
        assert_eq!(
            hash_of(&r, "T", "fixed", "2026-11-12", "one word\n"),
            base,
            "status and status_since are not in the hash"
        );
        assert_ne!(hash_of(&r, "T", "open", "2026-11-10", "two word\n"), base);
        assert_ne!(hash_of(&r, "U", "open", "2026-11-10", "one word\n"), base);
    }

    #[test]
    fn the_hash_does_not_depend_on_other_frontmatter_keys() {
        let r = Repo::new();
        r.ledger("k");
        let base = hash_of(&r, "T", "open", "2026-11-10", "one word\n");
        // `created` changes and a field that `entry_text` never writes is added: the frontmatter
        // beside the title is not in the hash.
        r.write(
            "docs/boxes/k/k/e.md",
            "---\nentry_kind: f\ntitle: T\nstatus: open\nstatus_since: 2026-11-10\ncreated: 2026-01-01\nseverity: high\n---\none word\n",
        );
        assert_eq!(read_boxes(r.path()).snapshot["k/k"]["e"].hash, base);
    }

    #[test]
    fn the_hash_ignores_the_line_ending_of_the_body() {
        let r = Repo::new();
        r.ledger("k");
        let lf = hash_of(&r, "T", "open", "2026-11-10", "one word\nnext line\n");
        let crlf = hash_of(&r, "T", "open", "2026-11-10", "one word\r\nnext line\r\n");
        assert_eq!(crlf, lf, "CRLF and LF give one hash");
        let other = hash_of(&r, "T", "open", "2026-11-10", "two word\r\nnext line\r\n");
        assert_ne!(other, lf, "a changed word still changes the hash");
    }

    #[test]
    fn an_unreadable_entry_is_counted_not_fatal() {
        let r = Repo::new();
        r.ledger("k");
        r.entry_with("k", "one", "First", "open", "2026-11-10", false);
        r.entry_with("k", "two", "Second", "open", "2026-11-11", false);
        // Bytes that are no UTF-8: the read door refuses the file, whoever runs the test (a
        // permission-denied file would read fine as root).
        let mut bad = entry_text("Bad", "open", "2026-11-12", "").into_bytes();
        bad.extend_from_slice(&[0xff, 0xfe]);
        std::fs::write(r.path().join("docs/boxes/k/k/bad.md"), bad).unwrap();
        let got = read_boxes(r.path());
        assert_eq!(got.unread, 1);
        assert_eq!(
            got.snapshot["k/k"].keys().collect::<Vec<_>>(),
            ["one", "two"]
        );
        assert_eq!(got.entries, 2);
        assert_eq!(
            got.unreadable,
            BTreeSet::from([("k/k".to_string(), "bad".to_string())])
        );
    }

    #[test]
    fn an_unparsed_entry_is_named_in_unreadable() {
        let r = Repo::new();
        r.ledger("k");
        r.entry_with("k", "one", "First", "open", "2026-11-10", false);
        // A frontmatter block that never closes: the file reads, and does not parse.
        r.write("docs/boxes/k/k/broken.md", "---\ntitle: x\nentry_kind: f\n");
        let got = read_boxes(r.path());
        assert_eq!(got.snapshot["k/k"].keys().collect::<Vec<_>>(), ["one"]);
        assert_eq!(
            got.unreadable,
            BTreeSet::from([("k/k".to_string(), "broken".to_string())])
        );
        assert_eq!(got.unread, 1);
        assert_eq!(got.entries, 1);
    }

    #[test]
    fn an_entry_only_now_is_added() {
        let old = snap(&[("q/bugs", &[("a", "open", "h1")])]);
        let now = snap(&[("q/bugs", &[("a", "open", "h1"), ("b", "open", "h2")])]);
        let got = diff(&old, &now, &lines_of(&now));
        assert_eq!(
            got,
            vec![CollectionChange {
                address: "q/bugs".into(),
                new_collection: None,
                changes: vec![Change::Added(line("b", "open"))],
            }]
        );
    }

    #[test]
    fn an_entry_only_in_the_baseline_is_gone() {
        let old = snap(&[("q/bugs", &[("a", "open", "h1"), ("b", "open", "h2")])]);
        let now = snap(&[("q/bugs", &[("a", "open", "h1")])]);
        let got = diff(&old, &now, &lines_of(&now));
        assert_eq!(
            got,
            vec![CollectionChange {
                address: "q/bugs".into(),
                new_collection: None,
                changes: vec![Change::Gone("b".into())],
            }]
        );
    }

    #[test]
    fn a_changed_status_is_moved_and_names_the_old_status() {
        let old = snap(&[("q/bugs", &[("a", "open", "h1")])]);
        let now = snap(&[("q/bugs", &[("a", "fixed", "h1")])]);
        let got = diff(&old, &now, &lines_of(&now));
        assert_eq!(
            got[0].changes,
            vec![Change::Moved {
                line: line("a", "fixed"),
                from: "open".into(),
            }]
        );
    }

    #[test]
    fn a_changed_hash_with_the_same_status_is_edited() {
        let old = snap(&[("q/bugs", &[("a", "open", "h1")])]);
        let now = snap(&[("q/bugs", &[("a", "open", "h2")])]);
        let got = diff(&old, &now, &lines_of(&now));
        assert_eq!(got[0].changes, vec![Change::Edited(line("a", "open"))]);
    }

    #[test]
    fn a_changed_status_and_hash_is_moved_not_edited() {
        let old = snap(&[("q/bugs", &[("a", "open", "h1")])]);
        let now = snap(&[("q/bugs", &[("a", "fixed", "h2")])]);
        let got = diff(&old, &now, &lines_of(&now));
        assert_eq!(
            got[0].changes,
            vec![Change::Moved {
                line: line("a", "fixed"),
                from: "open".into(),
            }]
        );
    }

    #[test]
    fn a_collection_absent_from_the_baseline_is_one_line_with_its_entry_count() {
        let old = snap(&[("q/bugs", &[("a", "open", "h1")])]);
        let now = snap(&[
            ("q/bugs", &[("a", "open", "h1")]),
            ("k/adr", &[("x", "accepted", "h3"), ("y", "accepted", "h4")]),
        ]);
        let got = diff(&old, &now, &lines_of(&now));
        assert_eq!(
            got,
            vec![CollectionChange {
                address: "k/adr".into(),
                new_collection: Some(2),
                changes: Vec::new(),
            }]
        );
    }

    #[test]
    fn a_collection_absent_now_is_not_reported() {
        let old = snap(&[
            ("q/bugs", &[("a", "open", "h1")]),
            ("k/adr", &[("x", "accepted", "h3")]),
        ]);
        let now = snap(&[("q/bugs", &[("a", "open", "h1")])]);
        assert!(diff(&old, &now, &lines_of(&now)).is_empty());
    }

    #[test]
    fn two_empty_snapshots_give_nothing() {
        let empty = Snapshot::new();
        assert!(diff(&empty, &empty, &BTreeMap::new()).is_empty());
    }

    #[test]
    fn an_empty_baseline_makes_every_collection_new() {
        let now = snap(&[
            ("q/bugs", &[("a", "open", "h1")]),
            ("k/adr", &[("x", "accepted", "h3"), ("y", "accepted", "h4")]),
        ]);
        let got = diff(&Snapshot::new(), &now, &lines_of(&now));
        assert_eq!(
            got,
            vec![
                CollectionChange {
                    address: "k/adr".into(),
                    new_collection: Some(2),
                    changes: Vec::new(),
                },
                CollectionChange {
                    address: "q/bugs".into(),
                    new_collection: Some(1),
                    changes: Vec::new(),
                },
            ]
        );
    }

    #[test]
    fn a_new_collection_with_no_entries_is_reported_with_zero() {
        let old = snap(&[("q/bugs", &[("a", "open", "h1")])]);
        let now = snap(&[("q/bugs", &[("a", "open", "h1")]), ("k/adr", &[])]);
        assert_eq!(
            diff(&old, &now, &lines_of(&now)),
            vec![CollectionChange {
                address: "k/adr".into(),
                new_collection: Some(0),
                changes: Vec::new(),
            }]
        );
    }

    #[test]
    fn a_collection_with_no_entries_in_both_snapshots_gives_nothing() {
        let both = snap(&[("k/adr", &[])]);
        assert!(diff(&both, &both.clone(), &lines_of(&both)).is_empty());
    }

    #[test]
    fn the_changes_of_one_collection_come_added_edited_moved_in_key_order_then_gone() {
        let old = snap(&[(
            "q/bugs",
            &[
                ("a-gone", "open", "h0"),
                ("b", "open", "h1"),
                ("c", "open", "h1"),
            ],
        )]);
        let now = snap(&[(
            "q/bugs",
            &[
                ("b", "open", "h2"),
                ("c", "fixed", "h1"),
                ("d", "open", "h1"),
            ],
        )]);
        let got = diff(&old, &now, &lines_of(&now));
        assert_eq!(
            got,
            vec![CollectionChange {
                address: "q/bugs".into(),
                new_collection: None,
                changes: vec![
                    Change::Edited(line("b", "open")),
                    Change::Moved {
                        line: line("c", "fixed"),
                        from: "open".into(),
                    },
                    Change::Added(line("d", "open")),
                    Change::Gone("a-gone".into()),
                ],
            }]
        );
    }

    #[test]
    fn a_missing_line_falls_back_to_the_key_status_and_empty_kind_and_title() {
        let old = snap(&[("q/bugs", &[("a", "open", "h1")])]);
        let now = snap(&[("q/bugs", &[("a", "open", "h1"), ("b", "fixed", "h2")])]);
        let got = diff(&old, &now, &BTreeMap::new());
        assert_eq!(
            got[0].changes,
            vec![Change::Added(Line {
                key: "b".into(),
                kind: String::new(),
                title: String::new(),
                status: "fixed".into(),
            })]
        );
    }

    #[test]
    fn the_printed_status_is_the_snapshot_status_not_the_one_of_the_line() {
        let old = snap(&[("q/bugs", &[("a", "open", "h1")])]);
        let now = snap(&[("q/bugs", &[("a", "fixed", "h1")])]);
        let stale = BTreeMap::from([(("q/bugs".to_string(), "a".to_string()), line("a", "open"))]);
        let got = diff(&old, &now, &stale);
        assert_eq!(
            got[0].changes,
            vec![Change::Moved {
                line: line("a", "fixed"),
                from: "open".into(),
            }]
        );
    }

    #[test]
    fn equal_snapshots_give_no_change() {
        let old = snap(&[
            ("q/bugs", &[("a", "open", "h1")]),
            ("k/adr", &[("x", "accepted", "h3")]),
        ]);
        assert!(diff(&old, &old.clone(), &lines_of(&old)).is_empty());
    }
}
