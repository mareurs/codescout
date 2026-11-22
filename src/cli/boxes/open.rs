//! The two views of `codescout box`: the root box and the box of one collection.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::path::Path;
use std::process::{Command, Stdio};

use anyhow::{anyhow, Result};
use chrono::NaiveDate;
use serde_json::{json, Value};

use super::end;
use super::names::{folders, plain_name, script, shadowed, verbs, Verb, SCRIPTS_DIR, STATE_DIR};
use super::read::{clipped_to, UNREAD_PATH_CLIP};
use crate::cli::hot_view::{self, HotViewArgs, Outcome};
use crate::librarian::frontmatter;
use crate::librarian::identity::key::is_folder_index;
use crate::librarian::identity::repo_name;
use crate::librarian::lifecycle::collection::{load_collection_lenient, CollectionLoadError};
use crate::librarian::lifecycle::hot_view::hot_view as build_hot_view;
use crate::librarian::lifecycle::layout::{Lifecycle, TRACKERS_DIR};
use crate::librarian::lifecycle::schema::StatusClass;
use crate::util::git_env::GIT_REDIRECTING_ENV;

/// The index of the root box, repo-relative.
pub const ROOT_INDEX: &str = ".codescout/harness.md";
const MEMORIES_DIR: &str = ".codescout/memories";

fn lifecycle_word(l: Lifecycle) -> &'static str {
    match l {
        Lifecycle::Ledger => "ledger",
        Lifecycle::Stream => "stream",
        Lifecycle::Temp => "temp",
    }
}

/// The word a schema uses for the status class `c`.
fn class_word(c: StatusClass) -> &'static str {
    match c {
        StatusClass::Open => "open",
        StatusClass::Blocked => "blocked",
        StatusClass::Deferred => "deferred",
        StatusClass::Terminal => "terminal",
    }
}

fn verb_json(v: &Verb) -> Value {
    json!({"name": v.name, "description": v.description})
}

/// `<label>:` and one `- <name>: <description>` line per verb; `<label>: none` when there are
/// none. An empty description leaves no trailing space.
fn verb_lines(label: &str, list: &[Verb]) -> String {
    if list.is_empty() {
        return format!("{label}: none\n");
    }
    let mut out = format!("{label}:\n");
    for v in list {
        if v.description.is_empty() {
            let _ = writeln!(out, "- {}:", v.name);
        } else {
            let _ = writeln!(out, "- {}: {}", v.name, v.description);
        }
    }
    out
}

/// The body of the readme of the collection folder `dir` (repo-relative), frontmatter removed.
fn readme_body(root: &Path, dir: &str) -> Result<String> {
    let mut names: Vec<String> = std::fs::read_dir(root.join(dir))?
        .flatten()
        .filter(|e| e.file_type().is_ok_and(|t| !t.is_dir()))
        .filter_map(|e| e.file_name().to_str().map(str::to_string))
        .filter(|n| is_folder_index(n))
        .collect();
    names.sort();
    let name = names
        .first()
        .ok_or_else(|| anyhow!("{dir} has no readme"))?;
    let text = std::fs::read_to_string(root.join(dir).join(name))?;
    Ok(match frontmatter::parse(&text) {
        Ok((_, body)) => body.trim().to_string(),
        Err(_) => text.trim().to_string(),
    })
}

/// What the open view adds to the description of a box's `check.py`.
const AFTER_CHECK: &str = "(runs after the core check)";

/// The own verbs of the box `key` as the open view lists them, sorted by name: its verbs, and its
/// `check.py`, which the core `check` runs after its findings (`true` marks it).
fn own_verbs(root: &Path, key: &str) -> Vec<(Verb, bool)> {
    let mut list: Vec<(Verb, bool)> = verbs(root, Some(key))
        .into_iter()
        .map(|v| (v, false))
        .chain(script(root, Some(key), "check").map(|v| (v, true)))
        .collect();
    list.sort_by(|a, b| a.0.name.cmp(&b.0.name));
    list
}

