//! The facts of an anchored entry that a box verb is about to edit, and the `entry` object the
//! usage row of that run carries. The snapshot is taken before the verb runs; the object is built
//! after it. Both are best effort: a failure to read gives `None` and the row stays as it was.

use std::path::Path;

use serde_json::{json, Value};

use super::read::{resolve, rows};
use crate::librarian::lifecycle::anchor::AnchorTarget;
use crate::librarian::lifecycle::collection::load_collection_lenient;
use crate::librarian::lifecycle::entry::EntryMeta;
use crate::librarian::lifecycle::timeline::anchor_reasons;
use crate::librarian::lifecycle::timeline::load::{hash_in_worktree, AnchorState};

/// The verbs that edit an entry and so carry an `entry` object in their usage row. `add` is not
/// one of them.
pub(super) const FACT_VERBS: [&str; 5] = ["edit", "now", "reaffirm", "close", "supersede"];

/// What the entry was before the verb ran. It holds the box key and the entry key, so that
/// [`object`] finds the same entry again.
pub(super) struct Snapshot {
    box_key: String,
    key: String,
    kind: String,
    status: String,
    anchors: &'static str,
}

/// `none` for an entry without anchors, `stale` when an anchor changed or its target is gone,
/// else `fresh`.
fn anchors_state(meta: &EntryMeta, hash: &dyn Fn(&AnchorTarget) -> AnchorState) -> &'static str {
    if meta.anchors.is_empty() {
        "none"
    } else if anchor_reasons(meta, hash).is_empty() {
        "fresh"
    } else {
        "stale"
    }
}

/// The snapshot of the entry a run of the verb in `input` (the object [`super::usage_input`]
/// builds: `key`, `verb`, `args`) is about to edit. `None` unless the verb is in [`FACT_VERBS`],
/// the box loads, the verb's own parser names one entry in its arguments (a flag or a JSON object
/// may come before it), and the kind of that entry is one the box anchors. The arguments are those
/// of the row, so an argument of more than 1,000 characters is cut, and a run of more than 64
/// arguments is cut after the 64th.
pub(super) fn before(root: &Path, input: &Value) -> Option<Snapshot> {
    let verb = input["verb"].as_str()?;
    if !FACT_VERBS.contains(&verb) {
        return None;
    }
    let box_key = input["key"].as_str()?;
    let args: Vec<String> = input["args"]
        .as_array()?
        .iter()
        .filter_map(|a| a.as_str().map(str::to_string))
        .collect();
    let wanted = super::write::entry_word(verb, &args)?;
    let loaded = load_collection_lenient(root, box_key).ok()?;
    let all = rows(&loaded);
    let row = resolve(&all, &wanted, box_key).ok()?;
    let meta = &row.node.meta;
    if !loaded
        .node()
        .schema
        .anchored()
        .contains(&meta.entry_kind.as_str())
    {
        return None;
    }
    Some(Snapshot {
        box_key: box_key.to_string(),
        key: row.node.key.to_string(),
        kind: meta.entry_kind.clone(),
        status: meta.status.clone(),
        anchors: anchors_state(meta, &|t| hash_in_worktree(root, t)),
    })
}

/// The `entry` object of the usage row: the kind, the status and the anchor state before the run
/// (`before`), and the status and the anchor state after it, read again. The after values are
/// `null` when the entry is not found in its box any more.
pub(super) fn object(root: &Path, before: &Snapshot) -> Value {
    let after = load_collection_lenient(root, &before.box_key)
        .ok()
        .and_then(|loaded| {
            loaded
                .node()
                .entries
                .iter()
                .find(|e| e.key.to_string() == before.key)
                .map(|e| {
                    (
                        e.meta.status.clone(),
                        anchors_state(&e.meta, &|t| hash_in_worktree(root, t)),
                    )
                })
        });
    json!({
        "kind": before.kind,
        "status_from": before.status,
        "status_to": after.as_ref().map(|(status, _)| status),
        "anchors_before": before.anchors,
        "anchors_after": after.as_ref().map(|(_, anchors)| anchors),
    })
}

