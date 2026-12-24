//! `codescout box migrate [--mapping <file>] [--apply] [--json]`: the move from the old tracker
//! layout `docs/trackers/<lifecycle>/<key>/` to `docs/boxes/<box>/<key>/`, and of the verbs of the
//! old place `.codescout/box/scripts/` into the box folders (`docs/boxes/<box>/<key>/scripts/`, the
//! root verbs to `docs/boxes/scripts/`), in a repository of either layout.
//!
//! The command reads the checkout, hands it to the pure planner ([`plan_relayout`]), adds the verb
//! moves the planner cannot see (the old scripts folder of a repository already on `docs/boxes/`,
//! the root verbs, what a stopped run left staged), and prints the plan, one line per move,
//! readme, box, verb move, rewrite, hand edit, skipped prefix and problem, then a summary. Without
//! `--apply` that is all it does: a dry run writes nothing.
//!
//! With `--apply` it takes the project write lock, plans again, and refuses (exit 2, nothing
//! written) while the plan holds a problem or a path it writes or moves holds uncommitted changes.
//! Then it writes in four stages, each of which a rerun finishes when a run stops after it:
//!
//! 1. Texts: the collection readmes, the rewritten files and the box readmes, each written at the
//!    place it has before the moves, and the kept mapping. The old folders still stand, so a rerun
//!    plans the same moves; a text already rewritten plans no rewrite.
//! 2. Staging: the tool caches below the old scripts folder (`__pycache__/`, `.pytest_cache/`,
//!    `.mypy_cache/`, `.ruff_cache/` with no tracked file) are removed (they are regenerable, so
//!    they never move), then every verb and state folder that exists moves to
//!    its staging place: `.codescout/box/scripts/.migrating/<its place below docs/boxes>`, or
//!    `.codescout/box/state/.migrating/<box>/<key>`. So a box named like its collection
//!    (`state/bugs` to `state/bugs/bugs`) carries no sibling along.
//! 3. Collection folders: the entries of `archive/` first move up inside the old folder, then the
//!    folder moves, `git mv` for a folder git tracks, `rename` for one it does not. A collection
//!    folder that exists already (a late branch filed an entry in the old folder) takes the files
//!    one by one. An entry left in an `archive/` under a box moves up too.
//! 4. Verbs: each staged folder moves to its place, after the collection folders so that each of
//!    those moves whole; then the staging folders and the old scripts folder go. A rerun finds what
//!    waits at a staging place and moves it on, whether or not its old collection is left.
//!
//! Before the first write the run records every path it writes or moves, and the `HEAD` it runs
//! at, in `codescout-migrate.progress` in the checkout's git folder ([`PROGRESS`]). A rerun after
//! a stop reads it: the uncommitted changes the stopped run made there pass the guard, and the
//! commit line names what both runs moved. A record it cannot read, or one of another `HEAD`, is
//! refused. A run that ends removes it.
//!
//! It commits nothing: it prints the `git add` / `git commit` line. In a checkout that has opted in
//! to the derived index, the index is refreshed last. The loaders of the box system refuse the old
//! layout, so nothing here reads through them: the old folders are read as plain folders.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{anyhow, Context, Result};
use chrono::NaiveDate;
use serde_json::json;

use super::commit::Git;
use super::guard::BranchGuard;
use super::names::{is_tool_cache, OLD_SCRIPTS_DIR, SCRIPTS_DIR, STATE_DIR};
use super::{BoxArgs, Evaluated};
use crate::cli::hot_view::{one_line, Outcome};
use crate::librarian::identity::key::is_folder_index;
use crate::librarian::lifecycle::layout::{BOXES_DIR, HIDDEN_DIR, SCRIPTS_FOLDER, TRACKERS_DIR};
use crate::librarian::lifecycle::relayout::{
    parse_mapping, plan_relayout, rewrite_citations, Mapping, OldCollection, RelayoutInput,
    RelayoutPlan, VERB_ROOTS,
};
use crate::librarian::lifecycle::schema::Lifetime;
use crate::util::text::shell_quote;

pub use crate::librarian::lifecycle::layout::{old_layout, OLD_LAYOUT};

/// Where `--apply` keeps the mapping it was given, and where a run without `--mapping` reads it.
pub const KEPT_MAPPING: &str = ".codescout/box/migrate.json";

/// The old lifecycle folders and the lifetime each stands for.
const OLD_FOLDERS: [(&str, Lifetime); 3] = [
    ("ledgers", Lifetime::Ledger),
    ("streams", Lifetime::Stream),
    ("temp", Lifetime::Stream),
];

/// A file with a NUL in its first bytes is binary: its text is never read.
const BINARY_PROBE: usize = 8000;

/// The folder under each verb root where the first phase of the verb moves puts a folder.
const STAGING: &str = ".migrating";

/// How many paths a refusal names before it counts the rest.
const NAMED: usize = 10;

/// The usage of `codescout box migrate`, the answer of every spelling of its help.
pub const MIGRATE_USAGE: &str = concat!(
    "codescout box migrate [--mapping <file>] [--apply] [--json]\n",
    "  Moves each old collection docs/trackers/<lifecycle>/<key>/ to docs/boxes/<box>/<key>/, its state\n",
    "  to .codescout/box/state/<box>/<key>/, adds `lifetime:` to each collection readme and\n",
    "  `archived: <today>` to each archived entry, writes the readme of each new box, and rewrites the\n",
    "  old paths and [[keys]] in every tracked text file.\n",
    "  Moves the verbs of the old place into the box folders, in both layouts:\n",
    "  .codescout/box/scripts/<key>/ and .codescout/box/scripts/<box>/<key>/ to\n",
    "  docs/boxes/<box>/<key>/scripts/, the root verbs and tests/ to docs/boxes/scripts/. Their\n",
    "  caches (__pycache__/, .pytest_cache/, .mypy_cache/, .ruff_cache/ with no tracked file) are\n",
    "  removed, not moved; then .codescout/box/scripts/ goes.\n",
    "  Without --apply it is a dry run: it lists every step and writes nothing. Run the dry run first.\n",
    "  --apply          do it, under the write lock. Refused while the dry run lists a problem or a path\n",
    "                   it writes holds uncommitted changes. It commits nothing: it prints the commit line.\n",
    "  --mapping <file> which box takes which collection. Without it, .codescout/box/migrate.json when\n",
    "                   it exists, else every collection becomes a box of one. --apply keeps the file\n",
    "                   there, byte for byte, as its first write, so a run that stops and is run\n",
    "                   again groups the collections the same way.\n",
    "  --json           one JSON object\n",
    "The mapping:\n",
    "  {\"boxes\": {\"<box>\": [\"<collection>\", ...]}, \"skip\": [\"<path prefix>\", ...]}\n",
    "  skip defaults to [\".codescout/audit/\", \"docs/research/data/\"]. A file under a skip prefix is\n",
    "  never rewritten; the folders under it still move. List code folders whose tests cite old paths:\n",
    "  {\"boxes\": {\"quality\": [\"bugs\", \"recon\"]},\n",
    "   \"skip\": [\".codescout/audit/\", \"docs/research/data/\", \"src/\", \"tests/\"]}\n",
    "A path is rewritten after any character that does not continue a name, so\n",
    "../other-repo/docs/trackers/... is rewritten too. A frontmatter is never rewritten: a citation in\n",
    "one is listed `by hand`. Run it again after a late branch: it moves what was added to an old\n",
    "folder and rewrites the citations of collections already moved.\n",
    "Undo before the commit: git restore --staged . && git checkout -- . puts the tracked files back;\n",
    "the copies at the new paths stay untracked (git clean -n docs/boxes .codescout/box lists them),\n",
    "and so do the untracked files it moved (state, .hidden/): move those back by hand first. After a\n",
    "stop, also remove the record: rm \"$(git rev-parse --git-path codescout-migrate.progress)\".\n",
);

/// Whether the call is `codescout box migrate`.
pub(super) fn is_migrate(args: &BoxArgs) -> bool {
    args.key.as_deref() == Some("migrate")
}

/// The refusal text for the old folders `found`: the line the tests compare, then what was found.
pub(crate) fn refusal_text(found: &[String]) -> String {
    let first = found.first().map_or("", String::as_str);
    format!(
        "{OLD_LAYOUT}\nfound {} old collection folder(s), the first {first}",
        found.len()
    )
}

/// Run `codescout box migrate`. It is not a session's first box call: no card is printed, and no
/// sweep commits anything before it (see `pending::sweep`).
pub(super) async fn migrate_run(args: &BoxArgs, cwd: &Path) -> Evaluated {
    let json = super::wants_json(args);
    let root = match super::project_root(args, cwd) {
        Ok(root) => root,
        Err(e) => {
            let reason = one_line(&e);
            return Evaluated {
                outcome: super::not_done(json, &reason),
                root: None,
                reason,
                written_paths: Vec::new(),
            };
        }
    };
    let words: Vec<String> = args.verb.iter().chain(args.args.iter()).cloned().collect();
    let today = chrono::Utc::now().date_naive();
    let mut outcome = migrate(&root, cwd, &words, args.help, json, today).await;
    outcome.stdout = super::record::commit_line_from(&outcome.stdout, &root, cwd, json);
    let reason = super::refusal_reason(&outcome.stdout);
    Evaluated {
        outcome,
        root: Some(root),
        reason,
        written_paths: Vec::new(),
    }
}

/// The flags of `migrate`.
#[derive(Debug, Default, PartialEq, Eq)]
struct Options {
    mapping: Option<String>,
    apply: bool,
    json: bool,
    help: bool,
}

/// Read the words after `migrate`.
fn options(words: &[String]) -> Result<Options, String> {
    let mut opts = Options::default();
    let mut i = 0;
    while i < words.len() {
        match words[i].as_str() {
            "--apply" => opts.apply = true,
            "--json" => opts.json = true,
            word if super::is_help_word(word) => opts.help = true,
            "--mapping" => {
                i += 1;
                let file = words
                    .get(i)
                    .ok_or_else(|| "--mapping takes a file".to_string())?;
                opts.mapping = Some(file.clone());
            }
            other => match other.strip_prefix("--mapping=") {
                Some(file) if !file.is_empty() => opts.mapping = Some(file.to_string()),
                _ => return Err(format!("`migrate` does not take `{other}`")),
            },
        }
        i += 1;
    }
    Ok(opts)
}

/// `codescout box migrate` in the checkout `root`, with `--mapping` read from `cwd`. `today` is the
/// day an archived entry's `archived:` line takes.
pub(super) async fn migrate(
    root: &Path,
    cwd: &Path,
    words: &[String],
    help: bool,
    json: bool,
    today: NaiveDate,
) -> Outcome {
    let opts = match options(words) {
        Ok(opts) => opts,
        Err(why) => {
            return super::not_done(
                json,
                &format!(
                    "{why}; usage: codescout box migrate [--mapping <file>] [--apply] [--json]"
                ),
            )
        }
    };
    let json = json || opts.json;
    if help || opts.help {
        return Outcome {
            code: 0,
            stdout: super::help_stdout(json, MIGRATE_USAGE.to_string()),
        };
    }
    // A link at the old verb place is never walked or moved through: the plan is not built.
    if super::old_verb_place_is_a_link(root) {
        return super::not_done(json, super::OLD_VERB_PLACE_LINK_LINE);
    }
    let source = match load_mapping(root, cwd, opts.mapping.as_deref()) {
        Ok(source) => source,
        Err(problems) => return refused(json, "the mapping is refused; fix it", &problems),
    };
    if !opts.apply {
        return match prepare(root, &source, today) {
            Ok(work) => render(json, &source, &work, None),
            Err(e) => super::not_done(json, &one_line(&e)),
        };
    }
    // The move touches most of the box files, so it is made where it can be committed.
    if let Some(why) = BranchGuard::new(root).cause() {
        return super::not_done(
            json,
            &format!("{why}; nothing is written: run box migrate --apply on the target branch"),
        );
    }
    let _guard = match lock(root, "box migrate").await {
        Ok(guard) => guard,
        Err(e) => return super::not_done(json, &one_line(&e)),
    };
    let work = match prepare(root, &source, today) {
        Ok(work) => work,
        Err(e) => return super::not_done(json, &one_line(&e)),
    };
    let (progress, shown) = match progress_path(root) {
        Ok(found) => found,
        Err(e) => return super::not_done(json, &one_line(&e)),
    };
    let recorded = match read_progress(root, &progress, &shown) {
        Ok(recorded) => recorded,
        Err(why) => return super::not_done(json, &why),
    };
    if work.nothing_to_apply() {
        // A run that stopped after its last move: its commit line is still owed.
        if recorded == Touched::default() {
            return render(json, &source, &work, None);
        }
        let commit = commit_line(root, &recorded);
        let _ = std::fs::remove_file(&progress);
        return render(json, &source, &work, Some((None, commit)));
    }
    if !work.plan.problems.is_empty() {
        return refused(
            json,
            &format!(
                "the plan holds {} problem(s); fix each, then run the dry run again",
                work.plan.problems.len()
            ),
            &work.plan.problems,
        );
    }
    let keep = source
        .keep
        .as_ref()
        .filter(|bytes| !std::fs::read(root.join(KEPT_MAPPING)).is_ok_and(|kept| kept == **bytes));
    // A change a stopped run made in the paths it recorded is this migration's own.
    let held = dirty_paths(root).map(|dirty| {
        let mut held = work.touched_by(&dirty, keep.is_some());
        held.retain(|p| !recorded.holds(p));
        held
    });
    match held {
        Ok(held) if held.is_empty() => {}
        Ok(held) => {
            return refused(
                json,
                &format!(
                    "{} path(s) this run writes hold uncommitted changes: {}; commit or stash them, then run it again",
                    held.len(),
                    named(&held)
                ),
                &[],
            )
        }
        Err(e) => return super::not_done(json, &one_line(&e)),
    }
    let mut touched = recorded;
    touched.extend(work.touched(keep.is_some()));
    if let Err(e) = write_progress(root, &progress, &touched) {
        return super::not_done(json, &one_line(&e));
    }
    if let Err(e) = apply(root, &work, keep.map(Vec::as_slice), Stage::Verbs) {
        let reason = format!("{e:#}");
        let stdout = if json {
            format!("{}\n", json!({"done": false, "failed": reason}))
        } else {
            format!(
                "failed: {reason}\nwhat was written stays; run codescout box migrate --apply again: it takes up where this run stopped\n"
            )
        };
        return Outcome { code: 1, stdout };
    }
    let derived = refresh_derived(root).await;
    let commit = commit_line(root, &touched);
    let _ = std::fs::remove_file(&progress);
    render(json, &source, &work, Some((derived, commit)))
}

