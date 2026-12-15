//! `codescout box changes`: the pure diff of two snapshots of the boxes, the reader of the boxes
//! and the per-session baseline file.
//!
//! A [`Snapshot`] maps each collection address to its entries, each entry key to what a session
//! saw of it ([`Seen`]: the status and a hash of the file). [`diff`] compares the snapshot a
//! session saw last with the one of the working tree now and says what was added, edited, moved
//! to another status or removed; it does no I/O. [`read_boxes`] reads the snapshot of the working
//! tree. [`load`] and [`store`] keep what a session saw in `.codescout/box/seen`. [`ensure_baseline`]
//! takes the first baseline of a session and [`run`] answers `codescout box changes`.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use anyhow::{Context, Result};
use chrono::NaiveDate;
use serde::{Deserialize, Serialize};
use serde_json::json;
use sha2::{Digest, Sha256};

use super::batch::valid_session_name;
use super::core::Session;
use super::read;
use super::run_verb::make_state_dir;
use super::BoxArgs;
use crate::cli::hot_view::Outcome;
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
    /// The `created` and `status_since` days of each entry of `snapshot`, keyed by exactly its
    /// (address, key) pairs.
    pub dates: BTreeMap<(String, String), (NaiveDate, NaiveDate)>,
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
            reading.dates.insert(
                (address.clone(), key.clone()),
                (node.meta.created, node.meta.status_since),
            );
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

/// The folder of the baselines of `changes`, one `<session>.json` per session. It sits beside
/// `state/`, `templates/` and `roles.toml` in the box folder, not inside `state/`: there every
/// plain folder is the state of a box key, so a folder of another kind would show as a missing
/// box in the root view, and a box keyed like it would share the folder. Git ignores it through
/// the `.gitignore` of `*` that [`store`] makes inside.
pub(super) const SEEN_DIR: &str = ".codescout/box/seen";

/// A baseline file that has not been written for this long belongs to a session that is over;
/// [`store`] removes it.
const SEEN_KEEP: Duration = Duration::from_secs(14 * 24 * 60 * 60);

/// What a session saw when it last ran `changes`: when, and every collection it was shown.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(super) struct Stored {
    /// When the baseline was taken, RFC 3339 in UTC (`2026-12-15T09:30:00Z`).
    pub taken: String,
    /// The snapshot the session saw, by collection address.
    pub collections: Snapshot,
}

/// The baseline file of `session` under `root`: `<root>/.codescout/box/seen/<session>.json`.
/// Refuses a session that is no usable file name (empty, `.`, `..`, or holding a path separator).
pub(super) fn seen_path(root: &Path, session: &str) -> Result<PathBuf> {
    valid_session_name(session)?;
    Ok(root.join(SEEN_DIR).join(format!("{session}.json")))
}

/// The baseline of `session`. `None` when there is none: the file is absent, cannot be read, does
/// not parse as a [`Stored`], or the session is no usable file name. A caller treats all of them
/// alike, as no baseline, and writes a new one with [`store`].
pub(super) fn load(root: &Path, session: &str) -> Option<Stored> {
    let text = std::fs::read_to_string(seen_path(root, session).ok()?).ok()?;
    serde_json::from_str(&text).ok()
}

/// Write `stored` as the baseline of `session`, atomically, making the folder (with a
/// `.gitignore` of `*`) on first use. Then remove the baselines in the folder that are older than
/// 14 days; a file that cannot be removed is left for the next call.
pub(super) fn store(root: &Path, session: &str, stored: &Stored) -> Result<()> {
    let path = seen_path(root, session)?;
    let dir = root.join(SEEN_DIR);
    make_state_dir(&dir)?;
    let text = serde_json::to_string(stored).context("cannot serialise the baseline")?;
    crate::util::fs::atomic_write(&path, &format!("{text}\n"))
        .with_context(|| format!("cannot write {}", path.display()))?;
    remove_stale(&dir);
    Ok(())
}

/// Remove each `*.json` file of `dir` last written more than [`SEEN_KEEP`] ago. The `.gitignore`
/// and anything that is not a regular `.json` file stay.
fn remove_stale(dir: &Path) {
    let Some(cutoff) = SystemTime::now().checked_sub(SEEN_KEEP) else {
        return;
    };
    let Ok(read) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in read.flatten() {
        let path = entry.path();
        if !matches!(path.extension(), Some(ext) if ext == "json") {
            continue;
        }
        let stale = entry
            .metadata()
            .ok()
            .filter(|meta| meta.is_file())
            .and_then(|meta| meta.modified().ok())
            .is_some_and(|written| written < cutoff);
        if stale {
            let _ = std::fs::remove_file(&path);
        }
    }
}