/// Open the box of the collection `key`: what the box declares (its title, kinds, fields and
/// statuses), its own verbs (its `check.py` among them, marked as running after the core `check`)
/// and the scripts a core verb shadows, the hot view as `codescout
/// hot-view` prints it, then the readme body. An error is a `NOT SHOWN` reason. The line or card of
/// the core that comes first is the caller's.
pub fn open_box(root: &Path, key: &str, today: NaiveDate, json: bool) -> Result<Outcome> {
    plain_name(key).map_err(|e| anyhow!(e))?;
    let loaded = load_collection_lenient(root, key)?;
    let readme = readme_body(root, &loaded.dir)?;
    let hot = hot_view::evaluate_without_unread_note(
        &HotViewArgs {
            collection: key.to_string(),
            project: Some(root.to_path_buf()),
            json,
        },
        root,
        today,
    );
    if hot.code != 0 {
        return Ok(hot);
    }
    let schema = loaded.schema();
    let list = own_verbs(root, key);
    let shadowed = shadowed(root, key);
    let fields: Vec<&str> = schema.fields.keys().map(String::as_str).collect();
    // Only a box whose readme declares the kind reads the repository's files for the line.
    let decisions = schema
        .entry_kinds
        .iter()
        .any(|kind| kind == "decision")
        .then(|| super::timeline::box_decision_counts(root, &loaded.dir))
        .flatten();
    let pend = super::pending::read(root);
    let stdout = if json {
        let hot: Value = serde_json::from_str(&hot.stdout)?;
        let statuses: serde_json::Map<String, Value> = schema
            .statuses
            .iter()
            .map(|(name, class)| (name.clone(), json!(class_word(*class))))
            .collect();
        let mut value = json!({
            "shown": true,
            "key": key,
            "schema": {
                "title": schema.title,
                "kinds": schema.entry_kinds,
                "fields": fields,
                "statuses": statuses,
                "initial_status": schema.initial_status,
            },
            "verbs": list.iter().map(|(v, after_check)| {
                let mut value = verb_json(v);
                if *after_check {
                    value["runs_after_core_check"] = json!(true);
                }
                value
            }).collect::<Vec<_>>(),
            "shadowed": shadowed,
            "unread": loaded.unread.iter().map(|u| json!({"path": u.rel_path, "reason": u.reason})).collect::<Vec<_>>(),
            "hot_view": hot,
            "readme": readme,
        });
        if let Some((in_force, suspect)) = decisions {
            value["decisions"] = json!({"in_force": in_force, "suspect": suspect});
        }
        pend.box_json(&loaded.dir, &mut value);
        format!("{value}\n")
    } else {
        let mut text = format!(
            "{key} ({}): {}\n",
            lifecycle_word(loaded.lifecycle),
            schema.title
        );
        if !schema.entry_kinds.is_empty() {
            let _ = writeln!(text, "kinds: {}", schema.entry_kinds.join(", "));
        }
        if !fields.is_empty() {
            let _ = writeln!(text, "fields: {}", fields.join(", "));
        }
        let statuses: Vec<String> = schema
            .statuses
            .iter()
            .map(|(name, class)| format!("{name} ({})", class_word(*class)))
            .collect();
        let _ = writeln!(
            text,
            "statuses: {}; a new entry starts as {}",
            statuses.join(", "),
            schema.initial_status
        );
        if let Some((in_force, suspect)) = decisions {
            let _ = writeln!(
                text,
                "decisions: {in_force} in force, {suspect} suspect (codescout box {key} decisions)"
            );
        }
        if !loaded.unread.is_empty() {
            let paths: Vec<String> = loaded
                .unread
                .iter()
                .map(|u| clipped_to(&u.rel_path, UNREAD_PATH_CLIP))
                .collect();
            let _ = writeln!(
                text,
                "{} not read: {}",
                count_files(paths.len()),
                paths.join(", ")
            );
        }
        let lines: Vec<Verb> = list
            .iter()
            .map(
                |(v, after_check)| match (after_check, v.description.is_empty()) {
                    (false, _) => v.clone(),
                    (true, true) => Verb {
                        description: AFTER_CHECK.to_string(),
                        ..v.clone()
                    },
                    (true, false) => Verb {
                        description: format!("{} {AFTER_CHECK}", v.description),
                        ..v.clone()
                    },
                },
            )
            .collect();
        text.push_str(&verb_lines("own verbs", &lines));
        if !shadowed.is_empty() {
            let _ = writeln!(text, "shadowed scripts, never run: {}", shadowed.join(", "));
        }
        text.push('\n');
        text.push_str(&hot.stdout);
        if !text.ends_with('\n') {
            text.push('\n');
        }
        if !readme.is_empty() {
            text.push('\n');
            text.push_str(&readme);
            text.push('\n');
        }
        text.push_str(&pend.box_text(&loaded.dir));
        text
    };
    Ok(Outcome { code: 0, stdout })
}

/// What `git` says in `root`, one trimmed output, or `None` when it cannot say. `git` gets the
/// environment of this process without [`GIT_REDIRECTING_ENV`]: a hook exports `GIT_INDEX_FILE`,
/// and the report is about the repository at `root`, not about what an exported variable points at.
pub(super) fn git(root: &Path, args: &[&str]) -> Option<String> {
    let out = git_command(root, args)
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .ok()?;
    out.status
        .success()
        .then(|| String::from_utf8_lossy(&out.stdout).trim().to_string())
}

/// `git --no-optional-locks -C <root> <args>` with [`GIT_REDIRECTING_ENV`] removed: the one place
/// `git` builds its command, so a test can inspect it without touching the process environment.
fn git_command(root: &Path, args: &[&str]) -> Command {
    let mut cmd = Command::new("git");
    cmd.arg("--no-optional-locks")
        .arg("-C")
        .arg(root)
        .args(args);
    for var in GIT_REDIRECTING_ENV {
        cmd.env_remove(var);
    }
    cmd
}