/// A refusal: `NOT DONE — <reason>`, then one `problem:` line each. Exit 2.
pub(super) fn refused(json: bool, reason: &str, problems: &[String]) -> Outcome {
    let stdout = if json {
        format!(
            "{}\n",
            json!({"done": false, "not_done": reason, "problems": problems})
        )
    } else {
        let mut out = format!("NOT DONE — {reason}\n");
        for p in problems {
            out.push_str(&format!("problem: {p}\n"));
        }
        out
    };
    Outcome { code: 2, stdout }
}

/// `a, b, c`, or the first [`NAMED`] and `and N more`.
pub(super) fn named(items: &[String]) -> String {
    let shown = items
        .iter()
        .take(NAMED)
        .cloned()
        .collect::<Vec<_>>()
        .join(", ");
    match items.len().saturating_sub(NAMED) {
        0 => shown,
        more => format!("{shown} and {more} more"),
    }
}

/// The mapping a run uses, and where it came from.
struct MappingSource {
    mapping: Mapping,
    /// The file as given, [`KEPT_MAPPING`], or `None` for no mapping.
    label: Option<String>,
    /// The bytes of a `--mapping` file, which `--apply` keeps at [`KEPT_MAPPING`].
    keep: Option<Vec<u8>>,
}

/// The mapping of `--mapping` (a path read from `cwd`), else the kept one, else none. A file that
/// cannot be read or parsed is refused with every problem.
fn load_mapping(
    root: &Path,
    cwd: &Path,
    given: Option<&str>,
) -> Result<MappingSource, Vec<String>> {
    let (path, label, keep) = match given {
        Some(file) => (cwd.join(file), file.to_string(), true),
        None => {
            let path = root.join(KEPT_MAPPING);
            if !path.is_file() {
                return Ok(MappingSource {
                    mapping: Mapping::default(),
                    label: None,
                    keep: None,
                });
            }
            (path, KEPT_MAPPING.to_string(), false)
        }
    };
    let bytes = std::fs::read(&path).map_err(|e| vec![format!("cannot read {label}: {e}")])?;
    let text =
        std::str::from_utf8(&bytes).map_err(|_| vec![format!("{label} is not UTF-8 text")])?;
    let mapping = parse_mapping(text)?;
    Ok(MappingSource {
        mapping,
        label: Some(label),
        keep: keep.then_some(bytes),
    })
}

/// Take the project write lock, as `cli::write_lock::take` does, without opening the catalog: the
/// lock root is the nearest folder from `root` that holds `.codescout/project.toml`.
pub(super) async fn lock(root: &Path, label: &str) -> Result<crate::agent::WriteGuard> {
    let lock_root = crate::cli::write_lock::lock_root_for(root, root);
    let config = crate::config::project::ProjectConfig::load_or_default(&lock_root)
        .context("reading the project's write-lock timeout")?;
    crate::cli::write_lock::take_at(
        &lock_root,
        std::time::Duration::from_secs(config.security.write_lock_timeout_secs),
        label,
    )
    .await
}

/// `git <args>` in `root`; its stdout, or an error with its stderr.
pub(super) fn git(root: &Path, args: &[&str]) -> Result<Vec<u8>> {
    let out = Command::new("git")
        .arg("-C")
        .arg(root)
        .args(args)
        .output()
        .context("cannot run git")?;
    if !out.status.success() {
        return Err(anyhow!(
            "git {} failed: {}",
            args.join(" "),
            String::from_utf8_lossy(&out.stderr).trim()
        ));
    }
    Ok(out.stdout)
}

/// The NUL-separated fields of `bytes`, each as UTF-8; a field that is not UTF-8 is `Err` with its
/// lossy form.
pub(super) fn fields(bytes: &[u8]) -> Vec<Result<String, String>> {
    bytes
        .split(|b| *b == 0)
        .filter(|f| !f.is_empty())
        .map(|f| String::from_utf8(f.to_vec()).map_err(|_| String::from_utf8_lossy(f).into_owned()))
        .collect()
}

/// The paths below `root` that `git status` reports as changed against `HEAD` or the index, both
/// sides of a rename, named from `root` (git names them from the top of the repository).
pub(super) fn dirty_paths(root: &Path) -> Result<Vec<String>> {
    let out = git(
        root,
        &["status", "--porcelain=v1", "-z", "--untracked-files=no"],
    )?;
    let prefix = Git::new(root).prefix()?;
    let mut paths = Vec::new();
    let mut fields = fields(&out).into_iter();
    while let Some(field) = fields.next() {
        let field = field.unwrap_or_else(|lossy| lossy);
        let (xy, path) = field.split_at(field.len().min(3));
        paths.push(path.to_string());
        if xy.starts_with(['R', 'C']) {
            if let Some(from) = fields.next() {
                paths.push(from.unwrap_or_else(|lossy| lossy));
            }
        }
    }
    Ok(paths
        .iter()
        .filter_map(|p| p.strip_prefix(&prefix).map(str::to_string))
        .collect())
}

/// What a run read from the checkout.
struct Scan {
    old: Vec<OldCollection>,
    /// Every tracked text file; a file under a skip prefix with an empty text (never read).
    text_files: BTreeMap<String, String>,
    tracked: BTreeSet<String>,
    /// Each skip prefix that holds tracked files, with their count.
    skipped: BTreeMap<String, usize>,
    /// Files of old folders that git does not track.
    untracked: Vec<String>,
    /// Tracked files that are not UTF-8 (and not binary), with their lossy text.
    not_utf8: Vec<(String, String)>,
    /// What the planner cannot see: a folder or a name that cannot be read.
    problems: Vec<String>,
    /// Tracked paths whose names are not UTF-8.
    odd_names: Vec<String>,
}

/// Read the checkout: the tracked files, their texts, and the old folders.
fn scan(root: &Path, mapping: &Mapping) -> Result<Scan> {
    let mut scan = Scan {
        old: Vec::new(),
        text_files: BTreeMap::new(),
        tracked: BTreeSet::new(),
        skipped: BTreeMap::new(),
        untracked: Vec::new(),
        not_utf8: Vec::new(),
        problems: Vec::new(),
        odd_names: Vec::new(),
    };
    for field in fields(&git(root, &["ls-files", "-z"])?) {
        match field {
            Ok(path) => {
                scan.tracked.insert(path);
            }
            Err(lossy) => scan.odd_names.push(lossy),
        }
    }
    for path in &scan.tracked {
        if let Some(prefix) = mapping
            .skip
            .iter()
            .find(|p| !p.is_empty() && path.starts_with(p.as_str()))
        {
            *scan.skipped.entry(prefix.clone()).or_default() += 1;
            scan.text_files.insert(path.clone(), String::new());
            continue;
        }
        let full = root.join(path);
        // A link, a submodule, or a file deleted in the working tree has no text here.
        if !std::fs::symlink_metadata(&full).is_ok_and(|m| m.is_file()) {
            continue;
        }
        let Ok(bytes) = std::fs::read(&full) else {
            continue;
        };
        if bytes[..bytes.len().min(BINARY_PROBE)].contains(&0) {
            continue;
        }
        match String::from_utf8(bytes) {
            Ok(text) => {
                scan.text_files.insert(path.clone(), text);
            }
            Err(e) => scan.not_utf8.push((
                path.clone(),
                String::from_utf8_lossy(e.as_bytes()).into_owned(),
            )),
        }
    }
    for (lifecycle, lifetime) in OLD_FOLDERS {
        let rel = format!("{TRACKERS_DIR}/{lifecycle}");
        let entries = match std::fs::read_dir(root.join(&rel)) {
            Ok(entries) => entries,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
            Err(e) if e.kind() == std::io::ErrorKind::NotADirectory => continue,
            Err(e) => {
                scan.problems.push(format!("{rel} cannot be read: {e}"));
                continue;
            }
        };
        let mut dirs: Vec<(String, std::path::PathBuf)> = Vec::new();
        for entry in entries.flatten() {
            let path = entry.path();
            // A flat file, or a link, is no collection folder.
            if !std::fs::symlink_metadata(&path).is_ok_and(|m| m.is_dir()) {
                continue;
            }
            match entry.file_name().to_str() {
                Some(key) => dirs.push((key.to_string(), path)),
                None => scan.problems.push(format!(
                    "{rel}/{}: the folder name is not UTF-8; rename it",
                    entry.file_name().to_string_lossy()
                )),
            }
        }
        dirs.sort();
        for (key, path) in dirs {
            let dir = format!("{rel}/{key}");
            let mut files = Vec::new();
            files_below(&path, &dir, &mut files, &mut scan.problems);
            files.sort();
            let prefix = format!("{dir}/");
            let readme = match files.iter().find(|f| {
                f.strip_prefix(&prefix)
                    .is_some_and(|r| !r.contains('/') && is_folder_index(r))
            }) {
                None => None,
                Some(file) => match std::fs::read(root.join(file)).map(String::from_utf8) {
                    Ok(Ok(text)) => Some(text),
                    _ => {
                        scan.problems
                            .push(format!("{file} cannot be read as UTF-8 text; fix it"));
                        continue;
                    }
                },
            };
            // A file below `.hidden/` is one git never commits: it moves with its folder, and no
            // commit line adds it.
            let hidden = format!("{prefix}{HIDDEN_DIR}/");
            scan.untracked.extend(
                files
                    .iter()
                    .filter(|f| !scan.tracked.contains(*f) && !f.starts_with(&hidden))
                    .cloned(),
            );
            scan.old.push(OldCollection {
                key,
                lifetime,
                dir,
                files,
                readme,
            });
        }
    }
    Ok(scan)
}

/// Every file below the folder `path` (repo-relative `rel`), as repo-relative paths. A link is a
/// file; a folder or a name that cannot be read is a problem.
fn files_below(path: &Path, rel: &str, out: &mut Vec<String>, problems: &mut Vec<String>) {
    let entries = match std::fs::read_dir(path) {
        Ok(entries) => entries,
        Err(e) => {
            problems.push(format!("{rel} cannot be read: {e}"));
            return;
        }
    };
    for entry in entries.flatten() {
        let Some(name) = entry.file_name().to_str().map(str::to_string) else {
            problems.push(format!(
                "{rel}/{}: the name is not UTF-8; rename it",
                entry.file_name().to_string_lossy()
            ));
            continue;
        };
        let child = format!("{rel}/{name}");
        if std::fs::symlink_metadata(entry.path()).is_ok_and(|m| m.is_dir()) {
            files_below(&entry.path(), &child, out, problems);
        } else {
            out.push(child);
        }
    }
}

/// The box keys whose folder under `docs/boxes` holds a readme.
fn existing_boxes(root: &Path) -> BTreeSet<String> {
    super::names::folders(root, BOXES_DIR)
        .into_iter()
        .filter(|b| root.join(BOXES_DIR).join(b).join("readme.md").is_file())
        .collect()
}

/// `(old folder, new folder)` of each collection already under `docs/boxes` whose name one box
/// holds: its old folder in each lifecycle, so a citation of it is rewritten.
fn moved_pairs(root: &Path, old: &[OldCollection]) -> Vec<(String, String)> {
    let mut holders: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for box_key in super::names::folders(root, BOXES_DIR) {
        for c in super::names::folders(root, &format!("{BOXES_DIR}/{box_key}")) {
            if root
                .join(BOXES_DIR)
                .join(&box_key)
                .join(&c)
                .join("readme.md")
                .is_file()
            {
                holders.entry(c).or_default().push(box_key.clone());
            }
        }
    }
    let mut pairs = Vec::new();
    for (c, boxes) in holders {
        let [box_key] = boxes.as_slice() else {
            continue;
        };
        for (lifecycle, _) in OLD_FOLDERS {
            let dir = format!("{TRACKERS_DIR}/{lifecycle}/{c}");
            if !old.iter().any(|o| o.dir == dir) {
                pairs.push((dir, format!("{BOXES_DIR}/{box_key}/{c}")));
            }
        }
    }
    pairs
}

/// One collection folder that moves, with its files.
struct FolderMove {
    from: String,
    to: String,
    files: Vec<(String, String)>,
}

/// One verb file, verb folder or state folder that moves, and how far it got.
struct VerbMove {
    /// Where it is: its old place, or its staging place when a stopped run left it there and no
    /// old place is known.
    from: String,
    to: String,
    /// It sits at its staging place: the first phase of an earlier run moved it.
    staged: bool,
    /// Git tracks it, or a file of it.
    tracked: bool,
}

/// Everything a run reads and plans.
struct Work {
    scan: Scan,
    plan: RelayoutPlan,
    folders: Vec<FolderMove>,
    verbs: Vec<VerbMove>,
    /// The tool cache folders below the old scripts folder ([`is_tool_cache`]): they are removed,
    /// never moved.
    caches: Vec<String>,
    /// The old scripts folder exists: the run removes it once its verbs moved.
    old_scripts: bool,
    /// `(from, to)` of each entry left in a `docs/boxes/<box>/<collection>/archive/` folder (a run
    /// stopped by an older order of the moves): it moves up into its collection folder.
    leftovers: Vec<(String, String)>,
    by_hand: Vec<(String, String)>,
    today: NaiveDate,
}

/// The staging place of the verb or state folder whose destination is `to`: for a place under
/// `docs/boxes` (a collection's `scripts/` folder, a root verb) `<old scripts>/.migrating/<rest>`,
/// for a state folder `<state>/.migrating/<rest>`.
fn staging(to: &str) -> String {
    if let Some(rest) = to.strip_prefix(&format!("{BOXES_DIR}/")) {
        return format!("{OLD_SCRIPTS_DIR}/{STAGING}/{rest}");
    }
    for root in VERB_ROOTS {
        if let Some(rest) = to.strip_prefix(&format!("{root}/")) {
            return format!("{root}/{STAGING}/{rest}");
        }
    }
    format!("{STAGING}/{to}")
}