#[cfg(test)]
mod tests {
    use super::super::tests::Repo;
    use super::*;
    use crate::librarian::lifecycle::anchor::{hash_text, parse_target, target_text};
    use serde_json::json;

    const SRC: &str = "pub fn alpha() {}\n";
    const LAW: &str = "docs/boxes/l/l/2026-11-01-keep-it.md";

    /// The hash of the whole file `src/a.rs` as `SRC` holds it.
    fn fresh_hash() -> String {
        hash_text(&target_text(SRC, &parse_target("src/a.rs").unwrap()).unwrap())
    }

    /// The text of a law entry with the given status and, when `anchor` is `Some`, one anchor.
    fn law_text(status: &str, anchor: Option<&str>) -> String {
        let anchors = anchor
            .map(|hash| format!("anchors:\n  - \"src/a.rs sha256:{hash}\"\n"))
            .unwrap_or_default();
        format!(
            "---\nentry_kind: law\ntitle: Keep it\nstatus: {status}\nstatus_since: 2026-11-01\ncreated: 2026-11-01\n{anchors}---\nBody.\n"
        )
    }

    /// The box `l`: its readme anchors `law` and declares `note` as a second, unanchored kind.
    fn repo(anchor: Option<&str>) -> Repo {
        let r = Repo::new();
        r.write("src/a.rs", SRC);
        r.write(
            "docs/boxes/l/l/readme.md",
            "---\ntitle: L\nlifetime: ledger\nentry_kinds: [law, note]\nanchored_kinds: [law]\nstatuses: {new: open, in-force: deferred, dropped: terminal}\ninitial_status: new\n---\nThe readme.\n",
        );
        r.write(LAW, &law_text("new", anchor));
        r.write(
            "docs/boxes/l/l/2026-11-01-a-note.md",
            "---\nentry_kind: note\ntitle: A note\nstatus: new\nstatus_since: 2026-11-01\ncreated: 2026-11-01\n---\nBody.\n",
        );
        r
    }

    fn input(verb: &str, entry: &str) -> Value {
        json!({"key": "l", "verb": verb, "args": [entry, "--old", "a", "--new", "b"]})
    }

    #[test]
    fn before_reads_kind_status_and_a_stale_anchor() {
        let r = repo(Some(&"a".repeat(64)));
        let s = before(r.path(), &input("edit", "keep-it")).expect("a law is anchored in l");
        assert_eq!(s.kind, "law");
        assert_eq!(s.status, "new");
        assert_eq!(s.anchors, "stale");
    }

    #[test]
    fn before_says_fresh_when_the_anchor_hash_matches_the_file() {
        let r = repo(Some(&fresh_hash()));
        let s = before(r.path(), &input("edit", "keep-it")).unwrap();
        assert_eq!(s.anchors, "fresh");
    }

    #[test]
    fn before_says_none_for_a_law_without_anchors() {
        let r = repo(None);
        let s = before(r.path(), &input("edit", "keep-it")).unwrap();
        assert_eq!(s.anchors, "none");
    }

    #[test]
    fn a_gone_anchor_target_counts_as_stale() {
        let r = repo(Some(&fresh_hash()));
        std::fs::remove_file(r.path().join("src/a.rs")).unwrap();
        let s = before(r.path(), &input("edit", "keep-it")).unwrap();
        assert_eq!(s.anchors, "stale");
    }

    #[test]
    fn before_is_none_for_a_kind_the_box_does_not_anchor() {
        let r = repo(None);
        assert!(before(r.path(), &input("edit", "a-note")).is_none());
    }

    #[test]
    fn before_is_none_for_a_verb_outside_the_list_and_for_an_unknown_entry() {
        let r = repo(None);
        assert!(before(r.path(), &input("show", "keep-it")).is_none());
        assert!(before(r.path(), &input("edit", "zzz-no-such-entry")).is_none());
        let no_key = json!({"key": null, "verb": "edit", "args": ["keep-it"]});
        assert!(before(r.path(), &no_key).is_none());
    }