/// The usage of `codescout box changes`, the answer of every spelling of its help.
pub(super) const USAGE: &str = concat!(
    "codescout box changes [--since YYYY-MM-DD] [--json]\n",
    "  The entries that were added (+), edited (~), moved to another status (>) or removed (-)\n",
    "  since this session last ran changes: key, kind, status and title, never a body.\n",
    "  The first box call of a session takes the baseline and only changes moves it, so each\n",
    "  change shows once. A new collection is one line with its entry count.\n",
    "  --since YYYY-MM-DD  the entries created or moved to their status on or after the date.\n",
    "                      It needs no session, moves no baseline and cannot see a body edit.\n",
    "Without a session id changes refuses (exit 2); --since still works.\n",
);

/// The refusal of `changes` when the call has no session id to keep a baseline for.
const NO_SESSION: &str =
    "no session id: changes compares with what this session last saw, and this call has none";

/// The first line of the answer when the state file of the session could not be read.
const RESTARTED: &str = "baseline restarted: the state file could not be read";

/// The first line of the answer when the session has no state file yet.
const TAKEN: &str = "baseline taken: this session had none, so there is nothing to compare";

/// The last line of a `--since` answer.
const SINCE_NOTE: &str =
    "note: --since sees a created entry or a status move, not a body edit; changes shows edits";

/// The first line of [`USAGE`].
fn usage_line() -> &'static str {
    USAGE.lines().next().unwrap_or_default()
}

/// Whether the call asks for the help of `changes`: `--help` the parser took, or `--help` or `-h`
/// among the words after the key.
pub(super) fn asks_for_help(args: &BoxArgs) -> bool {
    args.key.as_deref() == Some("changes")
        && (args.help
            || args
                .verb
                .iter()
                .chain(args.args.iter())
                .any(|a| a == "--help" || a == "-h"))
}

/// The session id that can keep a baseline: set, and not a Codex root.
fn usable_id(session: &Session) -> Option<&str> {
    session
        .id
        .as_deref()
        .filter(|id| Session::codex_root(id).is_none())
}

/// Now, as a baseline stores it: RFC 3339 in UTC, to the second.
fn stamp() -> String {
    chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, true)
}

/// Take the baseline of `session` when it has none: the first `codescout box` call of a session
/// runs this before its verb, so the entries that call changes show in the next `changes`. It
/// writes only when the state file does not exist: an unparsable file is left for `changes` to
/// report. It is silent and never fails the call: a session with no usable id, or a write that
/// fails, leaves no baseline, and `changes` then takes one. A `scratch` call takes none: its notes
/// live outside the checkout and it leaves the checkout clean, so the baseline is taken at the
/// first call that is not a scratch call.
pub(super) fn ensure_baseline(args: &BoxArgs, root: &Path, session: &Session) {
    if super::scratch::is_scratch(args) {
        return;
    }
    let Some(id) = usable_id(session) else {
        return;
    };
    let Ok(path) = seen_path(root, id) else {
        return;
    };
    let absent = matches!(
        path.symlink_metadata(),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound
    );
    if !absent {
        return;
    }
    let stored = Stored {
        taken: stamp(),
        collections: read_boxes(root).snapshot,
    };
    let _ = store(root, id, &stored);
}

/// What `args` (the words after `changes`, without `--json`) ask: the `--since` date, if any. An
/// `Err` is the one-line reason of a refusal.
fn parse_since(args: &[String]) -> std::result::Result<Option<NaiveDate>, String> {
    let Some(first) = args.first() else {
        return Ok(None);
    };
    let (value, rest) = match first.strip_prefix("--since=") {
        Some(value) => (Some(value), &args[1..]),
        None if first == "--since" => (
            args.get(1).map(String::as_str),
            args.get(2..).unwrap_or_default(),
        ),
        None => {
            return Err(format!(
                "`{first}` is not an argument of changes; usage: {}",
                usage_line()
            ))
        }
    };
    if let Some(extra) = rest.first() {
        return Err(format!(
            "`{extra}` is not an argument of changes; usage: {}",
            usage_line()
        ));
    }
    let Some(value) = value else {
        return Err("--since needs a date: --since YYYY-MM-DD".to_string());
    };
    NaiveDate::parse_from_str(value, "%Y-%m-%d")
        .map(Some)
        .map_err(|_| format!("--since `{value}` is not a date; write YYYY-MM-DD"))
}