/// Whether `dir` holds a file directly (not only folders).
fn holds_a_file(dir: &Path) -> bool {
    std::fs::read_dir(dir).is_ok_and(|entries| {
        entries
            .flatten()
            .any(|e| !std::fs::symlink_metadata(e.path()).is_ok_and(|m| m.is_dir()))
    })
}

/// `(from, to)` of each file directly in a `docs/boxes/<box>/<collection>/archive/` folder: an
/// archived entry a stopped run left where no loader reads it. It belongs in its collection folder.
fn leftover_archives(root: &Path) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for box_key in super::names::folders(root, BOXES_DIR) {
        for c in super::names::folders(root, &format!("{BOXES_DIR}/{box_key}")) {
            let dir = format!("{BOXES_DIR}/{box_key}/{c}");
            let Ok(entries) = std::fs::read_dir(root.join(&dir).join("archive")) else {
                continue;
            };
            for entry in entries.flatten() {
                if std::fs::symlink_metadata(entry.path()).is_ok_and(|m| m.is_dir()) {
                    continue;
                }
                if let Some(name) = entry.file_name().to_str() {
                    out.push((format!("{dir}/archive/{name}"), format!("{dir}/{name}")));
                }
            }
        }
    }
    out.sort();
    out
}

/// Whether git tracks a file below the folder `dir`.
fn tracked_below(tracked: &BTreeSet<String>, dir: &str) -> bool {
    let prefix = format!("{dir}/");
    tracked
        .range(prefix.clone()..)
        .next()
        .is_some_and(|p| p.starts_with(&prefix))
}

/// Whether git tracks the file `path`, or a file below the folder `path`.
fn tracked_at(tracked: &BTreeSet<String>, path: &str) -> bool {
    tracked.contains(path) || tracked_below(tracked, path)
}

/// `(name, is a folder)` of each entry of the folder `rel`, sorted; none when it does not exist.
/// A name that is not UTF-8, or a folder that cannot be read, is a problem.
fn children(root: &Path, rel: &str, problems: &mut Vec<String>) -> Vec<(String, bool)> {
    let entries = match std::fs::read_dir(root.join(rel)) {
        Ok(entries) => entries,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Vec::new(),
        Err(e) => {
            problems.push(format!("{rel} cannot be read: {e}"));
            return Vec::new();
        }
    };
    let mut out = Vec::new();
    for entry in entries.flatten() {
        let is_dir = std::fs::symlink_metadata(entry.path()).is_ok_and(|m| m.is_dir());
        match entry.file_name().to_str() {
            Some(name) => out.push((name.to_string(), is_dir)),
            None => problems.push(format!(
                "{rel}/{}: the name is not UTF-8; rename it",
                entry.file_name().to_string_lossy()
            )),
        }
    }
    out.sort();
    out
}

/// Whether the folder `rel` holds a file outside a tool cache ([`is_tool_cache`]). Each such cache
/// folder, `rel` itself included, goes to `caches`. A folder that cannot be read holds one.
fn holds_files(
    root: &Path,
    rel: &str,
    tracked: &BTreeSet<String>,
    caches: &mut Vec<String>,
) -> bool {
    if is_tool_cache(rel, |d| tracked_below(tracked, d)) {
        caches.push(rel.to_string());
        return false;
    }
    let Ok(entries) = std::fs::read_dir(root.join(rel)) else {
        return true;
    };
    let mut holds = false;
    for entry in entries.flatten() {
        let Some(name) = entry.file_name().to_str().map(str::to_string) else {
            holds = true;
            continue;
        };
        if std::fs::symlink_metadata(entry.path()).is_ok_and(|m| m.is_dir()) {
            holds |= holds_files(root, &format!("{rel}/{name}"), tracked, caches);
        } else {
            holds = true;
        }
    }
    holds
}

/// What the old scripts folder holds besides the folders the planner moves.
#[derive(Default)]
struct OldScripts {
    /// `(from, to)` of each root verb file, of the root `tests/` folder, and of each collection
    /// verb folder `<box>/<collection>/` whose collection is under `docs/boxes`, or lands there in
    /// this run.
    moves: Vec<(String, String)>,
    /// `(staging place, to)` of each folder or file a stopped run left at its staging place.
    staged: Vec<(String, String)>,
    /// Every tool cache folder below it.
    caches: Vec<String>,
    problems: Vec<String>,
}

/// Read the old scripts folder: every file and folder in it but the ones in `claimed` (the
/// planner's), and the staging place. `landing` says whether a collection folder exists or lands
/// in this run.
fn old_scripts(
    root: &Path,
    claimed: &BTreeSet<String>,
    landing: &dyn Fn(&str) -> bool,
    tracked: &BTreeSet<String>,
) -> OldScripts {
    let mut out = OldScripts::default();
    for (name, is_dir) in children(root, OLD_SCRIPTS_DIR, &mut out.problems) {
        let rel = format!("{OLD_SCRIPTS_DIR}/{name}");
        if !is_dir {
            out.moves.push((rel, format!("{SCRIPTS_DIR}/{name}")));
            continue;
        }
        let holds = holds_files(root, &rel, tracked, &mut out.caches);
        if name == STAGING {
            out.staged = staged_scripts(root, tracked, &mut out.problems);
            continue;
        }
        if !holds || claimed.contains(&rel) {
            continue;
        }
        if name == "tests" {
            out.moves.push((rel, format!("{SCRIPTS_DIR}/tests")));
            continue;
        }
        // A box folder: a folder for each of its collections.
        let mut loose = Vec::new();
        for (key, is_dir) in children(root, &rel, &mut out.problems) {
            let from = format!("{rel}/{key}");
            if !is_dir {
                loose.push(from);
                continue;
            }
            if !holds_files(root, &from, tracked, &mut Vec::new()) {
                continue;
            }
            let address = format!("{name}/{key}");
            let dir = format!("{BOXES_DIR}/{address}");
            if address == super::new::ROOT_LEDGER {
                out.problems.push(format!(
                    "{from} holds verbs of the root ledger {address}, whose verbs are the root verbs; move them by hand into {SCRIPTS_DIR}/"
                ));
            } else if landing(&dir) {
                out.moves.push((from, format!("{dir}/{SCRIPTS_FOLDER}")));
            } else {
                out.problems.push(format!(
                    "{from} holds the verbs of {address}, and no collection {dir} exists; move them by hand or remove them"
                ));
            }
        }
        if let Some(first) = loose.first() {
            out.problems.push(format!(
                "{rel} holds {} file(s) outside a collection folder, the first {first}; move them by hand into the {SCRIPTS_FOLDER}/ folder of their collection",
                loose.len()
            ));
        }
    }
    out.caches.sort();
    out.caches.dedup();
    out
}

/// `(staging place, to)` of each verb a stopped run left at the staging place of the old scripts
/// folder ([`staging`]): `scripts/<name>` for a root verb, `<box>/<collection>/scripts` for a
/// collection's verbs. Anything else there is a problem that names where it goes: the verbs an
/// older codescout staged at `<box>/<collection>/` go to its `scripts/` folder.
fn staged_scripts(
    root: &Path,
    tracked: &BTreeSet<String>,
    problems: &mut Vec<String>,
) -> Vec<(String, String)> {
    let base = format!("{OLD_SCRIPTS_DIR}/{STAGING}");
    let stray = |path: &str| {
        format!(
            "{path} is no place a migrate run stages verbs at; move it out of {base}/ by hand, then run again"
        )
    };
    let mut out = Vec::new();
    for (box_key, is_dir) in children(root, &base, problems) {
        let at = format!("{base}/{box_key}");
        if !is_dir {
            problems.push(stray(&at));
            continue;
        }
        if box_key == SCRIPTS_FOLDER {
            for (verb, _) in children(root, &at, problems) {
                out.push((format!("{at}/{verb}"), format!("{SCRIPTS_DIR}/{verb}")));
            }
            continue;
        }
        for (key, is_dir) in children(root, &at, problems) {
            let dir = format!("{at}/{key}");
            if !is_dir {
                problems.push(stray(&dir));
                continue;
            }
            let inner = children(root, &dir, problems);
            if inner.is_empty() {
                continue;
            }
            let scripts = format!("{dir}/{SCRIPTS_FOLDER}");
            if inner == [(SCRIPTS_FOLDER.to_string(), true)] {
                out.push((
                    scripts,
                    format!("{BOXES_DIR}/{box_key}/{key}/{SCRIPTS_FOLDER}"),
                ));
                continue;
            }
            let what = format!(
                "{dir} holds the verbs of {box_key}/{key} that an older codescout staged there"
            );
            if inner.iter().any(|(name, _)| name == SCRIPTS_FOLDER) {
                problems.push(format!(
                    "{what}, beside {scripts}; move the other files into {scripts}/ by hand, then run again"
                ));
                continue;
            }
            let mv = if tracked_below(tracked, &dir) {
                "git mv"
            } else {
                "mv"
            };
            problems.push(format!(
                "{what}; move them to {scripts}, where this run stages them, then run again: {mv} {dir} {dir}.up && mkdir {dir} && {mv} {dir}.up {scripts}"
            ));
        }
    }
    out
}

/// `(staging place, to)` of each state folder a stopped run left at the staging place of the state
/// folder: `<box>/<collection>`.
fn staged_state(root: &Path, problems: &mut Vec<String>) -> Vec<(String, String)> {
    let base = format!("{STATE_DIR}/{STAGING}");
    let mut out = Vec::new();
    for (box_key, is_dir) in children(root, &base, problems) {
        if !is_dir {
            continue;
        }
        for (key, is_dir) in children(root, &format!("{base}/{box_key}"), problems) {
            if is_dir {
                out.push((
                    format!("{base}/{box_key}/{key}"),
                    format!("{STATE_DIR}/{box_key}/{key}"),
                ));
            }
        }
    }
    out
}

/// The problem of the one-level old verb folder `from` (the planner's, bound for `to` under
/// `docs/boxes/<box>/`) when it holds a folder named like its box: what an older codescout leaves
/// when it moved `<old>/<key>` to `<old>/<box>/<key>` and stopped before the collection folder
/// moved. Moved whole, its verbs would land one level too deep, so the run refuses and names the
/// move that makes the folder one level again.
fn nested_by_an_older_run(
    root: &Path,
    from: &str,
    to: &str,
    tracked: &BTreeSet<String>,
) -> Option<String> {
    let (box_key, _) = to.strip_prefix(&format!("{BOXES_DIR}/"))?.split_once('/')?;
    let key = from.rsplit('/').next()?;
    let nested = format!("{from}/{box_key}");
    if !std::fs::symlink_metadata(root.join(&nested)).is_ok_and(|m| m.is_dir()) {
        return None;
    }
    let what =
        format!("{nested} holds the verbs of {box_key}/{key} that an older codescout moved there");
    let mut others = Vec::new();
    let mut caches = Vec::new();
    for (name, _) in children(root, from, &mut Vec::new()) {
        let path = format!("{from}/{name}");
        if name == box_key {
            continue;
        }
        if is_tool_cache(&path, |d| tracked_below(tracked, d)) {
            caches.push(path);
        } else {
            others.push(name);
        }
    }
    if !others.is_empty() {
        return Some(format!(
            "{what}, and {from} holds other files too ({}); merge {nested} into {from} by hand, then run again",
            others.join(", ")
        ));
    }
    let mv = if tracked_below(tracked, &nested) {
        "git mv"
    } else {
        "mv"
    };
    let clear = if caches.is_empty() {
        String::new()
    } else {
        format!("rm -r {} && ", caches.join(" "))
    };
    Some(format!(
        "{what}; move it up one level, then run again: {clear}{mv} {nested} {from}.up && rmdir {from} && {mv} {from}.up {from}"
    ))
}

/// The problem of a verb move from `from` to `to` when `to` exists. For a source at the old scripts
/// place it names what `from` still holds, its files outside a tool cache ([`is_tool_cache`]),
/// split by whether git tracks them, and the way out; for any other source the bare refusal.
fn taken_place(root: &Path, from: &str, to: &str, tracked: &BTreeSet<String>) -> String {
    let refusal = format!("{to} exists; {from} cannot move there");
    if !from.starts_with(&format!("{OLD_SCRIPTS_DIR}/")) {
        return refusal;
    }
    let again = "then run codescout box migrate again";
    if !std::fs::symlink_metadata(root.join(from)).is_ok_and(|m| m.is_dir()) {
        return if tracked.contains(from) {
            format!("{refusal}: git still tracks it; merge it into {to} by hand or remove it (git rm), {again}")
        } else {
            format!("{refusal}: git does not track it; merge it into {to} by hand or remove it, {again}")
        };
    }
    fn walk(root: &Path, rel: &str, tracked: &BTreeSet<String>, out: &mut Vec<String>) {
        let Ok(entries) = std::fs::read_dir(root.join(rel)) else {
            return;
        };
        let mut names: Vec<String> = entries
            .flatten()
            .filter_map(|e| e.file_name().to_str().map(str::to_string))
            .collect();
        names.sort();
        for name in names {
            let path = format!("{rel}/{name}");
            if std::fs::symlink_metadata(root.join(&path)).is_ok_and(|m| m.is_dir()) {
                if !is_tool_cache(&path, |d| tracked_below(tracked, d)) {
                    walk(root, &path, tracked, out);
                }
            } else {
                out.push(path);
            }
        }
    }
    let mut files = Vec::new();
    walk(root, from, tracked, &mut files);
    let (kept, loose): (Vec<String>, Vec<String>) =
        files.into_iter().partition(|f| tracked.contains(f));
    let count = |files: &[String]| match files {
        [one] => format!("{one} there"),
        [first, ..] => format!("{} file(s) there, the first {first}", files.len()),
        [] => String::new(),
    };
    match (loose.first(), kept.first()) {
        (Some(first), None) => format!(
            "{refusal}: it still holds {} file(s) git does not track, the first {first}; mv each into {to}/ (or remove it), {again}",
            loose.len()
        ),
        (None, Some(_)) => format!(
            "{refusal}: git still tracks {}; git rm or git mv each into {to}/, {again}",
            count(&kept)
        ),
        (Some(first), Some(_)) => format!(
            "{refusal}: it still holds {} file(s) git does not track, the first {first}, and git still tracks {}; move each into {to}/ (mv, or git mv for a tracked one) or remove it, {again}",
            loose.len(),
            count(&kept)
        ),
        (None, None) => format!("{refusal}; move what it holds into {to}/ by hand, {again}"),
    }
}