/// What `codescout py status` says, as the text after `python environment: `. Asks `exe`, which
/// is the `codescout` binary (a unit test passes a path that is not one). The status call builds
/// no environment.
fn python_status(exe: &Path, root: &Path) -> std::result::Result<String, String> {
    let out = Command::new(exe)
        .arg("py")
        .arg("--project")
        .arg(root)
        .args(["status", "--json"])
        .stdin(Stdio::null())
        .output()
        .map_err(|e| format!("cannot start {}: {e}", exe.display()))?;
    if !out.status.success() {
        return Err(match out.status.code() {
            Some(c) => format!("`codescout py status` exited {c}"),
            None => "`codescout py status` was stopped by a signal".to_string(),
        });
    }
    let v: Value = serde_json::from_slice(&out.stdout)
        .map_err(|e| format!("`codescout py status` gave no JSON: {e}"))?;
    let python = v["python"].as_str().unwrap_or("no interpreter");
    let current = if v["current"].as_bool() == Some(true) {
        "current"
    } else {
        "not current"
    };
    let installer = v["installer"].as_str().unwrap_or("unknown");
    Ok(format!("{python}, {current}, installer {installer}"))
}

/// The `python environment:` line for the root box. It never fails: a spawn problem reads
/// `python environment: unknown (<reason>)`.
pub fn python_line(exe: &Path, root: &Path) -> String {
    match python_status(exe, root) {
        Ok(text) => format!("python environment: {text}"),
        Err(reason) => format!(
            "python environment: unknown ({})",
            reason.replace('\n', " ")
        ),
    }
}

/// The count of `.md` topics below `.codescout/memories/`.
fn memory_topics(root: &Path) -> usize {
    fn walk(dir: &Path) -> usize {
        let Ok(read) = std::fs::read_dir(dir) else {
            return 0;
        };
        read.flatten()
            .map(|e| {
                let p = e.path();
                match e.file_type() {
                    Ok(t) if t.is_dir() => walk(&p),
                    Ok(t) if t.is_file() && p.extension().is_some_and(|x| x == "md") => 1,
                    _ => 0,
                }
            })
            .sum()
    }
    walk(&root.join(MEMORIES_DIR))
}

/// One collection of the root listing.
struct CollectionLine {
    key: String,
    lifecycle: &'static str,
    /// The count of hot entries; `None` when the collection has no hot view (archived) or could
    /// not be loaded.
    hot: Option<usize>,
    /// Why it could not be loaded.
    problem: Option<String>,
    /// How many entry files of it could not be read; the rest of it loaded.
    unread: usize,
    /// What the root report says of a live stream ([`end::stream_view`]); `None` for the others.
    stream: Option<end::StreamView>,
}

/// `1 file`, `2 files`.
fn count_files(n: usize) -> String {
    format!("{n} {}", if n == 1 { "file" } else { "files" })
}

/// Every live collection, by key. A folder with no readme is no collection and is left out.
fn collections(root: &Path, today: NaiveDate) -> Vec<CollectionLine> {
    let mut keys = BTreeSet::new();
    for lc in [Lifecycle::Ledger, Lifecycle::Stream, Lifecycle::Temp] {
        for name in folders(root, &format!("{TRACKERS_DIR}/{}", lc.dir_name())) {
            keys.insert(name);
        }
    }
    let mut out = Vec::new();
    for key in keys {
        match load_collection_lenient(root, &key) {
            Ok(loaded) => out.push(CollectionLine {
                stream: end::stream_view(root, &loaded),
                hot: build_hot_view(&loaded, today, &BTreeMap::new())
                    .ok()
                    .map(|v| v.hot),
                lifecycle: lifecycle_word(loaded.lifecycle),
                unread: loaded.unread.len(),
                key,
                problem: None,
            }),
            Err(CollectionLoadError::NotFound(_) | CollectionLoadError::BadKey(_)) => {}
            Err(e) => out.push(CollectionLine {
                lifecycle: "unknown",
                hot: None,
                unread: 0,
                stream: None,
                problem: Some(hot_view::one_line(&anyhow!(e))),
                key,
            }),
        }
    }
    out
}

/// A stream with open entries and no commit on its folder for longer than its `stale_after`.
struct Stalled {
    key: String,
    open: usize,
    days: i64,
}

/// The streams of `cols` that are stalled, in key order. A stream with no `stale_after`, no open entry
/// or no commit on its folder (git cannot say how long it has been quiet) is not listed.
fn stalled_streams(root: &Path, today: NaiveDate, cols: &[CollectionLine]) -> Vec<Stalled> {
    cols.iter()
        .filter_map(|c| {
            let view = c.stream.as_ref()?;
            let limit = i64::from(view.stale_after?);
            (view.open > 0).then_some(())?;
            let days = end::quiet_days(root, today, &c.key)?;
            (days > limit).then(|| Stalled {
                key: c.key.clone(),
                open: view.open,
                days,
            })
        })
        .collect()
}

/// The folders of `.codescout/scripts/` and `.codescout/state/` whose box is not a collection,
/// as repo-relative paths, scripts first. The folder of the batched records
/// ([`batch::BATCH_DIR`]) belongs to no box and is never listed.
fn missing_boxes(root: &Path, live: &BTreeSet<&str>) -> Vec<String> {
    [SCRIPTS_DIR, STATE_DIR]
        .iter()
        .flat_map(|base| {
            folders(root, base)
                .into_iter()
                .filter(|n| !live.contains(n.as_str()))
                .map(move |n| format!("{base}/{n}"))
        })
        .filter(|path| path != super::batch::BATCH_DIR)
        .collect()
}