/// `n` and the noun that fits it.
fn count(n: usize, one: &str, many: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { many })
}

/// What one read examined, for the first line: the collections and entries read, the entries that
/// could not be read (always with `full`, else only when there are some), and the collections
/// that did not load.
fn scope(reading: &Reading, full: bool) -> String {
    let mut out = format!(
        "{}, {}",
        count(reading.snapshot.len(), "collection", "collections"),
        count(reading.entries, "entry", "entries")
    );
    if full || reading.unread > 0 {
        out.push_str(&format!("; {} unread", reading.unread));
    }
    if !reading.unloaded.is_empty() {
        let names: Vec<&str> = reading.unloaded.iter().map(|(a, _)| a.as_str()).collect();
        out.push_str(&format!(
            "; {} did not load: {}",
            count(reading.unloaded.len(), "collection", "collections"),
            names.join(", ")
        ));
    }
    out
}

/// The text line of one changed entry: the sign, key, kind, status and title (clipped to one
/// line), then `tail` when there is one.
fn entry_line(sign: char, line: &Line, tail: &str) -> String {
    let mut out = format!(
        "{sign} {}  {}  {}  {}",
        read::flattened(&line.key),
        read::flattened(&line.kind),
        read::flattened(&line.status),
        read::clipped(&line.title)
    );
    if !tail.is_empty() {
        out.push_str("  ");
        out.push_str(tail);
    }
    out
}

/// The text line of one change.
fn change_line(change: &Change) -> String {
    match change {
        Change::Added(line) => entry_line('+', line, ""),
        Change::Edited(line) => entry_line('~', line, "edited"),
        Change::Moved { line, from } => {
            entry_line('>', line, &format!("was {}", read::flattened(from)))
        }
        Change::Gone(key) => format!("- {}  gone", read::flattened(key)),
    }
}

/// The text answer: `head` (or `empty` when nothing changed), the scope, then each changed
/// collection and its lines.
fn render_text(head: &str, empty: &str, reading: &Reading, changed: &[CollectionChange]) -> String {
    let first = if changed.is_empty() { empty } else { head };
    let mut out = format!("{first} ({})\n", scope(reading, changed.is_empty()));
    for collection in changed {
        if let Some(n) = collection.new_collection {
            out.push_str(&format!(
                "{}  + collection ({})\n",
                collection.address,
                count(n, "entry", "entries")
            ));
            continue;
        }
        out.push_str(&format!("{}\n", collection.address));
        for change in &collection.changes {
            out.push_str(&format!("  {}\n", change_line(change)));
        }
    }
    out
}

/// One change as a JSON object: `op`, `key`, and for an entry still there its `kind`, `title` and
/// `status`, and `from` for a move.
fn change_json(change: &Change) -> serde_json::Value {
    let item = |op: &str, line: &Line| {
        json!({
            "op": op,
            "key": line.key,
            "kind": line.kind,
            "title": read::clipped(&line.title),
            "status": line.status,
        })
    };
    match change {
        Change::Added(line) => item("added", line),
        Change::Edited(line) => item("edited", line),
        Change::Moved { line, from } => {
            let mut value = item("moved", line);
            value["from"] = json!(from);
            value
        }
        Change::Gone(key) => json!({"op": "gone", "key": key}),
    }
}

/// The JSON answer: the scope and the changed collections, and `extra` keys beside them.
fn render_json(
    since: &str,
    reading: &Reading,
    changed: &[CollectionChange],
    extra: &[(&str, serde_json::Value)],
) -> String {
    let changed: Vec<serde_json::Value> = changed
        .iter()
        .map(|collection| {
            let mut value = json!({
                "address": collection.address,
                "new_collection": collection.new_collection.is_some(),
                "changes": collection.changes.iter().map(change_json).collect::<Vec<_>>(),
            });
            if let Some(n) = collection.new_collection {
                value["entries"] = json!(n);
            }
            value
        })
        .collect();
    let unloaded: Vec<serde_json::Value> = reading
        .unloaded
        .iter()
        .map(|(address, reason)| json!({"address": address, "reason": reason}))
        .collect();
    let mut value = json!({
        "since": since,
        "collections": reading.snapshot.len(),
        "entries": reading.entries,
        "unread": reading.unread,
        "unloaded": unloaded,
        "changed": changed,
    });
    for (key, extra) in extra {
        value[*key] = extra.clone();
    }
    format!("{value}\n")
}