/// Read the checkout and plan the move.
fn prepare(root: &Path, source: &MappingSource, today: NaiveDate) -> Result<Work> {
    let scan = scan(root, &source.mapping)?;
    let moved = moved_pairs(root, &scan.old);
    let input = RelayoutInput {
        mapping: &source.mapping,
        old: scan.old.clone(),
        text_files: &scan.text_files,
        existing_boxes: existing_boxes(root),
        reserved: super::names::reserved_words(root),
        root_ledger: Some(super::new::ROOT_LEDGER.to_string()),
        moved: moved.clone(),
        today,
    };
    let mut plan = plan_relayout(&input);
    drop(input);
    plan.problems.extend(scan.problems.iter().cloned());

    // The collection folders, from the planned file moves.
    let mut folders = Vec::new();
    for old in &scan.old {
        let prefix = format!("{}/", old.dir);
        let files: Vec<(String, String)> = plan
            .moves
            .iter()
            .filter(|(from, _)| from.starts_with(&prefix))
            .cloned()
            .collect();
        // The new folder is the destination of any file with the file's place below the folder
        // taken off: an archived entry lands flat, an entry file keeps its folders.
        let Some(to) = files.iter().find_map(|(from, to)| {
            let rel = from.strip_prefix(&prefix)?;
            let rel = rel.strip_prefix("archive/").unwrap_or(rel);
            to.strip_suffix(rel)?.strip_suffix('/').map(str::to_string)
        }) else {
            continue;
        };
        if root.join(&to).exists() {
            for (from, dest) in &files {
                if root.join(dest).exists() {
                    plan.problems
                        .push(format!("{dest} exists; {from} cannot move there"));
                }
            }
        }
        folders.push(FolderMove {
            from: old.dir.clone(),
            to,
            files,
        });
    }

    // The verb and state folders: the planner's (the old layout), those of the old scripts folder
    // (both layouts), and every one a stopped run left at its staging place. Each that exists or
    // waits at its staging place moves. The verb folder of an old collection the plan refuses to
    // move stays where it is, unread: the refusal already names the collection.
    let mut claimed: BTreeSet<String> = plan
        .verb_dirs
        .iter()
        .map(|(from, _)| from.clone())
        .collect();
    for o in &scan.old {
        let prefix = format!("{}/", o.dir);
        if !plan.moves.iter().any(|(from, _)| from.starts_with(&prefix)) {
            claimed.insert(format!("{OLD_SCRIPTS_DIR}/{}", o.key));
        }
    }
    let landing_dirs: BTreeSet<&str> = plan
        .moves
        .iter()
        .filter_map(|(_, to)| to.rsplit_once('/'))
        .filter(|(_, name)| is_folder_index(name))
        .map(|(dir, _)| dir)
        .collect();
    let landing =
        |dir: &str| landing_dirs.contains(dir) || root.join(dir).join("readme.md").is_file();
    let old = old_scripts(root, &claimed, &landing, &scan.tracked);
    plan.problems.extend(old.problems.iter().cloned());
    let candidates: Vec<(String, String)> =
        plan.verb_dirs.iter().chain(&old.moves).cloned().collect();
    let mut verbs: Vec<VerbMove> = Vec::new();
    // The old folder whose own `scripts/` folder moves to `to` or below it with the folder.
    let brought = |to: &str| -> Option<String> {
        let below = format!("{to}/");
        let (from, _) = plan
            .moves
            .iter()
            .find(|(_, dest)| dest.starts_with(&below))?;
        scan.old
            .iter()
            .find(|o| from.starts_with(&format!("{}/", o.dir)))
            .map(|o| o.dir.clone())
    };
    // The source first bound for each place, refused or not.
    let mut seen: BTreeMap<String, String> = BTreeMap::new();
    let mut push = |verbs: &mut Vec<VerbMove>, problems: &mut Vec<String>, v: VerbMove| {
        if let Some(other) = seen.get(&v.to) {
            problems.push(format!(
                "{other} and {} would both move to {}; merge them by hand",
                v.from, v.to
            ));
            return;
        }
        seen.insert(v.to.clone(), v.from.clone());
        if let Some(dir) = brought(&v.to) {
            problems.push(format!(
                "{} gets the verbs of {} and the {SCRIPTS_FOLDER}/ folder of {dir}; merge them by hand",
                v.to, v.from
            ));
            return;
        }
        verbs.push(v);
    };
    for (from, to) in &candidates {
        let (from_at, to_at, staged_at) = (root.join(from), root.join(to), root.join(staging(to)));
        let staged = staged_at.exists();
        if staged {
            if to_at.exists() {
                plan.problems.push(format!(
                    "{to} exists, and {} waits to move there; move one away",
                    staging(to)
                ));
                continue;
            }
            let tracked = tracked_at(&scan.tracked, &staging(to));
            push(
                &mut verbs,
                &mut plan.problems,
                VerbMove {
                    from: from.clone(),
                    to: to.clone(),
                    staged: true,
                    tracked,
                },
            );
            continue;
        }
        if !from_at.exists() {
            continue;
        }
        if plan.verb_dirs.iter().any(|(f, t)| f == from && t == to) {
            if let Some(problem) = nested_by_an_older_run(root, from, to, &scan.tracked) {
                plan.problems.push(problem);
                continue;
            }
        }
        // A verb folder of nothing but caches has nothing to move: the caches go with the old
        // scripts folder.
        if from.starts_with(&format!("{OLD_SCRIPTS_DIR}/"))
            && from_at.is_dir()
            && !holds_files(root, from, &scan.tracked, &mut Vec::new())
        {
            continue;
        }
        if to_at.exists() {
            // A box named like its collection, moved by an earlier run: the state folder now holds
            // the collections' folders and no file of its own.
            if to.starts_with(&format!("{from}/")) && !holds_a_file(&from_at) {
                continue;
            }
            plan.problems
                .push(taken_place(root, from, to, &scan.tracked));
            continue;
        }
        let tracked = tracked_at(&scan.tracked, from);
        push(
            &mut verbs,
            &mut plan.problems,
            VerbMove {
                from: from.clone(),
                to: to.clone(),
                staged: false,
                tracked,
            },
        );
    }
    for (at, to) in old
        .staged
        .into_iter()
        .chain(staged_state(root, &mut plan.problems))
    {
        if seen.contains_key(&to) {
            continue;
        }
        if root.join(&to).exists() {
            plan.problems.push(format!(
                "{to} exists, and {at} waits to move there; move one away"
            ));
            continue;
        }
        let tracked = tracked_at(&scan.tracked, &at);
        verbs.push(VerbMove {
            from: at,
            to,
            staged: true,
            tracked,
        });
    }
    for (path, _) in &plan.box_readmes {
        if root.join(path).exists() {
            plan.problems.push(format!("{path} exists; move it away"));
        }
    }
    let leftovers = leftover_archives(root);
    for (from, to) in &leftovers {
        if root.join(to).exists() {
            plan.problems
                .push(format!("{to} exists; {from} cannot move there"));
        }
    }
    plan.problems.sort();
    plan.problems.dedup();

    // What a hand must do that the planner cannot see.
    let mut work = Work {
        scan,
        plan,
        folders,
        verbs,
        caches: old.caches,
        old_scripts: root.join(OLD_SCRIPTS_DIR).exists(),
        leftovers,
        by_hand: Vec::new(),
        today,
    };
    let mut by_hand = work.plan.by_hand.clone();
    for file in &work.scan.untracked {
        by_hand.push((
            work.post_path(file),
            "untracked; it moves with its folder, and the commit line adds it".to_string(),
        ));
    }
    // An untracked verb file moves by rename. The printed commit line adds it when it lands below
    // a path the line adds (a tracked verb folder, a collection folder of the old layout).
    let touched = work.touched(false);
    for v in work
        .verbs
        .iter()
        .filter(|v| v.to.starts_with(&format!("{BOXES_DIR}/")))
    {
        let at = if v.staged {
            staging(&v.to)
        } else {
            v.from.clone()
        };
        let mut files = Vec::new();
        if root.join(&at).is_dir() {
            files_below(&root.join(&at), &at, &mut files, &mut Vec::new());
        } else {
            files.push(at.clone());
        }
        for file in files {
            if work.scan.tracked.contains(&file)
                || work
                    .caches
                    .iter()
                    .any(|c| file.starts_with(&format!("{c}/")))
            {
                continue;
            }
            let post = format!("{}{}", v.to, &file[at.len()..]);
            let why = if touched.holds(&post) {
                "untracked; it moves with its folder, and the commit line adds it"
            } else {
                "untracked; it moves, and stays untracked: the commit line does not add it"
            };
            by_hand.push((post, why.to_string()));
        }
    }
    let mut paths: Vec<(String, String)> = work
        .folders
        .iter()
        .map(|f| (f.from.clone(), f.to.clone()))
        .collect();
    paths.extend(moved);
    let archives: Vec<(String, String)> = paths
        .iter()
        .map(|(old, new)| (format!("{old}/archive"), new.clone()))
        .collect();
    paths.extend(archives);
    paths.extend(work.plan.verb_dirs.iter().cloned());
    for (from, _) in &work.leftovers {
        let text = std::fs::read(root.join(from)).unwrap_or_default();
        if !String::from_utf8_lossy(&text).contains("\narchived:") {
            by_hand.push((
                work.post_path(from),
                format!(
                    "an archived entry: add archived: {}",
                    today.format("%Y-%m-%d")
                ),
            ));
        }
    }
    for (path, lossy) in &work.scan.not_utf8 {
        let (_, count) = rewrite_citations(lossy, &paths, &work.plan.keys);
        if count > 0 {
            by_hand.push((
                work.post_path(path),
                format!(
                    "not UTF-8, so it is not rewritten; change its {count} citation(s) by hand"
                ),
            ));
        }
    }
    if !work.nothing_to_do() {
        for name in &work.scan.odd_names {
            by_hand.push((
                name.clone(),
                "the path is not UTF-8, so it is not read; check it by hand".to_string(),
            ));
        }
    }
    by_hand.sort();
    by_hand.dedup();
    work.by_hand = by_hand;
    Ok(work)
}

impl Work {
    /// True when nothing is left to move, write or fix.
    fn nothing_to_do(&self) -> bool {
        self.plan.is_empty()
            && self.plan.problems.is_empty()
            && self.leftovers.is_empty()
            && self.verbs.is_empty()
            && !self.old_scripts
    }

    /// True when an `--apply` would move and write nothing: the by-hand items alone are left. The
    /// dry run does not send the operator to `--apply` then, and an `--apply` stops at once. A verb
    /// to move, or an old scripts folder to remove, is work for `--apply`.
    fn nothing_to_apply(&self) -> bool {
        self.plan.nothing_to_write()
            && self.leftovers.is_empty()
            && self.verbs.is_empty()
            && !self.old_scripts
    }

    /// The path `path` has after the moves.
    fn post_path(&self, path: &str) -> String {
        if let Some((_, to)) = self
            .plan
            .moves
            .iter()
            .chain(&self.leftovers)
            .find(|(from, _)| from == path)
        {
            return to.clone();
        }
        let pairs = self
            .verbs
            .iter()
            .map(|v| (&v.from, &v.to))
            .chain(self.plan.verb_dirs.iter().map(|(from, to)| (from, to)));
        for (from, to) in pairs {
            if path == from {
                return to.clone();
            }
            if let Some(rest) = path.strip_prefix(&format!("{from}/")) {
                return format!("{to}/{rest}");
            }
        }
        path.to_string()
    }

    /// The path `post` (a path after the moves) has before them, where the texts are written.
    fn pre_path(&self, post: &str) -> String {
        if let Some((from, _)) = self.plan.moves.iter().find(|(_, to)| to == post) {
            return from.clone();
        }
        for v in &self.verbs {
            let base = if v.staged {
                staging(&v.to)
            } else {
                v.from.clone()
            };
            if post == v.to {
                return base;
            }
            if let Some(rest) = post.strip_prefix(&format!("{}/", v.to)) {
                return format!("{base}/{rest}");
            }
        }
        post.to_string()
    }

    /// The paths this run writes or moves: the texts on both sides of the moves, the collection
    /// folders, and the verb folders git tracks (with their staging place). `keep` when it writes
    /// the kept mapping.
    fn touched(&self, keep: bool) -> Touched {
        let mut t = Touched::default();
        for (path, _) in self.plan.readmes.iter().chain(&self.plan.box_readmes) {
            t.files.insert(path.clone());
            t.files.insert(self.pre_path(path));
        }
        for r in &self.plan.rewrites {
            t.files.insert(r.path.clone());
            t.files.insert(self.pre_path(&r.path));
        }
        for (from, to) in &self.leftovers {
            t.files.insert(from.clone());
            t.files.insert(to.clone());
        }
        for f in &self.folders {
            t.dirs.insert(f.from.clone());
            t.dirs.insert(f.to.clone());
        }
        for v in self.verbs.iter().filter(|v| v.tracked) {
            t.dirs.insert(v.from.clone());
            t.dirs.insert(v.to.clone());
            t.dirs.insert(staging(&v.to));
        }
        if keep {
            t.files.insert(KEPT_MAPPING.to_string());
        }
        t
    }

    /// The paths of `dirty` this run writes or moves; `keep` when it writes the kept mapping.
    fn touched_by(&self, dirty: &[String], keep: bool) -> Vec<String> {
        let touched = self.touched(keep);
        let mut held: Vec<String> = dirty.iter().filter(|p| touched.holds(p)).cloned().collect();
        held.sort();
        held.dedup();
        held
    }
}