    /// The box `l` with two laws: `keep-it`, anchored and fresh, and `The old format stays`, anchored
    /// and stale. The word `old` is in the title of the second one only.
    fn repo_with_a_second_law() -> Repo {
        let r = repo(Some(&fresh_hash()));
        r.write(
            "docs/boxes/l/l/2026-11-02-old-format.md",
            &law_text("new", Some(&"b".repeat(64)))
                .replace("title: Keep it", "title: The old format stays"),
        );
        r
    }

    fn input_with(verb: &str, args: &[&str]) -> Value {
        json!({"key": "l", "verb": verb, "args": args})
    }

    #[test]
    fn before_reads_the_entry_the_verb_reads_when_a_flag_comes_first() {
        let r = repo_with_a_second_law();
        let args = ["--old", "x", "--new", "y", "keep-it"];
        let s = before(r.path(), &input_with("edit", &args)).expect("keep-it is the entry");
        assert_eq!(s.key, "2026-11-01-keep-it");
        assert_eq!(s.anchors, "fresh");
    }

    #[test]
    fn before_finds_the_entry_of_close_when_the_text_flag_comes_first() {
        let r = repo(None);
        let args = ["--text", "reason", "-", "keep-it", "dropped"];
        let s = before(r.path(), &input_with("close", &args)).expect("keep-it is the entry");
        assert_eq!(s.key, "2026-11-01-keep-it");
        assert_eq!(s.status, "new");
    }

    #[test]
    fn before_finds_the_entry_when_a_json_object_comes_first() {
        let r = repo(None);
        let args = [r#"{"status":"new"}"#, "keep-it"];
        let s = before(r.path(), &input_with("edit", &args)).expect("keep-it is the entry");
        assert_eq!(s.key, "2026-11-01-keep-it");
    }

    #[test]
    fn before_finds_the_entry_of_reaffirm_and_supersede_when_a_flag_comes_first() {
        let r = repo(None);
        let reaffirm = ["--anchor", "src/a.rs", "keep-it"];
        let s =
            before(r.path(), &input_with("reaffirm", &reaffirm)).expect("reaffirm names keep-it");
        assert_eq!(s.key, "2026-11-01-keep-it");
        let supersede = ["--title", "A newer rule", "keep-it"];
        let s = before(r.path(), &input_with("supersede", &supersede))
            .expect("supersede names keep-it");
        assert_eq!(s.key, "2026-11-01-keep-it");
    }

    #[test]
    fn object_has_exactly_the_five_keys_and_the_status_after_the_run() {
        let r = repo(Some(&"a".repeat(64)));
        let s = before(r.path(), &input("edit", "keep-it")).unwrap();
        r.write(LAW, &law_text("in-force", Some(&fresh_hash())));
        let v = object(r.path(), &s);
        let mut keys: Vec<&str> = v.as_object().unwrap().keys().map(String::as_str).collect();
        keys.sort_unstable();
        assert_eq!(
            keys,
            [
                "anchors_after",
                "anchors_before",
                "kind",
                "status_from",
                "status_to"
            ]
        );
        assert_eq!(
            v,
            json!({
                "kind": "law",
                "status_from": "new",
                "status_to": "in-force",
                "anchors_before": "stale",
                "anchors_after": "fresh"
            })
        );
    }

    #[test]
    fn object_has_null_after_values_when_the_entry_is_gone() {
        let r = repo(None);
        let s = before(r.path(), &input("edit", "keep-it")).unwrap();
        std::fs::remove_file(r.path().join(LAW)).unwrap();
        let v = object(r.path(), &s);
        assert_eq!(v["status_to"], Value::Null);
        assert_eq!(v["anchors_after"], Value::Null);
        assert_eq!(v["status_from"], json!("new"));
        assert_eq!(v["anchors_before"], json!("none"));
    }
}
