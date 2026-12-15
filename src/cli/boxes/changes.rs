//! `codescout box changes`: the pure diff of two snapshots of the boxes.
//!
//! A [`Snapshot`] maps each collection address to its entries, each entry key to what a session
//! saw of it ([`Seen`]: the status and a hash of the file). [`diff`] compares the snapshot a
//! session saw last with the one of the working tree now and says what was added, edited, moved
//! to another status or removed. It does no I/O.

// Task 4 wires these in.
#![allow(dead_code)]

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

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
    /// The entry changes, in key order.
    pub changes: Vec<Change>,
}

/// Compare the baseline `old` with `now`. `lines` maps (address, key) of the current entries to
/// what is printed for them. Only collections with a change are returned, sorted by address.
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
                lines
                    .get(&(address.clone(), key.clone()))
                    .cloned()
                    .unwrap_or_else(|| Line {
                        key: key.clone(),
                        kind: String::new(),
                        title: String::new(),
                        status: seen.status.clone(),
                    })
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

#[cfg(test)]
mod tests {
    use super::*;

    fn seen(status: &str, hash: &str) -> Seen {
        Seen {
            status: status.into(),
            hash: hash.into(),
        }
    }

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
        assert_eq!(got.len(), 1);
        assert_eq!(got[0].changes, vec![Change::Gone("b".into())]);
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
    fn equal_snapshots_give_no_change() {
        let old = snap(&[
            ("q/bugs", &[("a", "open", "h1")]),
            ("k/adr", &[("x", "accepted", "h3")]),
        ]);
        assert!(diff(&old, &old.clone(), &lines_of(&old)).is_empty());
    }
}