/// The name of the record an `--apply` keeps of the paths it writes and moves until it ends, in the
/// checkout's own git folder (`git rev-parse --git-path`): no commit carries it, no undo of the
/// work tree removes it by mistake, and each linked worktree has its own. It names the `HEAD` it
/// belongs to. A rerun after a stop reads it: the uncommitted changes the stopped run made in those
/// paths are its own, not ones the guard protects, and the commit line names what both runs moved.
/// A record that cannot be read, or that belongs to another `HEAD`, is refused. A run that ends
/// removes it.
const PROGRESS: &str = "codescout-migrate.progress";

/// Files and folders, repo-relative.
#[derive(Debug, Default, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub(super) struct Touched {
    pub(super) files: BTreeSet<String>,
    pub(super) dirs: BTreeSet<String>,
}

impl Touched {
    /// Whether `path` is one of the files, or a folder or a path below one.
    pub(super) fn holds(&self, path: &str) -> bool {
        self.files.contains(path)
            || self
                .dirs
                .iter()
                .any(|d| path == d || path.starts_with(&format!("{d}/")))
    }

    pub(super) fn extend(&mut self, other: Touched) {
        self.files.extend(other.files);
        self.dirs.extend(other.dirs);
    }
}

/// The paths a stopped run recorded at `path` (`shown` as git names it); none when no run stopped.
/// A record that cannot be read, or that a run at another `HEAD` left, is the one-line refusal: the
/// guard must not exempt paths on a record it cannot trust.
fn read_progress(root: &Path, path: &Path, shown: &str) -> Result<Touched, String> {
    let what = format!("the record of a stopped migrate run, {shown},");
    let bytes = match std::fs::read(path) {
        Ok(bytes) => bytes,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Touched::default()),
        Err(e) => {
            return Err(format!(
                "{what} cannot be read ({e}); remove it if no run stopped here, then run again"
            ))
        }
    };
    let record: Record = serde_json::from_slice(&bytes).map_err(|e| {
        format!("{what} cannot be read ({e}); remove it if no run stopped here, then run again")
    })?;
    let head = head_of(root);
    if record.head != head {
        let short = |h: &str| h.chars().take(12).collect::<String>();
        return Err(format!(
            "{what} belongs to HEAD {}, and HEAD is {}; finish or undo that run by hand, remove it, then run again",
            short(&record.head),
            short(&head)
        ));
    }
    Ok(record.touched)
}

/// The record on disk: the `HEAD` it belongs to, and the paths the run writes and moves.
#[derive(Debug, serde::Serialize, serde::Deserialize)]
struct Record {
    head: String,
    touched: Touched,
}

/// Where the record of `root` lives: the full path, and the path as git names it (repo-relative
/// in a main checkout), for the refusals.
fn progress_path(root: &Path) -> Result<(PathBuf, String)> {
    let out = git(root, &["rev-parse", "--git-path", PROGRESS])?;
    let shown = String::from_utf8(out)
        .map_err(|_| anyhow!("the path of the git folder is not UTF-8"))?
        .trim_end_matches(['\n', '\r'])
        .to_string();
    Ok((root.join(&shown), shown))
}

/// The commit `HEAD` names; empty in a repository without one.
fn head_of(root: &Path) -> String {
    git(root, &["rev-parse", "--verify", "-q", "HEAD"])
        .map(|out| String::from_utf8_lossy(&out).trim().to_string())
        .unwrap_or_default()
}

/// Write the record at `path` atomically: a temporary file in the same folder, then a rename, so a
/// run that stops while it writes leaves the old record or the new one, never half of one.
fn write_progress(root: &Path, path: &Path, touched: &Touched) -> Result<()> {
    let record = Record {
        head: head_of(root),
        touched: touched.clone(),
    };
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let tmp = path.with_extension("progress.tmp");
    std::fs::write(&tmp, serde_json::to_vec(&record)?)
        .with_context(|| format!("cannot write {}", tmp.display()))?;
    std::fs::rename(&tmp, path).with_context(|| format!("cannot write {}", path.display()))
}

/// `paths` without each one that lies below another of them.
fn outermost(paths: &BTreeSet<String>) -> Vec<String> {
    paths
        .iter()
        .filter(|p| {
            !paths
                .iter()
                .any(|q| q != *p && p.starts_with(&format!("{q}/")))
        })
        .cloned()
        .collect()
}

/// The line that stages and commits what the runs recorded in `touched` wrote and moved.
/// It lists paths that exist now or that `HEAD` holds, so `git add` names each changed, new or
/// deleted file explicitly. The kept mapping goes in when new or changed, whichever run wrote it.
fn commit_line(root: &Path, touched: &Touched) -> Result<String, String> {
    commit_line_for(
        root,
        touched,
        "git commit -m 'docs(boxes): move the trackers to docs/boxes' --",
        true,
    )
}

/// [`commit_line`] with the commit `message` (the words up to the paths, ending in `--`) and
/// whether the kept mapping goes in when it changed.
pub(super) fn commit_line_for(
    root: &Path,
    touched: &Touched,
    message: &str,
    with_kept_mapping: bool,
) -> Result<String, String> {
    let head: BTreeSet<String> = git(root, &["ls-tree", "-r", "--name-only", "-z", "HEAD"])
        .map(|bytes| fields(&bytes).into_iter().filter_map(Result::ok).collect())
        .unwrap_or_default();
    let in_head = |p: &str| {
        let prefix = format!("{p}/");
        head.contains(p)
            || head
                .range(prefix.clone()..)
                .next()
                .is_some_and(|q| q.starts_with(&prefix))
    };
    let mut all: BTreeSet<String> = touched.files.union(&touched.dirs).cloned().collect();
    let kept_changed = with_kept_mapping
        && root.join(KEPT_MAPPING).is_file()
        && git(root, &["status", "--porcelain", "--", KEPT_MAPPING]).is_ok_and(|o| !o.is_empty());
    if kept_changed {
        all.insert(KEPT_MAPPING.to_string());
    }
    all.retain(|p| root.join(p).exists() || in_head(p));
    let quote = |paths: Vec<String>| -> Result<String, String> {
        paths
            .iter()
            .map(|p| {
                shell_quote(p).ok_or_else(|| {
                    format!("{p:?} holds a line break, so no one-line command can carry it; commit by hand")
                })
            })
            .collect::<Result<Vec<_>, _>>()
            .map(|words| words.join(" "))
    };
    let paths = quote(outermost(&all))?;
    // A run that moved only untracked files (caches gone, untracked verbs) has nothing to commit;
    // an empty pathspec would make `git add` take the whole tree.
    if paths.is_empty() {
        return Ok("none: git tracks nothing this run moved".to_string());
    }
    // The add names every path on its own command line: the recorder of ownership knows a path
    // only when `git add` is given it, and a folder (`git add -A -- <folder>`) names none, so the
    // foreign-index guard then refuses the commit as content of another session. `ls-files` lists
    // what `-A` would stage in those folders (changed, deleted and new files), and `xargs` passes
    // each path to `git add`.
    Ok(format!(
        "git ls-files -z -dmo --exclude-standard -- {paths} | xargs -0 git add -- && {message} {paths}"
    ))
}

/// The stages of an apply, in order; a run stopped after one is finished by a rerun.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Stage {
    /// The readmes, rewrites, box readmes and the kept mapping, at their places before the moves.
    Texts,
    /// The caches go; every verb and state folder moves to its staging place.
    Staging,
    /// The collection folders, and the entries left in an `archive/` under a box.
    Folders,
    /// Every staged folder moves to its place, then the old scripts folder goes.
    Verbs,
}

/// Apply `work` up to and including the stage `last` (a test stops early to prove a rerun
/// finishes). `keep` is the mapping to keep at [`KEPT_MAPPING`].
fn apply(root: &Path, work: &Work, keep: Option<&[u8]>, last: Stage) -> Result<()> {
    // 1. The texts, at their places before the moves.
    let write = |rel: &str, text: &[u8]| -> Result<()> {
        let path = root.join(rel);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)
                .with_context(|| format!("cannot make the folder of {rel}"))?;
        }
        std::fs::write(&path, text).with_context(|| format!("cannot write {rel}"))
    };
    for (post, text) in &work.plan.readmes {
        write(&work.pre_path(post), text.as_bytes())?;
    }
    for r in &work.plan.rewrites {
        write(&work.pre_path(&r.path), r.text.as_bytes())?;
    }
    for (path, text) in &work.plan.box_readmes {
        write(path, text.as_bytes())?;
    }
    // The kept mapping goes with the texts, not at the end: a run that stops and is run again
    // without `--mapping` must read the same mapping, or it would make boxes of one.
    if let Some(bytes) = keep {
        write(KEPT_MAPPING, bytes)?;
    }
    if last == Stage::Texts {
        return Ok(());
    }

    // 2. The caches go: they are regenerable, so they never move. Then every verb and state
    // folder moves to its staging place, so no move carries a sibling along and a rerun after a
    // stop at any stage finds what is left.
    for cache in &work.caches {
        match std::fs::remove_dir_all(root.join(cache)) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
                return Err(e).with_context(|| format!("cannot remove {cache}"))
            }
            _ => {}
        }
    }
    for v in work.verbs.iter().filter(|v| !v.staged) {
        move_path(root, &v.from, &staging(&v.to), v.tracked)?;
    }
    if last == Stage::Staging {
        return Ok(());
    }

    // 3. The collection folders.
    for f in &work.folders {
        if root.join(&f.to).exists() {
            for (from, to) in &f.files {
                move_path(root, from, to, work.scan.tracked.contains(from))?;
            }
        } else {
            // The archived entries move up inside the old folder first: a stop before the folder
            // move leaves plain entries that a rerun moves with the folder, never an `archive/`
            // under a box.
            let archive = format!("{}/archive/", f.from);
            for (from, _) in &f.files {
                if let Some(rest) = from.strip_prefix(&archive) {
                    let up = format!("{}/{rest}", f.from);
                    move_path(root, from, &up, work.scan.tracked.contains(from))?;
                }
            }
            remove_empty_tree(&root.join(&f.from).join("archive"));
            move_path(
                root,
                &f.from,
                &f.to,
                tracked_below(&work.scan.tracked, &f.from),
            )?;
        }
        let from = root.join(&f.from);
        remove_empty_tree(&from);
        // The lifecycle folder and `docs/trackers` go when they are left empty.
        for dir in from.ancestors().skip(1).take(2) {
            let _ = std::fs::remove_dir(dir);
        }
    }
    // Entries a run stopped by an older order of the moves left in an `archive/` under a box.
    for (from, to) in &work.leftovers {
        move_path(root, from, to, work.scan.tracked.contains(from))?;
        if let Some((dir, _)) = from.rsplit_once('/') {
            remove_empty_tree(&root.join(dir));
        }
    }
    if last == Stage::Folders {
        return Ok(());
    }

    // 4. Each staged verb and state folder moves to its place: after the collection folders, so a
    // collection folder moves whole and its verbs land in it. Then the staging folders and the old
    // scripts folder go, which hold nothing by now.
    for v in &work.verbs {
        move_path(root, &staging(&v.to), &v.to, v.tracked)?;
    }
    for verb_root in VERB_ROOTS {
        remove_empty_tree(&root.join(verb_root).join(STAGING));
    }
    remove_empty_tree(&root.join(OLD_SCRIPTS_DIR));
    Ok(())
}

/// Move `from` to `to` (both repo-relative) with `git mv` when git tracks it, else with `rename`,
/// making the parent of `to` first. A parent this call made is removed again when the move fails.
fn move_path(root: &Path, from: &str, to: &str, tracked: bool) -> Result<()> {
    let dest = root.join(to);
    let parent = dest.parent().map(Path::to_path_buf);
    let made = parent.as_deref().is_some_and(|p| !p.exists());
    if let Some(p) = &parent {
        std::fs::create_dir_all(p).with_context(|| format!("cannot make the folder of {to}"))?;
    }
    let moved = if tracked {
        git(root, &["mv", "--", from, to]).map(|_| ())
    } else {
        std::fs::rename(root.join(from), &dest).map_err(anyhow::Error::from)
    };
    moved
        .inspect_err(|_| {
            if let Some(p) = parent.as_deref().filter(|_| made) {
                let _ = std::fs::remove_dir(p);
            }
        })
        .with_context(|| format!("cannot move {from} to {to}"))
}

/// Remove `dir` and every folder below it that holds nothing, bottom up; a folder that holds a
/// file stays, and so do its parents.
pub(super) fn remove_empty_tree(dir: &Path) {
    if let Ok(entries) = std::fs::read_dir(dir) {
        for entry in entries.flatten() {
            if std::fs::symlink_metadata(entry.path()).is_ok_and(|m| m.is_dir()) {
                remove_empty_tree(&entry.path());
            }
        }
    }
    let _ = std::fs::remove_dir(dir);
}

/// Refresh the derived index of a checkout that has opted in; `None` for one that has not.
pub(super) async fn refresh_derived(root: &Path) -> Option<String> {
    match crate::librarian::derived::guard::opted_in(root) {
        Ok(true) => {}
        Ok(false) => return None,
        Err(e) => {
            return Some(format!(
                "not refreshed ({}); the next read refreshes it",
                one_line(&e)
            ))
        }
    }
    let at = root.to_path_buf();
    let done =
        tokio::task::spawn_blocking(move || crate::librarian::derived::reader::open_fresh(&at))
            .await;
    Some(match done {
        Ok(Ok(_)) => "refreshed".to_string(),
        Ok(Err(e)) => format!(
            "not refreshed ({}); the next read refreshes it",
            one_line(&e)
        ),
        Err(e) => format!("not refreshed ({e}); the next read refreshes it"),
    })
}

/// The `lifetime:` value of a readme's text, when it has one.
fn lifetime_of(text: &str) -> Option<String> {
    text.lines()
        .skip(1)
        .take_while(|l| l.trim_end() != "---")
        .find_map(|l| l.strip_prefix("lifetime:"))
        .map(|v| v.trim().to_string())
}