/// The snapshot to compare and to store: what was read, with the old rows of the entries that
/// could not be read (so they are neither gone nor changed) and the whole old baseline of each
/// collection that did not load (so it is not gone).
fn carried(old: &Snapshot, reading: &Reading) -> Snapshot {
    let mut now = reading.snapshot.clone();
    for (address, key) in &reading.unreadable {
        if let Some(seen) = old.get(address).and_then(|entries| entries.get(key)) {
            now.entry(address.clone())
                .or_default()
                .insert(key.clone(), seen.clone());
        }
    }
    for (address, _) in &reading.unloaded {
        if let Some(entries) = old.get(address) {
            now.insert(address.clone(), entries.clone());
        }
    }
    now
}

/// The entries created, or moved to their status, on or after `date`, as additions by collection.
fn since_changes(reading: &Reading, date: NaiveDate) -> Vec<CollectionChange> {
    let mut by_address: BTreeMap<String, Vec<Change>> = BTreeMap::new();
    for ((address, key), (created, status_since)) in &reading.dates {
        if *created < date && *status_since < date {
            continue;
        }
        if let Some(line) = reading.lines.get(&(address.clone(), key.clone())) {
            by_address
                .entry(address.clone())
                .or_default()
                .push(Change::Added(line.clone()));
        }
    }
    by_address
        .into_iter()
        .map(|(address, changes)| CollectionChange {
            address,
            new_collection: None,
            changes,
        })
        .collect()
}