/// Open the root box: the index, the state of the checkout, the collections, the root verbs, the
/// memory topics and the folders whose box is gone. `exe` is the `codescout` binary asked for the
/// Python environment (`Err` carries why there is none).
pub fn open_root(
    root: &Path,
    exe: std::result::Result<&Path, &str>,
    today: NaiveDate,
    json: bool,
) -> Result<Outcome> {
    let index = std::fs::read_to_string(root.join(ROOT_INDEX)).ok();
    let repository = repo_name::read(root)
        .ok()
        .flatten()
        .unwrap_or_else(|| repo_name::suggest(root))
        .to_string();
    let branch = git(root, &["rev-parse", "--abbrev-ref", "HEAD"]).unwrap_or("unknown".into());
    let head = git(root, &["rev-parse", "--short", "HEAD"]).unwrap_or("unknown".into());
    let dirty = git(root, &["status", "--porcelain"]).map(|s| s.lines().count());
    let python = match exe {
        Ok(exe) => python_line(exe, root),
        Err(reason) => format!("python environment: unknown ({reason})"),
    };
    let os = format!("{} {}", std::env::consts::OS, std::env::consts::ARCH);
    let version = env!("CARGO_PKG_VERSION");
    let cols = collections(root, today);
    let can_end: Vec<&str> = cols
        .iter()
        .filter(|c| c.stream.as_ref().is_some_and(|s| s.can_end))
        .map(|c| c.key.as_str())
        .collect();
    let stalled = stalled_streams(root, today, &cols);
    let live: BTreeSet<&str> = cols.iter().map(|c| c.key.as_str()).collect();
    let root_verbs = verbs(root, None);
    let topics = memory_topics(root);
    let missing = missing_boxes(root, &live);
    let pend = super::pending::read(root);

    let stdout = if json {
        let mut value = json!({
            "shown": true,
            "index": index,
            "repository": repository,
            "branch": branch,
            "head": head,
            "dirty_paths": dirty,
            "version": version,
            "python_environment": python.strip_prefix("python environment: ").unwrap_or(&python),
            "os": os,
            "collections": cols.iter().map(|c| json!({
                "key": c.key,
                "lifecycle": c.lifecycle,
                "hot": c.hot,
                "problem": c.problem,
                "unread": c.unread,
            })).collect::<Vec<_>>(),
            "can_end": can_end,
            "stalled": stalled.iter().map(|s| json!({"key": s.key, "open": s.open, "days": s.days})).collect::<Vec<_>>(),
            "root_verbs": root_verbs.iter().map(verb_json).collect::<Vec<_>>(),
            "memory_topics": topics,
            "missing_boxes": missing,
        });
        pend.root_json(&mut value);
        format!("{value}\n")
    } else {
        let mut t = String::new();
        match &index {
            Some(body) => {
                t.push_str(body.trim_end());
                t.push_str("\n\n");
            }
            None => {
                let _ = writeln!(t, "The root index {ROOT_INDEX} is missing.\n");
            }
        }
        let _ = writeln!(t, "repository: {repository}");
        let _ = writeln!(t, "branch: {branch}");
        let _ = writeln!(t, "head: {head}");
        match dirty {
            Some(n) => {
                let _ = writeln!(t, "dirty paths: {n}");
            }
            None => t.push_str("dirty paths: unknown\n"),
        }
        let _ = writeln!(t, "codescout: {version}");
        let _ = writeln!(t, "{python}");
        let _ = writeln!(t, "os: {os}");
        if cols.is_empty() {
            t.push_str("collections: none\n");
        } else {
            t.push_str("collections:\n");
            for c in &cols {
                match (&c.problem, c.hot) {
                    (Some(p), _) => {
                        let _ = writeln!(t, "- {} (cannot be loaded): {p}", c.key);
                    }
                    (None, Some(h)) if c.unread > 0 => {
                        let _ = writeln!(
                            t,
                            "- {} ({}): {h} hot; {} not read",
                            c.key,
                            c.lifecycle,
                            count_files(c.unread)
                        );
                    }
                    (None, Some(h)) => {
                        let _ = writeln!(t, "- {} ({}): {h} hot", c.key, c.lifecycle);
                    }
                    (None, None) => {
                        let _ = writeln!(t, "- {} ({}): archived", c.key, c.lifecycle);
                    }
                }
            }
        }
        if !can_end.is_empty() {
            let _ = writeln!(t, "can end: {}", can_end.join(", "));
        }
        for s in &stalled {
            let _ = writeln!(
                t,
                "stalled: {} ({} open, no commit for {} days)",
                s.key, s.open, s.days
            );
        }
        t.push_str(&verb_lines("root verbs", &root_verbs));
        let _ = writeln!(
            t,
            "memory topics: {topics} (list them with memory(action=\"list\"))"
        );
        for m in &missing {
            let _ = writeln!(
                t,
                "box missing: {m} (no collection with that key has a readme)"
            );
        }
        t.push_str(&pend.root_text());
        t
    };
    Ok(Outcome { code: 0, stdout })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_bytecode_folder_is_not_a_missing_box_and_a_real_one_is() {
        let d = tempfile::tempdir().unwrap();
        for p in [
            ".codescout/scripts/__pycache__",
            ".codescout/state/__pycache__",
            ".codescout/scripts/nobox",
            ".codescout/state/live",
        ] {
            std::fs::create_dir_all(d.path().join(p)).unwrap();
        }
        let live: BTreeSet<&str> = ["live"].into_iter().collect();
        assert_eq!(
            missing_boxes(d.path(), &live),
            [".codescout/scripts/nobox".to_string()]
        );
    }
    // mutation: drop the BATCH_DIR filter from `missing_boxes`; every root view of a checkout with
    // batched records then says `box missing: .codescout/state/batched`.
    #[test]
    fn the_folder_of_the_batched_records_is_not_a_missing_box() {
        let d = tempfile::tempdir().unwrap();
        for p in [super::super::batch::BATCH_DIR, ".codescout/state/lost"] {
            std::fs::create_dir_all(d.path().join(p)).unwrap();
        }
        assert_eq!(
            missing_boxes(d.path(), &BTreeSet::new()),
            [".codescout/state/lost".to_string()]
        );
    }

    #[test]
    fn pycache_is_skipped_in_every_listed_folder() {
        let d = tempfile::tempdir().unwrap();
        let bases = [
            SCRIPTS_DIR.to_string(),
            STATE_DIR.to_string(),
            format!("{TRACKERS_DIR}/ledgers"),
            format!("{TRACKERS_DIR}/streams"),
            format!("{TRACKERS_DIR}/temp"),
        ];
        for base in &bases {
            for name in ["__pycache__", "real"] {
                std::fs::create_dir_all(d.path().join(base).join(name)).unwrap();
            }
        }
        for base in &bases {
            assert_eq!(folders(d.path(), base), ["real".to_string()], "{base}");
        }
    }

    /// The collections of the root listing of a checkout holding `files`, as JSON.
    fn listed(files: &[(&str, &str)]) -> Vec<Value> {
        let d = tempfile::tempdir().unwrap();
        for (rel, text) in files {
            let path = d.path().join(rel);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        }
        let today = NaiveDate::from_ymd_opt(2026, 11, 18).unwrap();
        let out = open_root(d.path(), Err("none"), today, true).unwrap();
        let v: Value = serde_json::from_str(&out.stdout).unwrap();
        v["collections"].as_array().unwrap().clone()
    }

    const STREAM_README: &str = "---\ntitle: S\nentry_kinds: [f]\nstatuses: {open: open, done: terminal}\ninitial_status: open\nexit_when: it ships\n---\n";

    #[test]
    fn a_stream_collection_is_listed_with_its_lifecycle_and_hot_count() {
        let c = listed(&[("docs/trackers/streams/s/readme.md", STREAM_README)]);
        assert_eq!(c.len(), 1, "{c:?}");
        assert_eq!(c[0]["key"], "s");
        assert_eq!(c[0]["lifecycle"], "stream");
        assert_eq!(c[0]["hot"], 0);
        assert!(c[0]["problem"].is_null(), "{c:?}");
    }

    #[test]
    fn a_temp_collection_is_listed_with_its_lifecycle_and_hot_count() {
        let c = listed(&[("docs/trackers/temp/t/readme.md", STREAM_README)]);
        assert_eq!(c.len(), 1, "{c:?}");
        assert_eq!(c[0]["key"], "t");
        assert_eq!(c[0]["lifecycle"], "temp");
        assert_eq!(c[0]["hot"], 0);
        assert!(c[0]["problem"].is_null(), "{c:?}");
    }

    #[test]
    fn a_broken_collection_is_listed_as_unknown_with_its_problem() {
        let c = listed(&[(
            "docs/trackers/ledgers/b/readme.md",
            "---\ntitle: [unclosed\n---\n",
        )]);
        assert_eq!(c.len(), 1, "{c:?}");
        assert_eq!(c[0]["key"], "b");
        assert_eq!(c[0]["lifecycle"], "unknown");
        assert!(c[0]["hot"].is_null(), "{c:?}");
        let problem = c[0]["problem"].as_str().unwrap();
        assert!(problem.contains("readme.md"), "{problem}");
    }
    /// An open entry of kind `f` of `STREAM_README`'s collections.
    const OPEN_ENTRY: &str =
        "---\nentry_kind: f\ntitle: t\nstatus: open\nstatus_since: 2026-11-17\ncreated: 2026-11-17\n---\n";

    #[test]
    fn a_stream_collection_with_an_entry_counts_it_as_hot() {
        let c = listed(&[
            ("docs/trackers/streams/s/readme.md", STREAM_README),
            ("docs/trackers/streams/s/2026-11-17-first.md", OPEN_ENTRY),
        ]);
        assert_eq!(c.len(), 1, "{c:?}");
        assert_eq!(c[0]["key"], "s");
        assert_eq!(c[0]["lifecycle"], "stream");
        assert_eq!(c[0]["hot"], 1, "{c:?}");
        assert!(c[0]["problem"].is_null(), "{c:?}");
    }

    #[test]
    fn a_temp_collection_with_an_entry_counts_it_as_hot() {
        let c = listed(&[
            ("docs/trackers/temp/t/readme.md", STREAM_README),
            ("docs/trackers/temp/t/2026-11-17-first.md", OPEN_ENTRY),
        ]);
        assert_eq!(c.len(), 1, "{c:?}");
        assert_eq!(c[0]["key"], "t");
        assert_eq!(c[0]["lifecycle"], "temp");
        assert_eq!(c[0]["hot"], 1, "{c:?}");
        assert!(c[0]["problem"].is_null(), "{c:?}");
    }

    #[test]
    fn a_broken_collection_with_an_entry_is_still_listed_as_unknown_with_its_problem() {
        let c = listed(&[
            (
                "docs/trackers/ledgers/b/readme.md",
                "---\ntitle: [unclosed\n---\n",
            ),
            ("docs/trackers/ledgers/b/2026-11-17-first.md", OPEN_ENTRY),
        ]);
        assert_eq!(c.len(), 1, "{c:?}");
        assert_eq!(c[0]["key"], "b");
        assert_eq!(c[0]["lifecycle"], "unknown");
        assert!(c[0]["hot"].is_null(), "{c:?}");
        let problem = c[0]["problem"].as_str().unwrap();
        assert!(problem.contains("readme.md"), "{problem}");
    }

    /// A checkout holding `files` (bytes, so a file can be non-UTF-8) and an empty `.git` folder.
    fn checkout(files: &[(&str, &[u8])]) -> tempfile::TempDir {
        let d = tempfile::tempdir().unwrap();
        std::fs::create_dir(d.path().join(".git")).unwrap();
        for (rel, bytes) in files {
            let path = d.path().join(rel);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, bytes).unwrap();
        }
        d
    }

    fn open_s(d: &tempfile::TempDir, json: bool) -> Outcome {
        let today = NaiveDate::from_ymd_opt(2026, 11, 18).unwrap();
        open_box(d.path(), "s", today, json).unwrap()
    }

    const BAD: &[u8] = &[0xff, 0xfe, b'\n'];

    #[test]
    fn the_open_view_of_a_box_with_a_file_that_is_not_utf8_says_so_in_one_line() {
        let d = checkout(&[
            (
                "docs/trackers/streams/s/readme.md",
                STREAM_README.as_bytes(),
            ),
            (
                "docs/trackers/streams/s/2026-11-17-first.md",
                OPEN_ENTRY.as_bytes(),
            ),
            ("docs/trackers/streams/s/bad.md", BAD),
        ]);
        let out = open_s(&d, false);
        assert_eq!(out.code, 0, "{out:?}");
        let lines: Vec<&str> = out.stdout.lines().collect();
        let at = lines
            .iter()
            .position(|l| l.starts_with("statuses: "))
            .unwrap_or_else(|| panic!("{out:?}"));
        assert_eq!(
            lines[at + 1],
            "1 file not read: docs/trackers/streams/s/bad.md",
            "{out:?}"
        );
        assert!(
            out.stdout.contains("[[2026-11-17-first]]"),
            "the rest is shown: {out:?}"
        );
        assert_eq!(
            out.stdout.matches("not read").count(),
            1,
            "said once, not again by the hot view: {out:?}"
        );
    }

    #[test]
    fn the_open_view_names_every_unread_file_in_the_plural_line() {
        let d = checkout(&[
            (
                "docs/trackers/streams/s/readme.md",
                STREAM_README.as_bytes(),
            ),
            ("docs/trackers/streams/s/a.md", BAD),
            ("docs/trackers/streams/s/b.md", BAD),
        ]);
        let out = open_s(&d, false);
        assert!(
            out.stdout.contains(
                "\n2 files not read: docs/trackers/streams/s/a.md, docs/trackers/streams/s/b.md\n"
            ),
            "{out:?}"
        );
    }

    #[test]
    fn the_open_view_json_lists_the_unread_files_and_a_clean_box_lists_none() {
        let d = checkout(&[
            (
                "docs/trackers/streams/s/readme.md",
                STREAM_README.as_bytes(),
            ),
            ("docs/trackers/streams/s/bad.md", BAD),
        ]);
        let v: Value = serde_json::from_str(&open_s(&d, true).stdout).unwrap();
        let unread = v["unread"].as_array().unwrap();
        assert_eq!(unread.len(), 1, "{v}");
        assert_eq!(unread[0]["path"], "docs/trackers/streams/s/bad.md");
        assert!(
            unread[0]["reason"].as_str().is_some_and(|r| !r.is_empty()),
            "{v}"
        );
        let clean = checkout(&[(
            "docs/trackers/streams/s/readme.md",
            STREAM_README.as_bytes(),
        )]);
        let v: Value = serde_json::from_str(&open_s(&clean, true).stdout).unwrap();
        assert_eq!(v["unread"], json!([]), "{v}");
        let text = open_s(&clean, false).stdout;
        assert!(!text.contains("not read"), "{text}");
    }

    #[test]
    fn the_root_lists_a_box_with_a_file_that_is_not_utf8_as_loaded_with_its_unread_count() {
        let d = checkout(&[
            (
                "docs/trackers/streams/s/readme.md",
                STREAM_README.as_bytes(),
            ),
            (
                "docs/trackers/streams/s/2026-11-17-first.md",
                OPEN_ENTRY.as_bytes(),
            ),
            ("docs/trackers/streams/s/bad.md", BAD),
        ]);
        let today = NaiveDate::from_ymd_opt(2026, 11, 18).unwrap();
        let json: Value = serde_json::from_str(
            &open_root(d.path(), Err("none"), today, true)
                .unwrap()
                .stdout,
        )
        .unwrap();
        let c = &json["collections"][0];
        assert_eq!(c["lifecycle"], "stream", "{json}");
        assert_eq!(c["hot"], 1, "{json}");
        assert!(c["problem"].is_null(), "{json}");
        assert_eq!(c["unread"], 1, "{json}");
        let text = open_root(d.path(), Err("none"), today, false)
            .unwrap()
            .stdout;
        assert!(
            text.contains("\n- s (stream): 1 hot; 1 file not read\n"),
            "{text}"
        );
    }

    /// `git` is built by `git_command`, so inspecting that one builder covers it. The process
    /// environment is not touched: a test that sets `GIT_INDEX_FILE` is global and racy. A junk
    /// `GIT_INDEX_FILE` made the root's `branch`, `head` and `dirty paths` read `unknown`
    /// (bug 768aba4b6416840c).
    #[test]
    fn the_git_builder_removes_the_variables_that_redirect_git() {
        let cmd = git_command(Path::new("."), &["status"]);
        let args: Vec<_> = cmd.get_args().collect();
        assert_eq!(
            args,
            [
                std::ffi::OsStr::new("--no-optional-locks"),
                std::ffi::OsStr::new("-C"),
                std::ffi::OsStr::new("."),
                std::ffi::OsStr::new("status"),
            ]
        );
        for var in [
            "GIT_DIR",
            "GIT_INDEX_FILE",
            "GIT_WORK_TREE",
            "GIT_PREFIX",
            "GIT_COMMON_DIR",
            "GIT_OBJECT_DIRECTORY",
        ] {
            let entry = cmd
                .get_envs()
                .find(|(k, _)| *k == std::ffi::OsStr::new(var));
            assert_eq!(entry, Some((std::ffi::OsStr::new(var), None)), "{var}");
        }
    }
    // ---- pending and stuck batched paths --------------------------------------------------

    use super::super::commit::tests::{readme_line, repo_with_readme, T};
    use super::super::pending::fixtures::write_as;

    const A: &str = "docs/trackers/ledgers/l/a.md";
    const B: &str = "docs/trackers/ledgers/l/b.md";
    const OLD: &str = "docs/trackers/ledgers/l/old.md";

    fn batched() -> T {
        repo_with_readme(&readme_line("commit: batched\n"))
    }

    fn today() -> NaiveDate {
        NaiveDate::from_ymd_opt(2026, 11, 22).unwrap()
    }

    fn root_view(t: &T, json: bool) -> String {
        open_root(t.repo.path(), Err("none"), today(), json)
            .unwrap()
            .stdout
    }

    fn box_view(t: &T, json: bool) -> String {
        open_box(t.repo.path(), "l", today(), json).unwrap().stdout
    }

    fn lines_with<'a>(text: &'a str, prefix: &str) -> Vec<&'a str> {
        text.lines().filter(|l| l.starts_with(prefix)).collect()
    }

    // mutation: count the records of all sessions together, or print the whole session id.
    #[test]
    fn root_view_lists_pending_records_per_session() {
        let t = batched();
        write_as(&t, "abcdef0123456789", A, Some("a\n"), 1);
        write_as(&t, "abcdef0123456789", B, Some("b\n"), 2);
        write_as(&t, "zzzzzzzz-other", "docs/x.md", Some("x\n"), 3);
        let text = root_view(&t, false);
        assert_eq!(
            lines_with(&text, "pending:"),
            [
                "pending: 2 records of session abcdef01",
                "pending: 1 records of session zzzzzzzz"
            ],
            "{text}"
        );
        assert!(lines_with(&text, "stuck:").is_empty(), "{text}");
        let v: Value = serde_json::from_str(&root_view(&t, true)).unwrap();
        assert_eq!(
            v["pending"],
            json!([
                {"session": "abcdef0123456789", "records": 2},
                {"session": "zzzzzzzz-other", "records": 1}
            ])
        );
        assert_eq!(v["stuck"], json!([]));
    }

    #[test]
    fn a_root_view_with_nothing_batched_has_no_pending_lines_and_empty_arrays() {
        let t = batched();
        let text = root_view(&t, false);
        assert!(
            lines_with(&text, "pending:").is_empty()
                && lines_with(&text, "stuck:").is_empty()
                && lines_with(&text, "sweep:").is_empty(),
            "{text}"
        );
        let v: Value = serde_json::from_str(&root_view(&t, true)).unwrap();
        assert_eq!(v["pending"], json!([]));
        assert_eq!(v["stuck"], json!([]));
        assert!(v.get("sweep").is_none() && v.get("torn").is_none(), "{v}");
    }

    // mutation: judge against nothing (never stuck), or leave the hand commit out of the line.
    #[test]
    fn root_view_lists_a_stuck_path_with_its_commit_line() {
        let t = batched();
        write_as(&t, "s1", A, Some("a\n"), 1);
        // An unrecorded write after the last record breaks the chain.
        t.write(A, "a, edited by hand\n");
        write_as(&t, "s1", B, Some("b\n"), 2); // a healthy chain beside it
        let text = root_view(&t, false);
        let stuck = lines_with(&text, "stuck:");
        assert_eq!(stuck.len(), 1, "{text}");
        assert!(
            stuck[0].starts_with(&format!("stuck: {A}: ")) && stuck[0].contains("commit"),
            "{}",
            stuck[0]
        );
        assert!(
            stuck[0].contains(&format!("commit {A} by hand")),
            "{}",
            stuck[0]
        );
        assert_eq!(
            lines_with(&text, "pending:"),
            ["pending: 2 records of session s1"],
            "a stuck path stays pending: {text}"
        );
        let v: Value = serde_json::from_str(&root_view(&t, true)).unwrap();
        let s = v["stuck"].as_array().unwrap();
        assert_eq!(s.len(), 1, "{v}");
        assert_eq!(s[0]["path"], A);
        assert!(s[0]["reason"].as_str().unwrap().contains("by hand"), "{v}");
    }

    // Review Focus 3. mutation: treat an absent working file as `Done` for an existing entry.
    #[test]
    fn an_existing_entry_deleted_by_hand_is_shown_stuck() {
        let t = batched();
        // OLD exists in HEAD: the record is pre = HEAD blob, post = the edit.
        write_as(&t, "s1", OLD, Some("old, edited\n"), 1);
        std::fs::remove_file(t.repo.path().join(OLD)).unwrap();
        // A new entry deleted by hand is Done (its working file equals HEAD: absent): not shown.
        write_as(&t, "s1", A, Some("a\n"), 2);
        std::fs::remove_file(t.repo.path().join(A)).unwrap();
        let text = root_view(&t, false);
        let stuck = lines_with(&text, "stuck:");
        assert_eq!(stuck.len(), 1, "{text}");
        assert!(
            stuck[0].starts_with(&format!("stuck: {OLD}: ")),
            "{}",
            stuck[0]
        );
        assert!(
            stuck[0].contains("deleted") && stuck[0].contains("commit the deletion by hand"),
            "{}",
            stuck[0]
        );
        assert!(!text.contains(A), "{text}");
    }

    #[test]
    fn a_box_view_shows_only_its_own_stuck_paths_after_the_readme() {
        let t = batched();
        write_as(&t, "s1", A, Some("a\n"), 1);
        t.write(A, "a, edited by hand\n");
        write_as(&t, "s1", "docs/elsewhere/x.md", Some("x\n"), 2);
        t.write("docs/elsewhere/x.md", "x, edited by hand\n");
        let text = box_view(&t, false);
        let stuck = lines_with(&text, "stuck:");
        assert_eq!(stuck.len(), 1, "{text}");
        assert!(
            stuck[0].starts_with(&format!("stuck: {A}: ")),
            "{}",
            stuck[0]
        );
        assert!(
            text.trim_end().ends_with(stuck[0]),
            "the stuck line is the last line of the view: {text}"
        );
        assert!(lines_with(&text, "pending:").is_empty(), "{text}");
        let v: Value = serde_json::from_str(&box_view(&t, true)).unwrap();
        let s = v["stuck"].as_array().unwrap();
        assert_eq!(s.len(), 1, "{v}");
        assert_eq!(s[0]["path"], A);
        // A box with nothing stuck still carries the key.
        let clean = batched();
        let v: Value = serde_json::from_str(&box_view(&clean, true)).unwrap();
        assert_eq!(v["stuck"], json!([]));
    }

    // A repository with no commit: the view works, shows `pending:` and says in one `sweep:` line why
    // it judged nothing.
    #[test]
    fn a_repository_with_no_commit_shows_pending_and_one_sweep_line_never_a_failed_view() {
        let d = tempfile::tempdir().unwrap();
        let init = std::process::Command::new("git")
            .args(["init", "-q"])
            .current_dir(d.path())
            .status()
            .unwrap();
        assert!(init.success());
        let t = T {
            repo: d,
            home: tempfile::tempdir().unwrap(),
        };
        write_as(&t, "s1", A, Some("a\n"), 1);
        let out = open_root(t.repo.path(), Err("none"), today(), false).unwrap();
        assert_eq!(out.code, 0, "{out:?}");
        assert_eq!(
            lines_with(&out.stdout, "pending:"),
            ["pending: 1 records of session s1"]
        );
        assert!(
            lines_with(&out.stdout, "stuck:").is_empty(),
            "{}",
            out.stdout
        );
        assert_eq!(lines_with(&out.stdout, "sweep:").len(), 1, "{}", out.stdout);
        let v: Value = serde_json::from_str(&root_view(&t, true)).unwrap();
        assert_eq!(v["sweep"].as_array().map(Vec::len), Some(1), "{v}");
        assert_eq!(v["stuck"], json!([]));
    }

    #[test]
    fn a_torn_record_line_is_one_torn_line_and_the_good_records_still_show() {
        let t = batched();
        write_as(&t, "s1", A, Some("a\n"), 1);
        let file = t.repo.path().join(".codescout/state/batched/s1.jsonl");
        let mut text = std::fs::read_to_string(&file).unwrap();
        text.push_str("{not json\n");
        std::fs::write(&file, text).unwrap();
        let view = root_view(&t, false);
        assert_eq!(
            lines_with(&view, "pending:"),
            ["pending: 1 records of session s1"]
        );
        assert_eq!(
            lines_with(&view, "torn:"),
            ["torn: s1.jsonl:2 skipped"],
            "{view}"
        );
    }
}