/// The answer of a run: the plan as lines or one JSON object. `applied` holds the derived-index
/// line and the commit line of an applied run.
fn render(
    json: bool,
    source: &MappingSource,
    work: &Work,
    applied: Option<(Option<String>, Result<String, String>)>,
) -> Outcome {
    let mapping_line = match &source.label {
        // Several collections and no mapping: say that `--mapping` groups them, and how, before the
        // operator applies and commits boxes of one.
        None if applied.is_none() && work.folders.len() >= 2 => "mapping: none (every collection becomes a box of one); --mapping <file> groups them: {\"boxes\": {\"<box>\": [\"<collection>\", ...]}}".to_string(),
        None => "mapping: none (every collection becomes a box of one)".to_string(),
        Some(label) => {
            let n = source.mapping.boxes.len();
            format!(
                "mapping: {label} ({n} {})",
                if n == 1 { "box" } else { "boxes" }
            )
        }
    };
    let plan = &work.plan;
    let old_text =
        |post: &str| -> Option<&String> { work.scan.text_files.get(&work.pre_path(post)) };
    let readmes: Vec<(String, Option<String>)> = plan
        .readmes
        .iter()
        .map(|(path, text)| {
            let before = work
                .scan
                .old
                .iter()
                .find(|o| work.pre_path(path).starts_with(&format!("{}/", o.dir)))
                .and_then(|o| o.readme.as_deref());
            let added = before.is_some_and(|b| lifetime_of(b).is_none());
            (path.clone(), lifetime_of(text).filter(|_| added))
        })
        .collect();
    let archived: BTreeSet<&str> = plan
        .moves
        .iter()
        .filter(|(from, _)| from.contains("/archive/"))
        .map(|(_, to)| to.as_str())
        .collect();
    let rewrites: Vec<(String, usize, bool)> = plan
        .rewrites
        .iter()
        .map(|r| {
            let gained = archived.contains(r.path.as_str())
                && old_text(&r.path).is_none_or(|t| !t.contains("\narchived:"));
            (r.path.clone(), r.count, gained)
        })
        .collect();
    let day = work.today.format("%Y-%m-%d").to_string();
    let nothing = work.nothing_to_apply();
    let boxes: BTreeSet<&str> = work
        .folders
        .iter()
        .filter_map(|f| f.to.strip_prefix(&format!("{BOXES_DIR}/")))
        .filter_map(|rest| rest.split_once('/').map(|(b, _)| b))
        .collect();
    let citations: usize = plan.rewrites.iter().map(|r| r.count).sum();
    // Entries left in an `archive/` under a box, by collection folder.
    let mut leftovers: BTreeMap<&str, usize> = BTreeMap::new();
    for (_, to) in &work.leftovers {
        if let Some((dir, _)) = to.rsplit_once('/') {
            *leftovers.entry(dir).or_default() += 1;
        }
    }
    let summary = if nothing && work.by_hand.is_empty() {
        "nothing to migrate".to_string()
    } else if nothing {
        format!(
            "nothing to migrate except the {} by-hand item(s) above",
            work.by_hand.len()
        )
    } else {
        let stats = format!(
            "{} collection folder(s) into {} box(es), {} file(s) moved, {} readme(s), {} new box(es), {} verb move(s), {} file(s) rewritten ({citations} citation(s)), {} by hand, {} problem(s)",
            work.folders.len(),
            boxes.len(),
            plan.moves.len() + work.leftovers.len(),
            plan.readmes.len(),
            plan.box_readmes.len(),
            work.verbs.len(),
            plan.rewrites.len(),
            work.by_hand.len(),
            plan.problems.len(),
        );
        match &applied {
            Some(_) => format!("{stats}; applied, nothing committed"),
            None if plan.problems.is_empty() => {
                format!("{stats}; a dry run, nothing written: run codescout box migrate --apply")
            }
            None => {
                format!("{stats}; a dry run, nothing written: fix the problems, then run it again")
            }
        }
    };
    let (derived, commit) = match &applied {
        Some((derived, commit)) => (derived.clone(), Some(commit.clone())),
        None => (None, None),
    };
    if json {
        let v = json!({
            "mapping": source.label,
            "moves": work.folders.iter().map(|f| json!({"from": f.from, "to": f.to, "files": f.files.len()}))
                .chain(leftovers.iter().map(|(dir, n)| json!({"from": format!("{dir}/archive"), "to": dir, "files": n})))
                .collect::<Vec<_>>(),
            "readmes": readmes.iter().map(|(p, l)| json!({"path": p, "lifetime": l})).collect::<Vec<_>>(),
            "boxes": plan.box_readmes.iter().map(|(p, _)| p).collect::<Vec<_>>(),
            "verbs": work.verbs.iter().map(|v| json!({"from": v.from, "to": v.to})).collect::<Vec<_>>(),
            "remove": work.old_scripts.then_some(OLD_SCRIPTS_DIR),
            "caches": work.caches,
            "rewrites": rewrites.iter().map(|(p, n, a)| json!({"path": p, "citations": n, "archived": a.then_some(&day)})).collect::<Vec<_>>(),
            "by_hand": work.by_hand.iter().map(|(p, r)| json!({"path": p, "reason": r})).collect::<Vec<_>>(),
            "skipped": work.scan.skipped.iter().filter(|_| !nothing).map(|(p, n)| json!({"prefix": p, "files": n})).collect::<Vec<_>>(),
            "problems": plan.problems,
            "summary": summary,
            "applied": applied.is_some(),
            "derived_index": derived,
            "commit": commit.as_ref().map(|c| c.as_ref().map_or_else(|e| e.clone(), |c| c.clone())),
        });
        return Outcome {
            code: 0,
            stdout: format!("{v}\n"),
        };
    }
    let mut out = format!("{mapping_line}\n");
    if nothing {
        for (path, reason) in &work.by_hand {
            out.push_str(&format!("by hand {path}: {reason}\n"));
        }
        out.push_str(&format!("{summary}\n"));
        match commit {
            Some(Ok(line)) => out.push_str(&format!("commit: {line}\n")),
            Some(Err(why)) => out.push_str(&format!("commit: by hand: {why}\n")),
            None => {}
        }
        return Outcome {
            code: 0,
            stdout: out,
        };
    }
    for f in &work.folders {
        out.push_str(&format!(
            "move {} -> {} ({} file(s))\n",
            f.from,
            f.to,
            f.files.len()
        ));
    }
    for (dir, n) in &leftovers {
        out.push_str(&format!("move {dir}/archive -> {dir} ({n} file(s))\n"));
    }
    for (path, lifetime) in &readmes {
        match lifetime {
            Some(l) => out.push_str(&format!("readme {path}: lifetime {l}\n")),
            None => out.push_str(&format!("readme {path}: citations\n")),
        }
    }
    for (path, _) in &plan.box_readmes {
        out.push_str(&format!("box {path}\n"));
    }
    for v in &work.verbs {
        out.push_str(&format!("verbs {} -> {}\n", v.from, v.to));
    }
    if work.old_scripts {
        out.push_str(&format!("remove {OLD_SCRIPTS_DIR} once the verbs moved"));
        match work.caches.len() {
            0 => out.push('\n'),
            n => out.push_str(&format!(", with its {n} cache folder(s)\n")),
        }
    }
    for (path, count, gained) in &rewrites {
        let tail = if *gained {
            format!(", archived: {day}")
        } else {
            String::new()
        };
        out.push_str(&format!("rewrite {path}: {count} citation(s){tail}\n"));
    }
    for (path, reason) in &work.by_hand {
        out.push_str(&format!("by hand {path}: {reason}\n"));
    }
    for (prefix, n) in &work.scan.skipped {
        out.push_str(&format!("skipped {prefix}: {n} file(s)\n"));
    }
    for p in &plan.problems {
        out.push_str(&format!("problem: {p}\n"));
    }
    out.push_str(&format!("summary: {summary}\n"));
    if let Some(derived) = derived {
        out.push_str(&format!("derived index: {derived}\n"));
    }
    match commit {
        Some(Ok(line)) => out.push_str(&format!("commit: {line}\n")),
        Some(Err(why)) => out.push_str(&format!("commit: by hand: {why}\n")),
        None => {}
    }
    Outcome {
        code: 0,
        stdout: out,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_refusal_names_the_count_and_the_first_folder_after_the_fixed_line() {
        let text = refusal_text(&[
            "docs/trackers/ledgers/a".into(),
            "docs/trackers/temp/z".into(),
        ]);
        let mut lines = text.lines();
        assert_eq!(lines.next(), Some(OLD_LAYOUT));
        assert_eq!(
            lines.next(),
            Some("found 2 old collection folder(s), the first docs/trackers/ledgers/a")
        );
    }

    // mutation: drop a default skip prefix from the usage, the kept mapping's path, or the undo.
    #[test]
    fn the_usage_names_the_default_skip_and_the_kept_mapping() {
        for prefix in crate::librarian::lifecycle::relayout::DEFAULT_SKIP {
            assert!(MIGRATE_USAGE.contains(&format!("\"{prefix}\"")), "{prefix}");
        }
        assert!(MIGRATE_USAGE.contains(KEPT_MAPPING));
        // The undo, and what it leaves behind: the untracked copies and the record of a stop.
        assert!(MIGRATE_USAGE.contains("git restore --staged . && git checkout -- ."));
        assert!(MIGRATE_USAGE.contains(&format!("git rev-parse --git-path {PROGRESS}")));
    }

    // mutation: `options` reads a literal `--help` and not `super::is_help_word`, and `-h` is lost.
    #[test]
    fn options_read_both_help_words() {
        for word in ["--help", "-h"] {
            assert!(options(&[word.to_string()]).unwrap().help, "{word}");
        }
    }

    #[test]
    fn options_read_the_flags_and_refuse_the_rest() {
        let w = |s: &[&str]| s.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(
            options(&w(&["--mapping", "m.json", "--apply"])).unwrap(),
            Options {
                mapping: Some("m.json".into()),
                apply: true,
                ..Options::default()
            }
        );
        assert_eq!(
            options(&w(&["--mapping=m.json", "--json"])).unwrap(),
            Options {
                mapping: Some("m.json".into()),
                json: true,
                ..Options::default()
            }
        );
        assert!(options(&w(&["--mapping"])).is_err());
        assert!(options(&w(&["--force"])).is_err());
    }

    /// `git <args>` in `dir` with an identity, asserting success.
    fn g(dir: &Path, args: &[&str]) -> String {
        let out = Command::new("git")
            .args(["-c", "user.name=t", "-c", "user.email=t@example.com"])
            .arg("-C")
            .arg(dir)
            .args(args)
            .output()
            .unwrap();
        assert!(out.status.success(), "git {args:?}: {:?}", out.stderr);
        String::from_utf8_lossy(&out.stdout).into_owned()
    }

    /// Write `text` at `rel` below `root`, making its folders.
    fn put(root: &Path, rel: &str, text: &str) {
        let p = root.join(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, text).unwrap();
    }

    /// A committed repository with the old layout: a box named like its collection with a sibling
    /// (`runtime`, `residuals` mapped into it), an archived entry, verb and state folders, root
    /// verbs with their test, a note, and untracked `__pycache__/` folders.
    fn old_repo() -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        g(root, &["init", "-q", "-b", "trunk"]);
        g(root, &["config", "commit.gpgsign", "false"]);
        let put = |rel: &str, text: &str| put(root, rel, text);
        put(
            "docs/trackers/ledgers/runtime/readme.md",
            "---\ntitle: Runtime\n---\nBody.\n",
        );
        put("docs/trackers/ledgers/runtime/2026-a.md", "a\n");
        put(
            "docs/trackers/ledgers/residuals/readme.md",
            "---\ntitle: Residuals\n---\nBody.\n",
        );
        put(
            "docs/trackers/ledgers/residuals/archive/2026-old.md",
            "---\ntitle: Old\n---\nold\n",
        );
        put(".codescout/box/scripts/residuals/x.py", "print('x')\n");
        put(".codescout/box/scripts/measure.py", "print('m')\n");
        put(
            ".codescout/box/scripts/tests/test_measure.py",
            "def test(): pass\n",
        );
        put(
            "docs/notes.md",
            "docs/trackers/ledgers/residuals/archive/2026-old.md and .codescout/box/scripts/residuals/x.py\n",
        );
        g(root, &["add", "-A"]);
        g(root, &["commit", "-q", "-m", "first"]);
        // The state folders and the caches are untracked.
        put(".codescout/box/state/residuals/s.json", "{}\n");
        put(".codescout/box/state/runtime/t.json", "{}\n");
        put(".codescout/box/scripts/residuals/__pycache__/x.pyc", "\0");
        put(".codescout/box/scripts/__pycache__/measure.pyc", "\0");
        dir
    }

    /// A committed repository already on `docs/boxes/` whose verbs are still at the old place: the
    /// collection `quality/bugs` with a verb and its test, root verbs with their test, an untracked
    /// verb, an untracked `__pycache__/`, and a state folder, which stays.
    fn boxes_repo() -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        g(root, &["init", "-q", "-b", "trunk"]);
        g(root, &["config", "commit.gpgsign", "false"]);
        let put = |rel: &str, text: &str| put(root, rel, text);
        put(
            "docs/boxes/quality/readme.md",
            "---\nkind: box\ntitle: Quality\n---\n",
        );
        put(
            "docs/boxes/quality/bugs/readme.md",
            "---\ntitle: Bugs\nlifetime: ledger\n---\n",
        );
        put("docs/boxes/quality/bugs/2026-a.md", "a\n");
        put(
            ".codescout/box/scripts/quality/bugs/find.py",
            "print('f')\n",
        );
        put(
            ".codescout/box/scripts/quality/bugs/tests/test_find.py",
            "def test(): pass\n",
        );
        put(".codescout/box/scripts/measure.py", "print('m')\n");
        put(
            ".codescout/box/scripts/tests/test_measure.py",
            "def test(): pass\n",
        );
        g(root, &["add", "-A"]);
        g(root, &["commit", "-q", "-m", "first"]);
        put(
            ".codescout/box/scripts/quality/bugs/draft.py",
            "print('d')\n",
        );
        put(
            ".codescout/box/scripts/quality/bugs/__pycache__/find.pyc",
            "\0",
        );
        put(".codescout/box/state/quality/bugs/s.json", "{}\n");
        dir
    }

    fn no_mapping() -> MappingSource {
        MappingSource {
            mapping: Mapping::default(),
            label: None,
            keep: None,
        }
    }

    /// The paths git tracks in `root`.
    fn tracked(root: &Path) -> BTreeSet<String> {
        g(root, &["ls-files"]).lines().map(str::to_string).collect()
    }

    /// Apply a whole run of `make()` with `source`, then a run stopped after each stage (and one in
    /// the middle of the staging) finished by a rerun: each ends with the tree of the whole run, and
    /// a plan after it has nothing to do. Returns the tree of the whole run.
    fn every_stop_is_finished(
        make: fn() -> tempfile::TempDir,
        source: &MappingSource,
    ) -> BTreeMap<String, Vec<u8>> {
        let whole = make();
        let work = prepare(whole.path(), source, today()).unwrap();
        assert_eq!(work.plan.problems, Vec::<String>::new());
        assert!(!work.nothing_to_do());
        apply(whole.path(), &work, None, Stage::Verbs).unwrap();
        let want = tree(whole.path());
        let after = prepare(whole.path(), source, today()).unwrap();
        assert!(after.nothing_to_do(), "{:?}", after.plan.problems);

        for stop in [Stage::Texts, Stage::Staging, Stage::Folders] {
            let part = make();
            let work = prepare(part.path(), source, today()).unwrap();
            apply(part.path(), &work, None, stop).unwrap();
            let rerun = prepare(part.path(), source, today()).unwrap();
            assert_eq!(rerun.plan.problems, Vec::<String>::new(), "{stop:?}");
            assert!(!rerun.nothing_to_do(), "{stop:?}");
            apply(part.path(), &rerun, None, Stage::Verbs).unwrap();
            assert_eq!(tree(part.path()), want, "{stop:?}");
            assert_eq!(tracked(part.path()), tracked(whole.path()), "{stop:?}");
            assert!(
                prepare(part.path(), source, today())
                    .unwrap()
                    .nothing_to_do(),
                "{stop:?}"
            );
        }

        // A stop in the middle of the staging: one folder staged, the others not yet moved.
        let part = make();
        let work = prepare(part.path(), source, today()).unwrap();
        apply(part.path(), &work, None, Stage::Texts).unwrap();
        let first = &work.verbs[0];
        move_path(part.path(), &first.from, &staging(&first.to), first.tracked).unwrap();
        let rerun = prepare(part.path(), source, today()).unwrap();
        assert_eq!(rerun.plan.problems, Vec::<String>::new());
        assert!(rerun.verbs.iter().any(|v| v.staged));
        apply(part.path(), &rerun, None, Stage::Verbs).unwrap();
        assert_eq!(tree(part.path()), want);
        assert_eq!(tracked(part.path()), tracked(whole.path()));

        // A stop in the middle of the verb stage: one folder at its place, the others staged. The
        // rerun moves the others and nothing twice.
        let part = make();
        let work = prepare(part.path(), source, today()).unwrap();
        apply(part.path(), &work, None, Stage::Folders).unwrap();
        let first = &work.verbs[0];
        move_path(part.path(), &staging(&first.to), &first.to, first.tracked).unwrap();
        let rerun = prepare(part.path(), source, today()).unwrap();
        assert_eq!(rerun.plan.problems, Vec::<String>::new());
        assert_eq!(rerun.verbs.len(), work.verbs.len() - 1);
        assert!(rerun.verbs.iter().all(|v| v.staged && v.to != first.to));
        apply(part.path(), &rerun, None, Stage::Verbs).unwrap();
        assert_eq!(tree(part.path()), want);
        assert_eq!(tracked(part.path()), tracked(whole.path()));
        want
    }

    fn mapping() -> MappingSource {
        MappingSource {
            mapping: parse_mapping(r#"{"boxes": {"runtime": ["runtime", "residuals"]}}"#).unwrap(),
            label: Some("m".into()),
            keep: None,
        }
    }

    /// Every file under `root` but `.git`, with its bytes.
    fn tree(root: &Path) -> BTreeMap<String, Vec<u8>> {
        let mut files = Vec::new();
        let mut problems = Vec::new();
        files_below(root, "", &mut files, &mut problems);
        files
            .into_iter()
            .map(|f| f.trim_start_matches('/').to_string())
            .filter(|f| !f.starts_with(".git/"))
            .map(|f| {
                let bytes = std::fs::read(root.join(&f)).unwrap();
                (f, bytes)
            })
            .collect()
    }

    fn today() -> NaiveDate {
        NaiveDate::from_ymd_opt(2026, 11, 25).unwrap()
    }

    // The printed line commits through the repository's own guards, as typed. The recorder of
    // `git add` knows a path only when the command line names it, and the foreign-index guard
    // refuses a pathspec commit that captures a path with no owner. A peer's staged file is in the
    // index when the line runs, and must stay there. The staged renames of the moves are reset
    // first: this test runs the line, not the moves, as one session.
    // mutation: the line stages a folder (`git add -A -- <folder>`), which names no path.
    #[test]
    #[cfg(target_os = "linux")]
    fn the_printed_line_commits_through_the_repos_commit_guard() {
        let repo = old_repo();
        let root = repo.path();
        let work = prepare(root, &mapping(), today()).unwrap();
        apply(root, &work, None, Stage::Verbs).unwrap();
        let line = commit_line(root, &work.touched(false)).unwrap();
        g(root, &["reset", "-q"]);
        for dir in ["scripts", "bundled"] {
            let copy = Command::new("cp")
                .arg("-r")
                .arg(Path::new(env!("CARGO_MANIFEST_DIR")).join(dir))
                .arg(root.join(dir))
                .status()
                .unwrap();
            assert!(copy.success(), "cp -r {dir}");
        }
        for (hook, script) in [
            ("post-index-change", "post-index-change-stage-log.sh"),
            ("pre-commit", "pre-commit-foreign-index.sh"),
        ] {
            let path = root.join(".git/hooks").join(hook);
            std::fs::write(
                &path,
                format!(
                    "#!/usr/bin/env bash\nexec \"$(git rev-parse --show-toplevel)/scripts/{script}\" \"$@\"\n"
                ),
            )
            .unwrap();
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
        let as_session = |sid: &str, line: &str| {
            let mut cmd = Command::new("sh");
            cmd.args(["-c", line])
                .current_dir(root)
                .env("CLAUDE_CODE_SESSION_ID", sid);
            for var in crate::util::git_env::GIT_REDIRECTING_ENV {
                cmd.env_remove(var);
            }
            for var in [
                "CODEX_SESSION_ID",
                "CODEX_THREAD_ID",
                "CODESCOUT_CONTEXT_FILE",
                "CODESCOUT_USAGE_DB",
                "ANTIGRAVITY_AGENT",
                "ANTIGRAVITY_CONVERSATION_ID",
                "ANTIGRAVITY_SOURCE_METADATA",
            ] {
                cmd.env_remove(var);
            }
            cmd.output().unwrap()
        };
        std::fs::write(root.join("peer.txt"), "a peer's file\n").unwrap();
        assert!(as_session("sid-peer", "git add -- peer.txt")
            .status
            .success());

        let out = as_session("sid-a", &line);

        assert!(
            out.status.success(),
            "{line}\n{}",
            String::from_utf8_lossy(&out.stderr)
        );
        let committed = g(root, &["show", "--name-only", "--format=", "HEAD"]);
        assert!(
            committed.contains("docs/boxes/runtime/residuals/2026-old.md"),
            "{committed}"
        );
        assert!(!committed.contains("peer.txt"), "{committed}");
        assert_eq!(
            g(root, &["diff", "--cached", "--name-only"]).trim(),
            "peer.txt"
        );
    }

    // A plan whose only items are by-hand fixes has nothing for `--apply` to write, so the dry run
    // does not send the operator there, and an `--apply` writes nothing.
    // mutation: `nothing_to_apply` counts the by-hand items as work again.
    #[test]
    fn a_plan_of_by_hand_items_alone_does_not_say_to_run_apply() {
        let repo = old_repo();
        let root = repo.path();
        let work = prepare(root, &mapping(), today()).unwrap();
        apply(root, &work, None, Stage::Verbs).unwrap();
        // A frontmatter is never rewritten: a citation in one is listed by hand and nothing else.
        std::fs::write(
            root.join("docs/fm.md"),
            "---\nsource: docs/trackers/ledgers/runtime/2026-a.md\n---\nBody.\n",
        )
        .unwrap();
        g(root, &["add", "-A"]);
        g(root, &["commit", "-q", "-m", "migrated"]);
        let work = prepare(root, &mapping(), today()).unwrap();
        assert!(!work.by_hand.is_empty(), "the citation in the frontmatter");
        let text = render(false, &mapping(), &work, None).stdout;
        assert!(
            text.contains("nothing to migrate except the 1 by-hand item(s) above"),
            "{text}"
        );
        assert!(!text.contains("--apply"), "{text}");
    }

    // A dry run with several collections and no mapping makes a box of each; the operator who wanted
    // them grouped learned it only after the commit. The line says that `--mapping` groups them and
    // shows the file. One collection, or a mapping given, has no such tail.
    // mutation: the tail is printed for one collection, with a mapping, or not at all.
    #[test]
    fn a_dry_run_without_a_mapping_says_that_mapping_groups_the_collections() {
        let repo = old_repo();
        let root = repo.path();
        let none = MappingSource {
            mapping: Mapping::default(),
            label: None,
            keep: None,
        };
        let work = prepare(root, &none, today()).unwrap();
        assert!(work.folders.len() >= 2, "{:?}", work.folders.len());
        let text = render(false, &none, &work, None).stdout;
        let first = text.lines().next().unwrap();
        assert!(
            first.starts_with("mapping: none (every collection becomes a box of one)")
                && first.contains("--mapping <file> groups them: {\"boxes\": {\"<box>\": [\"<collection>\", ...]}}"),
            "{first}"
        );
        // A mapping given: no tail.
        let given = prepare(root, &mapping(), today()).unwrap();
        let text = render(false, &mapping(), &given, None).stdout;
        assert!(
            !text.lines().next().unwrap().contains("--mapping"),
            "{text}"
        );
    }

    // A run that stops after any stage is finished by a rerun, and the end is the end of one whole
    // run: the same files with the same bytes, the same tracked paths, and a third plan with nothing
    // to do. The verbs of the root ledger's box land in its collection folders, the root verbs and
    // their test in `docs/boxes/scripts/`, and the state folders nest; the caches are gone, and so is
    // the old scripts folder.
    // mutation: write the texts after the moves (a rerun then sees no old folder and leaves the
    // readmes and citations unwritten), drop the staging rerun, move a staged folder twice, land the
    // verbs before the collection folders move, or leave a cache or the old scripts folder behind.
    #[test]
    fn a_run_stopped_after_any_stage_is_finished_by_a_rerun() {
        fn make() -> tempfile::TempDir {
            old_repo()
        }
        let want = every_stop_is_finished(make, &mapping());
        assert!(
            want.contains_key("docs/boxes/runtime/residuals/2026-old.md"),
            "{:?}",
            want.keys()
        );
        for path in [
            "docs/boxes/runtime/residuals/scripts/x.py",
            "docs/boxes/scripts/measure.py",
            "docs/boxes/scripts/tests/test_measure.py",
            ".codescout/box/state/runtime/runtime/t.json",
            ".codescout/box/state/runtime/residuals/s.json",
        ] {
            assert!(want.contains_key(path), "{path}: {:?}", want.keys());
        }
        assert!(
            !want
                .keys()
                .any(|k| k.contains(STAGING) || k.contains("__pycache__")),
            "{:?}",
            want.keys()
        );
        assert!(
            !want
                .keys()
                .any(|k| k.starts_with(".codescout/box/scripts/")),
            "{:?}",
            want.keys()
        );
        // A citation of an archived entry names the place it lands, not an `archive/` below it.
        assert_eq!(
            String::from_utf8_lossy(&want["docs/notes.md"]),
            "docs/boxes/runtime/residuals/2026-old.md and docs/boxes/runtime/residuals/scripts/x.py\n"
        );
    }

    // The verbs of a repository already on `docs/boxes/` move into the box folders, through every
    // stop: tracked files stay tracked at their new place, an untracked verb moves by rename (git
    // does not track it until the commit line runs), the cache does not move, the state folder
    // stays, and the old scripts folder is gone.
    // mutation: plan no verb move when no tracker folder moves, move a tracked verb with a plain
    // rename, move the state folder, or carry a `__pycache__/` along.
    #[test]
    fn a_run_stopped_after_the_verb_stage_is_finished_by_a_rerun() {
        let first = prepare(boxes_repo().path(), &no_mapping(), today()).unwrap();
        let mut moves: Vec<(&str, &str)> = first
            .verbs
            .iter()
            .map(|v| (v.from.as_str(), v.to.as_str()))
            .collect();
        moves.sort();
        assert_eq!(
            moves,
            [
                (
                    ".codescout/box/scripts/measure.py",
                    "docs/boxes/scripts/measure.py"
                ),
                (
                    ".codescout/box/scripts/quality/bugs",
                    "docs/boxes/quality/bugs/scripts"
                ),
                (".codescout/box/scripts/tests", "docs/boxes/scripts/tests"),
            ]
        );
        fn make() -> tempfile::TempDir {
            boxes_repo()
        }
        let want = every_stop_is_finished(make, &no_mapping());
        for path in [
            "docs/boxes/quality/bugs/scripts/find.py",
            "docs/boxes/quality/bugs/scripts/tests/test_find.py",
            "docs/boxes/quality/bugs/scripts/draft.py",
            "docs/boxes/scripts/measure.py",
            "docs/boxes/scripts/tests/test_measure.py",
            ".codescout/box/state/quality/bugs/s.json",
        ] {
            assert!(want.contains_key(path), "{path}: {:?}", want.keys());
        }
        assert!(
            !want
                .keys()
                .any(|k| k.starts_with(".codescout/box/scripts") || k.contains("__pycache__")),
            "{:?}",
            want.keys()
        );
        let repo = boxes_repo();
        let work = prepare(repo.path(), &no_mapping(), today()).unwrap();
        apply(repo.path(), &work, None, Stage::Verbs).unwrap();
        let tracked = tracked(repo.path());
        assert!(tracked.contains("docs/boxes/quality/bugs/scripts/find.py"));
        assert!(tracked.contains("docs/boxes/scripts/tests/test_measure.py"));
        assert!(!tracked.contains("docs/boxes/quality/bugs/scripts/draft.py"));
        assert!(!tracked
            .iter()
            .any(|p| p.starts_with(".codescout/box/scripts")));
    }

    // mutation: count a dirty path outside what the run writes, or miss one inside a moved folder, a
    // verb's new place, its staging place, or a root verb.
    #[test]
    fn touched_by_names_the_dirty_paths_the_run_writes_or_moves() {
        let repo = old_repo();
        let work = prepare(repo.path(), &mapping(), today()).unwrap();
        let dirty = [
            "docs/notes.md".to_string(),
            "docs/trackers/ledgers/runtime/2026-a.md".to_string(),
            ".codescout/box/scripts/residuals/x.py".to_string(),
            "docs/boxes/runtime/residuals/scripts/x.py".to_string(),
            ".codescout/box/scripts/.migrating/runtime/residuals/scripts/x.py".to_string(),
            ".codescout/box/scripts/measure.py".to_string(),
            "docs/boxes/scripts/tests/test_measure.py".to_string(),
            "docs/other.md".to_string(),
            "docs/boxes/scripts/other.py".to_string(),
        ];
        assert_eq!(
            work.touched_by(&dirty, false),
            [
                ".codescout/box/scripts/.migrating/runtime/residuals/scripts/x.py",
                ".codescout/box/scripts/measure.py",
                ".codescout/box/scripts/residuals/x.py",
                "docs/boxes/runtime/residuals/scripts/x.py",
                "docs/boxes/scripts/tests/test_measure.py",
                "docs/notes.md",
                "docs/trackers/ledgers/runtime/2026-a.md",
            ]
        );
        assert_eq!(
            work.touched_by(&[KEPT_MAPPING.to_string()], true),
            [KEPT_MAPPING]
        );
        assert!(work
            .touched_by(&[KEPT_MAPPING.to_string()], false)
            .is_empty());
        // A repository already on `docs/boxes/`: the verb folders and their new places.
        let repo = boxes_repo();
        let work = prepare(repo.path(), &no_mapping(), today()).unwrap();
        let dirty = [
            ".codescout/box/scripts/quality/bugs/find.py".to_string(),
            "docs/boxes/quality/bugs/scripts/find.py".to_string(),
            "docs/boxes/quality/bugs/2026-a.md".to_string(),
        ];
        assert_eq!(
            work.touched_by(&dirty, false),
            [
                ".codescout/box/scripts/quality/bugs/find.py",
                "docs/boxes/quality/bugs/scripts/find.py",
            ]
        );
    }

    // A `__pycache__/` folder below the old scripts folder is regenerable: it is neither moved nor a
    // problem, even in a folder of a collection that is gone, and it goes with the old folder. A
    // folder that holds nothing but caches still has work to do: its removal.
    // mutation: move a cache with its folder, count a folder of caches as a gone collection, or call
    // a scripts folder of caches nothing to do.
    #[test]
    fn a_pycache_folder_under_an_old_verb_folder_is_not_moved_and_is_no_problem() {
        let repo = boxes_repo();
        put(
            repo.path(),
            ".codescout/box/scripts/quality/gone/__pycache__/x.pyc",
            "\0",
        );
        let work = prepare(repo.path(), &no_mapping(), today()).unwrap();
        assert_eq!(work.plan.problems, Vec::<String>::new());
        assert!(!work.verbs.iter().any(|v| v.from.contains("gone")));
        apply(repo.path(), &work, None, Stage::Verbs).unwrap();
        let after = tree(repo.path());
        assert!(
            !after.keys().any(|k| k.contains("__pycache__")),
            "{:?}",
            after.keys()
        );
        assert!(!repo.path().join(".codescout/box/scripts").exists());

        // Nothing but caches left.
        let repo = boxes_repo();
        let work = prepare(repo.path(), &no_mapping(), today()).unwrap();
        apply(repo.path(), &work, None, Stage::Verbs).unwrap();
        put(
            repo.path(),
            ".codescout/box/scripts/__pycache__/m.pyc",
            "\0",
        );
        put(
            repo.path(),
            ".codescout/box/scripts/a/b/__pycache__/m.pyc",
            "\0",
        );
        let work = prepare(repo.path(), &no_mapping(), today()).unwrap();
        assert_eq!(work.plan.problems, Vec::<String>::new());
        assert!(work.verbs.is_empty());
        assert!(!work.nothing_to_do());
        apply(repo.path(), &work, None, Stage::Verbs).unwrap();
        assert!(!repo.path().join(".codescout/box/scripts").exists());
        assert!(prepare(repo.path(), &no_mapping(), today())
            .unwrap()
            .nothing_to_do());
    }

    // A verb whose place is taken refuses the run before any move: a folder or a root verb already at
    // the new place, two old folders bound for one place, or verbs bound for a folder the collection
    // brings along. A verb folder of a collection that is gone, and a file outside a collection
    // folder, are problems too.
    // mutation: drop any one of these checks, or let a refused move still be planned.
    #[test]
    fn a_verb_whose_place_is_taken_or_whose_collection_is_gone_is_a_problem() {
        let repo = boxes_repo();
        put(
            repo.path(),
            "docs/boxes/quality/bugs/scripts/other.py",
            "print(1)\n",
        );
        put(repo.path(), "docs/boxes/scripts/measure.py", "print(2)\n");
        put(
            repo.path(),
            ".codescout/box/scripts/quality/gone/x.py",
            "x\n",
        );
        put(
            repo.path(),
            ".codescout/box/scripts/quality/loose.py",
            "x\n",
        );
        let work = prepare(repo.path(), &no_mapping(), today()).unwrap();
        assert_eq!(
            work.plan.problems,
            [
                ".codescout/box/scripts/quality holds 1 file(s) outside a collection folder, the first .codescout/box/scripts/quality/loose.py; move them by hand into the scripts/ folder of their collection",
                ".codescout/box/scripts/quality/gone holds the verbs of quality/gone, and no collection docs/boxes/quality/gone exists; move them by hand or remove them",
                "docs/boxes/quality/bugs/scripts exists; .codescout/box/scripts/quality/bugs cannot move there: it still holds 1 file(s) git does not track, the first .codescout/box/scripts/quality/bugs/draft.py, and git still tracks 2 file(s) there, the first .codescout/box/scripts/quality/bugs/find.py; move each into docs/boxes/quality/bugs/scripts/ (mv, or git mv for a tracked one) or remove it, then run codescout box migrate again",
                "docs/boxes/scripts/measure.py exists; .codescout/box/scripts/measure.py cannot move there: git still tracks it; merge it into docs/boxes/scripts/measure.py by hand or remove it (git rm), then run codescout box migrate again",
            ]
        );

        // The old layout: a folder of the old form and one of the new form, both bound for the
        // collection that lands this run, which brings its own `scripts/`; and a folder of the root
        // ledger, whose verbs are the root verbs.
        let repo = old_repo();
        put(
            repo.path(),
            ".codescout/box/scripts/runtime/residuals/y.py",
            "y\n",
        );
        put(
            repo.path(),
            "docs/trackers/ledgers/residuals/scripts/z.py",
            "z\n",
        );
        put(
            repo.path(),
            ".codescout/box/scripts/runtime/runtime/w.py",
            "w\n",
        );
        let work = prepare(repo.path(), &mapping(), today()).unwrap();
        assert_eq!(
            work.plan.problems,
            [
                ".codescout/box/scripts/residuals and .codescout/box/scripts/runtime/residuals would both move to docs/boxes/runtime/residuals/scripts; merge them by hand",
                ".codescout/box/scripts/runtime/runtime holds verbs of the root ledger runtime/runtime, whose verbs are the root verbs; move them by hand into docs/boxes/scripts/",
                "docs/boxes/runtime/residuals/scripts gets the verbs of .codescout/box/scripts/residuals and the scripts/ folder of docs/trackers/ledgers/residuals; merge them by hand",
            ]
        );
    }

    // The staging folder holds verbs an older codescout staged at `.migrating/<box>/<key>/` (its
    // staging place for `<box>/<key>/`): the run refuses and names the move to this run's staging
    // place; after that move the rerun finishes it.
    // mutation: say no destination, name another one, or move the leftover as it is.
    #[test]
    fn a_leftover_of_an_older_run_in_the_staging_folder_names_its_destination() {
        let repo = boxes_repo();
        let root = repo.path();
        std::fs::create_dir_all(root.join(".codescout/box/scripts/.migrating/quality")).unwrap();
        g(
            root,
            &[
                "mv",
                ".codescout/box/scripts/quality/bugs",
                ".codescout/box/scripts/.migrating/quality/bugs",
            ],
        );
        let work = prepare(root, &no_mapping(), today()).unwrap();
        let at = ".codescout/box/scripts/.migrating/quality/bugs";
        let command = format!("git mv {at} {at}.up && mkdir {at} && git mv {at}.up {at}/scripts");
        assert_eq!(
            work.plan.problems,
            [format!(
                "{at} holds the verbs of quality/bugs that an older codescout staged there; move them to {at}/scripts, where this run stages them, then run again: {command}"
            )]
        );
        let out = Command::new("sh")
            .arg("-c")
            .arg(&command)
            .current_dir(root)
            .output()
            .unwrap();
        assert!(out.status.success(), "{out:?}");
        let work = prepare(root, &no_mapping(), today()).unwrap();
        assert_eq!(work.plan.problems, Vec::<String>::new());
        assert!(work
            .verbs
            .iter()
            .any(|v| v.staged && v.to == "docs/boxes/quality/bugs/scripts"));
        apply(root, &work, None, Stage::Verbs).unwrap();
        assert!(root
            .join("docs/boxes/quality/bugs/scripts/find.py")
            .is_file());
        assert!(!root.join(".codescout/box/scripts").exists());
    }

    // A mapped box whose verb folder an older codescout already moved to `<old>/<box>/<key>/` has no
    // one-level folder left: its verbs move to the collection's `scripts/` folder, with no problem.
    // mutation: refuse a two-level folder of a mapped box as nested, or move it one level too deep.
    #[test]
    fn a_mapped_box_whose_verbs_an_older_run_moved_is_unaffected() {
        let repo = old_repo();
        let root = repo.path();
        std::fs::create_dir_all(root.join(".codescout/box/scripts/runtime")).unwrap();
        g(
            root,
            &[
                "mv",
                ".codescout/box/scripts/residuals",
                ".codescout/box/scripts/runtime/residuals",
            ],
        );
        g(root, &["commit", "-q", "-m", "an older run's verb stage"]);
        let work = prepare(root, &mapping(), today()).unwrap();
        assert_eq!(work.plan.problems, Vec::<String>::new());
        assert!(work
            .verbs
            .iter()
            .any(|v| v.from == ".codescout/box/scripts/runtime/residuals"
                && v.to == "docs/boxes/runtime/residuals/scripts"));
        apply(root, &work, None, Stage::Verbs).unwrap();
        assert!(root
            .join("docs/boxes/runtime/residuals/scripts/x.py")
            .is_file());
        assert!(!root
            .join("docs/boxes/runtime/residuals/scripts/residuals")
            .exists());
    }

    // An untracked verb file moves by rename; the dry run says whether the printed commit line adds
    // it: it does below a folder the line adds (a tracked verb folder, or a collection folder of the
    // old layout, which takes a wholly untracked verb folder too), else it stays untracked.
    // mutation: list no untracked verb, list a cache or a state file, or say the line adds a file it
    // does not add.
    #[test]
    fn an_untracked_verb_file_is_listed_by_hand_in_both_layouts() {
        let adds = "untracked; it moves with its folder, and the commit line adds it";
        let stays = "untracked; it moves, and stays untracked: the commit line does not add it";
        let listed = |work: &Work| -> Vec<(String, String)> {
            work.by_hand
                .iter()
                .filter(|(_, why)| why.starts_with("untracked;"))
                .cloned()
                .collect()
        };
        let want = |pairs: &[(&str, &str)]| -> Vec<(String, String)> {
            pairs
                .iter()
                .map(|(p, w)| (p.to_string(), w.to_string()))
                .collect()
        };

        let repo = boxes_repo();
        let root = repo.path();
        put(
            root,
            "docs/boxes/quality/recon/readme.md",
            "---\ntitle: Recon\n---\n",
        );
        g(root, &["add", "-A", "docs/boxes"]);
        g(root, &["commit", "-q", "-m", "recon"]);
        put(root, ".codescout/box/scripts/quality/recon/r.py", "r\n");
        put(root, ".codescout/box/scripts/new.py", "n\n");
        let work = prepare(root, &no_mapping(), today()).unwrap();
        assert_eq!(work.plan.problems, Vec::<String>::new());
        assert_eq!(
            listed(&work),
            want(&[
                ("docs/boxes/quality/bugs/scripts/draft.py", adds),
                ("docs/boxes/quality/recon/scripts/r.py", stays),
                ("docs/boxes/scripts/new.py", stays),
            ])
        );

        let repo = old_repo();
        let root = repo.path();
        put(
            root,
            "docs/trackers/ledgers/extra/readme.md",
            "---\ntitle: Extra\n---\n",
        );
        g(root, &["add", "-A", "docs/trackers"]);
        g(root, &["commit", "-q", "-m", "extra"]);
        put(root, ".codescout/box/scripts/extra/e.py", "e\n");
        put(root, ".codescout/box/scripts/residuals/u.py", "u\n");
        let work = prepare(root, &mapping(), today()).unwrap();
        assert_eq!(work.plan.problems, Vec::<String>::new());
        assert_eq!(
            listed(&work),
            want(&[
                ("docs/boxes/extra/extra/scripts/e.py", adds),
                ("docs/boxes/runtime/residuals/scripts/u.py", adds),
            ])
        );
    }
}