/// `codescout box changes [--since YYYY-MM-DD]`: `args` are the words after the key. It shows the
/// entries that differ from what `session` saw when it last ran `changes`, then stores the new
/// baseline; `--since` shows entries by date and stores nothing. A refusal is a `NOT DONE`
/// outcome; the error is a failed read of the state folder that no outcome can describe.
pub(super) fn run(root: &Path, args: &[String], json: bool, session: &Session) -> Result<Outcome> {
    let (args, json) = read::without_json(args, json);
    let since = match parse_since(&args) {
        Ok(since) => since,
        Err(reason) => return Ok(super::not_done(json, &reason)),
    };
    if let Some(date) = since {
        let reading = read_boxes(root);
        let changed = since_changes(&reading, date);
        let label = date.format("%Y-%m-%d").to_string();
        let stdout = if json {
            render_json(&label, &reading, &changed, &[("note", json!(SINCE_NOTE))])
        } else {
            let mut text = render_text(
                &format!("since {label}"),
                &format!("no entries created or moved since {label}"),
                &reading,
                &changed,
            );
            text.push_str(SINCE_NOTE);
            text.push('\n');
            text
        };
        return Ok(Outcome { code: 0, stdout });
    }
    let Some(id) = usable_id(session) else {
        return Ok(super::not_done(json, NO_SESSION));
    };
    let path = match seen_path(root, id) {
        Ok(path) => path,
        Err(e) => return Ok(super::not_done(json, &e.to_string())),
    };
    let existed = path.symlink_metadata().is_ok();
    let reading = read_boxes(root);
    let taken = stamp();
    let (since, changed, first, now) = match load(root, id) {
        Some(old) => {
            let now = carried(&old.collections, &reading);
            let changed = diff(&old.collections, &now, &reading.lines);
            (old.taken, changed, None, now)
        }
        None => {
            let first = if existed { RESTARTED } else { TAKEN };
            (
                taken.clone(),
                Vec::new(),
                Some(first),
                reading.snapshot.clone(),
            )
        }
    };
    let stored = store(
        root,
        id,
        &Stored {
            taken,
            collections: now,
        },
    );
    let stdout = match first {
        Some(_) if json => render_json(
            &since,
            &reading,
            &changed,
            &[(
                "baseline",
                json!(if existed { "restarted" } else { "taken" }),
            )],
        ),
        Some(first) => format!(
            "{first}\nbaseline now {since} ({})\n",
            scope(&reading, true)
        ),
        None if json => render_json(&since, &reading, &changed, &[]),
        None => render_text(
            &format!("changes since {since}"),
            &format!("no changes since {since}"),
            &reading,
            &changed,
        ),
    };
    let out = Outcome { code: 0, stdout };
    Ok(match stored {
        Ok(()) => out,
        Err(e) => read::with_notes(
            out,
            &[format!("the baseline could not be updated: {e:#}")],
            json,
        ),
    })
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
    fn read_boxes_holds_the_created_and_status_since_dates_of_each_entry() {
        let r = Repo::new();
        r.ledger("k");
        r.write(
            "docs/boxes/k/k/e.md",
            "---\nentry_kind: f\ntitle: T\nstatus: fixed\nstatus_since: 2026-12-03\ncreated: 2026-10-01\n---\nbody\n",
        );
        let got = read_boxes(r.path());
        let day = |y, m, d| chrono::NaiveDate::from_ymd_opt(y, m, d).unwrap();
        assert_eq!(
            got.dates[&("k/k".to_string(), "e".to_string())],
            (day(2026, 10, 1), day(2026, 12, 3))
        );
        let from_dates: BTreeSet<_> = got.dates.keys().cloned().collect();
        let from_lines: BTreeSet<_> = got.lines.keys().cloned().collect();
        assert_eq!(from_dates, from_lines, "one pair of dates per read entry");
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

    fn stored(taken: &str) -> Stored {
        Stored {
            taken: taken.into(),
            collections: snap(&[
                ("k/k", &[("one", "open", "aaaa"), ("two", "fixed", "bbbb")]),
                ("m/m", &[]),
            ]),
        }
    }

    /// Set the mtime of the baseline of `session` to `days` days ago.
    fn age(root: &Path, session: &str, days: u64) {
        let when = SystemTime::now() - Duration::from_secs(days * 24 * 60 * 60);
        filetime::set_file_mtime(
            seen_path(root, session).unwrap(),
            filetime::FileTime::from_system_time(when),
        )
        .unwrap();
    }

    #[test]
    fn store_then_load_round_trips() {
        let dir = tempfile::tempdir().unwrap();
        let want = stored("2026-12-15T09:30:00Z");
        store(dir.path(), "s1", &want).unwrap();
        assert_eq!(load(dir.path(), "s1"), Some(want.clone()));
        assert_eq!(load(dir.path(), "s2"), None, "another session has none");
        let again = stored("2026-12-16T10:00:00Z");
        store(dir.path(), "s1", &again).unwrap();
        assert_eq!(load(dir.path(), "s1"), Some(again), "a store replaces");
        assert!(
            dir.path().join(SEEN_DIR).join(".gitignore").is_file(),
            "git ignores the folder"
        );
        let mut files: Vec<_> = std::fs::read_dir(dir.path().join(SEEN_DIR))
            .unwrap()
            .map(|e| e.unwrap().file_name().into_string().unwrap())
            .collect();
        files.sort();
        assert_eq!(files, [".gitignore", "s1.json"], "no staging file is left");
    }

    #[test]
    fn the_state_file_has_one_known_shape() {
        let dir = tempfile::tempdir().unwrap();
        store(dir.path(), "s1", &stored("2026-12-15T09:30:00Z")).unwrap();
        let text = std::fs::read_to_string(seen_path(dir.path(), "s1").unwrap()).unwrap();
        let got: serde_json::Value = serde_json::from_str(&text).unwrap();
        assert_eq!(
            got,
            serde_json::json!({
                "taken": "2026-12-15T09:30:00Z",
                "collections": {
                    "k/k": {
                        "one": {"status": "open", "hash": "aaaa"},
                        "two": {"status": "fixed", "hash": "bbbb"}
                    },
                    "m/m": {}
                }
            })
        );
    }

    #[test]
    fn seen_dir_sits_beside_the_state_folder_in_the_box_folder() {
        assert_eq!(
            SEEN_DIR,
            format!("{}/seen", crate::cli::boxes::names::BOX_DIR)
        );
        assert_eq!(
            seen_path(Path::new("/r"), "s1").unwrap(),
            Path::new("/r/.codescout/box/seen/s1.json")
        );
    }

    #[test]
    fn the_baseline_folder_is_not_a_box_key_namespace_folder() {
        use crate::cli::boxes::names::STATE_DIR;
        let r = Repo::new();
        r.ledger("k");
        r.entry_with("k", "one", "First", "open", "2026-11-10", false);
        store(r.path(), "s1", &stored("2026-12-15T09:30:00Z")).unwrap();
        assert!(r.path().join(SEEN_DIR).is_dir());
        assert!(
            !seen_path(r.path(), "s1")
                .unwrap()
                .starts_with(r.path().join(STATE_DIR)),
            "a folder of `state/` is read as the state of a box key"
        );
        // The root view lists each plain folder of `state/` that no live box holds as missing.
        let today = chrono::NaiveDate::from_ymd_opt(2026, 12, 15).unwrap();
        let out = crate::cli::boxes::open::open_root_in(
            r.path(),
            Err("no binary in a unit test"),
            today,
            true,
            None,
        )
        .unwrap();
        let view: serde_json::Value = serde_json::from_str(&out.stdout).unwrap();
        assert_eq!(
            view["missing_boxes"],
            serde_json::json!([]),
            "the baseline folder is no missing box: {view}"
        );
    }

    #[test]
    fn a_corrupt_file_loads_as_none() {
        let dir = tempfile::tempdir().unwrap();
        for (i, text) in [
            "",
            "not json",
            "{\"taken\": \"x\"}",
            "{\"taken\": 1, \"collections\": {}}",
            "{\"taken\": \"x\", \"collections\": {\"a\": {\"e\": {\"status\": \"s\"}}}}",
            "[1, 2",
        ]
        .into_iter()
        .enumerate()
        {
            let session = format!("s{i}");
            let path = seen_path(dir.path(), &session).unwrap();
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(&path, text).unwrap();
            assert_eq!(load(dir.path(), &session), None, "{text:?}");
        }
        // A file that is not a regular file cannot be read either.
        let folder = seen_path(dir.path(), "dir").unwrap();
        std::fs::create_dir_all(&folder).unwrap();
        assert_eq!(load(dir.path(), "dir"), None);
        // A corrupt baseline is replaced by the next store.
        let want = stored("2026-12-15T09:30:00Z");
        store(dir.path(), "s1", &want).unwrap();
        assert_eq!(load(dir.path(), "s1"), Some(want));
    }

    #[test]
    fn a_session_name_with_a_slash_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        for bad in ["a/b", "../x", "a\\b", "", ".", "..", "a\0b"] {
            assert!(seen_path(dir.path(), bad).is_err(), "{bad:?}");
            assert!(
                store(dir.path(), bad, &stored("2026-12-15T09:30:00Z")).is_err(),
                "{bad:?}"
            );
            assert_eq!(load(dir.path(), bad), None, "{bad:?}");
        }
        assert!(
            !dir.path().join(".codescout").exists(),
            "a refused name writes nothing"
        );
    }

    #[test]
    fn store_removes_files_older_than_14_days_and_keeps_newer_ones() {
        let dir = tempfile::tempdir().unwrap();
        let s = stored("2026-12-15T09:30:00Z");
        for session in ["old", "fresh", "ancient"] {
            store(dir.path(), session, &s).unwrap();
        }
        age(dir.path(), "old", 15);
        age(dir.path(), "fresh", 13);
        age(dir.path(), "ancient", 40);
        // A file of the folder that is no baseline stays, however old.
        let keep = dir.path().join(SEEN_DIR).join("notes.txt");
        std::fs::write(&keep, "x").unwrap();
        filetime::set_file_mtime(&keep, filetime::FileTime::from_unix_time(1000, 0)).unwrap();
        let gitignore = dir.path().join(SEEN_DIR).join(".gitignore");
        filetime::set_file_mtime(&gitignore, filetime::FileTime::from_unix_time(1000, 0)).unwrap();
        store(dir.path(), "now", &s).unwrap();
        assert_eq!(load(dir.path(), "old"), None, "15 days old is removed");
        assert_eq!(load(dir.path(), "ancient"), None, "40 days old is removed");
        assert_eq!(load(dir.path(), "fresh"), Some(s.clone()), "13 days stays");
        assert_eq!(load(dir.path(), "now"), Some(s));
        assert!(keep.is_file(), "a file that is no baseline stays");
        assert!(gitignore.is_file(), "the .gitignore stays");
    }
}
