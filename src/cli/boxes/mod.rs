//! `codescout box [<target> [<verb> [args…]]]` — open a box.
//!
//! A target is a box key, a collection's address `<box>/<collection>` (`<collection>` may be
//! `<group>/…/<name>`), a group folder (read as a box of its collections), or a collection's bare name
//! when one box holds it; a box key wins over a bare collection name. A box of one collection is
//! that collection; a box of several opens its own view, and a core verb on it runs over its
//! collections or in the one its entry, kind or verb names (`on_box`).
//! A collection lives in `docs/boxes/<box>/<collection>/`, its verbs in
//! `docs/boxes/<box>/<collection>/scripts/` and its state in
//! `.codescout/box/state/<box>/<collection>/`. The root box is the repository itself: its index is
//! `.codescout/harness.md` and its verbs sit in `docs/boxes/scripts/`.
//!
//! Opening a collection's box prints what the box declares and lists its own verbs from the file
//! names and the first docstring line, and starts no Python. The root view runs `py status`, which
//! starts the interpreter when the environment is current. Every view starts with the one line of
//! the core, and the first box call of a session with the core card in its place.
//!
//! The core is `add`, `check`, `close`, `decisions`, `edit`, `end`, `find`, `graph`, `help`,
//! `list`, `now`, `promote`, `reaffirm`, `show`, `supersede` and `timeline`: the binary answers
//! them before it looks for a script, and the names are reserved in every box. `add`, `close`,
//! `edit`, `end`, `now`, `promote`, `reaffirm` and `supersede` write through the `doc` door,
//! which is async, so it runs in the async path of [`run`] (`write_run`, as a make runs in
//! `make_run`), and the sync [`evaluate`] refuses it. So does `find --meaning`, which asks the
//! semantic index through the same door (`meaning_run`); `find` without `--meaning` reads the
//! folder in the sync path. A script with a core name, or with the name of a natural verb of the
//! types of its collection, is never run, except `check.py`, which runs after the core `check`; the
//! open view lists the others as `shadowed scripts, never run:`. A script of a box of one
//! collection is shadowed by the same names. The keys `help` (`codescout box help`), `new` (`codescout box
//! new`), `flush` (`codescout box flush`), `migrate` (`codescout box migrate`, which moves the old
//! tracker layout and is the one command besides `help` that runs on it), `scratch` (`codescout box
//! scratch`, the notes of the session in a box outside git: `scratch.rs`), `at` (`codescout box at
//! <path>`, what rests on a file, for a harness hook after a native call: `at.rs`),
//! `decisions`, `timeline` and `graph` (the same three verbs over every box, with no key) are reserved, and so
//! is every core verb name ([`root::is_reserved_key`]): no box has them.
//!
//! Any other core verb in the place of the key acts on the root ledger `runtime`: `codescout box add
//! --title T` is `codescout box runtime add --title T`, moved one place by [`root::root_form`]. A
//! root script `docs/boxes/scripts/<verb>.py` in the place of the key runs as a root verb, with no
//! ledger (`as_root_verb`). Both rewrites happen once per call, in `moved`, before any part of the
//! dispatch reads it. A live box key wins over a root script of its name; a core verb name is a
//! reserved key ([`root::is_reserved_key`]), and a key-less core verb that a live box has as its key
//! is refused in one line ([`root::refusal`]). Their usage row has a `null` key. A
//! repository with no root ledger refuses a moved core verb with the command that makes it, except
//! `add`, which makes it, and the reads that need none ([`root::refusal`]).
//!
//! A natural verb of a typed collection, such as `fix` or `block`, is `close` or `edit` of its target
//! status, rewritten in `moved` too ([`natural::apply`]); its answer says what it was read as, and its
//! usage row names that core verb.
//!
//! `codescout box new` lists the templates, built in or folders `.codescout/box/templates/<name>/` of
//! the repository; `codescout box new <template> <box>/<collection> --title "<title>"` takes a
//! template folder by name or by path, copies its verbs and their tests into the repository,
//! writes the readme of the collection from it (and the box readme when the box has none) and
//! prints the commit line. The collection owns the copies from then on.
//!
//! The first box write of a repository, a key-less `codescout box add` or a `codescout box new`, makes
//! the root index and the root ledger when they are missing and prints the commit line
//! ([`skeleton`]); no other call does. A read makes neither: the root view says what is missing.
//!
//! Exit codes: `0` shown, `2` not shown (a `NOT SHOWN — <reason>` line, as on `codescout
//! hot-view`) or a refusal (a `NOT DONE — <reason>` line). A verb's own exit code passes through.
//! `check` adds `1` (findings) and passes through a non-zero `check.py` code. Running a verb adds
//! `1` when the commit step failed (a hook refused, or the commit could not be identified).

mod at;
pub mod batch;
mod changes;
pub mod check;
pub mod commit;
mod contract;
pub mod core;
pub mod door;
pub mod end;
mod entry_facts;
mod files;
pub mod flush;
pub mod graph;
mod guard;
pub mod judge;
#[cfg(test)]
mod judge_fixtures;
pub mod layout;
pub(crate) mod liveness;
mod merge_entry;
pub mod migrate;
mod moves;
pub mod mv;
mod names;
mod natural;
pub use names::reserved_words;
pub mod new;
mod on_box;
pub mod open;
pub mod pending;
pub mod promote;
pub mod read;
pub mod readme;
pub mod record;
mod replay;
pub mod roles;
pub mod root;
pub mod run_verb;
mod scratch;
mod script_index;
mod skeleton;
mod target;
pub mod templates;
pub mod timeline;
mod topics;
pub mod umbrella;
mod usage;
mod verb_slot;
pub mod write;
use std::path::{Path, PathBuf};

use anyhow::{anyhow, Context, Result};
use chrono::{NaiveDate, Utc};
use clap::Args;
use serde_json::json;
use usage::{record_box_run, usage_input};

use crate::cli::hot_view::{not_shown, one_line, Outcome};
use crate::librarian::current_project::lookup_git_root;
use crate::librarian::kg::repo_graph::RepoGraph;

/// The `schema_version` emitted by versioned `codescout box ... --json` surfaces.
/// Raised only on breaking key removals, renames, or type/meaning changes; additive keys keep it.
pub(crate) const READ_SCHEMA_VERSION: u64 = 2;
use crate::util::self_exe::self_exe;

pub use self::core::Session;
pub use merge_entry::merge_driver;
pub use names::{plain_name, verbs, Verb};
pub use open::ROOT_INDEX;

#[derive(Debug, Clone, PartialEq, Eq, Args)]
#[command(disable_help_flag = true)]
pub struct BoxArgs {
    /// The target: a box key such as `quality`, a collection's address `<box>/<collection>`, such as
    /// `quality/bugs`, or a collection's bare name, such as `bugs`, when one box holds it; a box key
    /// wins over a bare collection name. Without one, the root box opens. A core verb other than
    /// `help`, `decisions`, `timeline` and `graph` in its place acts on the root ledger `runtime/runtime`; a
    /// root script `docs/boxes/scripts/<word>.py` runs as a root verb (no ledger needed).
    pub key: Option<String>,
    /// The verb to run in the box. The core verbs `add`, `check`, `close`, `decisions`, `edit`,
    /// `end`, `find`, `graph`, `help`, `list`, `now`, `promote`, `reaffirm`, `show`, `supersede`
    /// and `timeline` are the box's
    /// own commands, answered by the binary before any script is looked for. A hyphen value is
    /// taken so that the root views and `flush`, which have no box key (`codescout box decisions
    /// --at <date>`, `codescout box flush --session <id>`), find their flag among the arguments,
    /// and so that after a key-less verb it is that verb's first flag.
    #[arg(allow_hyphen_values = true)]
    pub verb: Option<String>,
    /// Arguments for the verb, passed as they are (hyphen values included).
    #[arg(trailing_var_arg = true, allow_hyphen_values = true)]
    pub args: Vec<String>,
    /// Project root override (defaults to cwd). The git root at or above it is used. A relative
    /// path is taken from the current directory.
    #[arg(long)]
    pub project: Option<PathBuf>,
    /// Emit one JSON object on stdout instead of text.
    #[arg(long)]
    pub json: bool,
    /// Print help: for `box` itself, or, after a verb, the help of that verb (`codescout box
    /// <key> <verb> --help`). A `--help` after the verb's first argument belongs to the verb.
    #[arg(long, short = 'h', action = clap::ArgAction::SetTrue)]
    pub help: bool,
    /// The call was typed without a key and [`root::root_form`] moved it one place: `key` is
    /// [`root::ROOT_LEDGER`] and the usage row records a `null` key.
    #[arg(skip)]
    pub root_form: bool,
}

tokio::task_local! {
    /// The `--project` of the running call as a command names it: quoted, as it was typed. Not set
    /// when the call has none.
    static CALL_PROJECT: String;
}

/// `codescout box`, with the `--project` that the running call was given: the start of a command that
/// a view prints. A view uses it where it makes the command, because a title or a readme that it
/// prints may quote one.
pub(super) fn box_command() -> String {
    CALL_PROJECT
        .try_with(|dir| format!("codescout box --project {dir}"))
        .unwrap_or_else(|_| "codescout box".to_string())
}

/// `text`, all of it codescout's own words, with the `--project` of the running call in each command.
pub(super) fn naming_project(text: &str) -> String {
    CALL_PROJECT
        .try_with(|dir| write::text_with_project(text, dir))
        .unwrap_or_else(|_| text.to_string())
}

/// `project` as [`CALL_PROJECT`] holds it.
fn typed_project(project: &Path) -> String {
    promote::quoted(&project.to_string_lossy())
}

/// What `run` gives, with the `project` of the call in the commands that it names.
fn in_project<T>(project: Option<&Path>, run: impl FnOnce() -> T) -> T {
    match project {
        Some(dir) => CALL_PROJECT.sync_scope(typed_project(dir), run),
        None => run(),
    }
}

/// [`in_project`] for a call that waits.
async fn in_project_async<T>(
    project: Option<&Path>,
    run: impl std::future::Future<Output = T>,
) -> T {
    match project {
        Some(dir) => CALL_PROJECT.scope(typed_project(dir), run).await,
        None => run.await,
    }
}

/// The answer `out` of a view, with the `--project` of the call in the commands of a refusal and of
/// the JSON notes. The text of an answer has them already ([`box_command`]). A refusal is read as
/// codescout's own words: one that repeats a title or a word of the call that quotes a command names
/// the project there too, because a command without its project works on another repository.
fn view_with_project(out: Outcome, project: Option<&Path>, json: bool) -> Outcome {
    let refused = ["NOT DONE", "NOT SHOWN"]
        .iter()
        .any(|word| out.stdout.starts_with(word));
    match json || refused {
        true => write::with_project(out, project, json),
        false => out,
    }
}

/// `NOT DONE — <reason>` on stdout, exit 2: the dispatcher refused to act.
fn not_done(json: bool, reason: &str) -> Outcome {
    let reason = naming_project(reason);
    let stdout = if json {
        format!("{}\n", json!({"done": false, "not_done": reason}))
    } else {
        format!("NOT DONE — {reason}\n")
    };
    Outcome { code: 2, stdout }
}

/// Whether the call, as typed (before [`moved`] rewrites it), runs on the old tracker layout:
/// `migrate`, which moves it, and `help`.
fn runs_on_the_old_layout(typed: &BoxArgs) -> bool {
    matches!(typed.key.as_deref(), Some("migrate" | "help"))
}

/// The first line of the refusal of a verb at the old place, `.codescout/box/scripts`.
const OLD_VERB_PLACE_LINE: &str = "the verbs use the old place (.codescout/box/scripts/); run codescout box migrate (a dry run) first";

/// The refusal line for a link at the old verb place, worded as `box check` words its other links.
const OLD_VERB_PLACE_LINK_LINE: &str =
    ".codescout/box/scripts is a link; remove it: rm .codescout/box/scripts";

/// Whether `.codescout/box/scripts` under `root` is a link, to anything, existing or dangling. The
/// link is never followed.
fn old_verb_place_is_a_link(root: &Path) -> bool {
    std::fs::symlink_metadata(root.join(names::OLD_SCRIPTS_DIR))
        .is_ok_and(|m| m.file_type().is_symlink())
}

/// The files below the old verb place `.codescout/box/scripts`, as paths under `root`, sorted. The
/// place is examined with `symlink_metadata`: a link at it is no folder and gives no file (see
/// [`old_verb_place_is_a_link`]); a link below it counts as a file and is not followed. A tool
/// cache ([`names::is_tool_cache`]: `__pycache__`, `.pytest_cache`, ... with no tracked file) is
/// not a verb: it is left out, so a folder that holds only caches is no old place.
fn old_verb_place(root: &Path) -> Vec<String> {
    if old_verb_place_is_a_link(root) {
        return Vec::new();
    }
    fn walk(root: &Path, rel: &str, out: &mut Vec<String>) {
        let Ok(entries) = std::fs::read_dir(root.join(rel)) else {
            return;
        };
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            let path = format!("{rel}/{name}");
            match entry.file_type() {
                Ok(t) if t.is_dir() => {
                    if !names::is_tool_cache(&path, |d| tracked_below(root, d)) {
                        walk(root, &path, out);
                    }
                }
                Ok(_) => out.push(path),
                Err(_) => {}
            }
        }
    }
    let mut out = Vec::new();
    walk(root, names::OLD_SCRIPTS_DIR, &mut out);
    out.sort();
    out
}

/// Whether git tracks a file below the folder `rel` of `root`. Outside a repository nothing is
/// tracked.
fn tracked_below(root: &Path, rel: &str) -> bool {
    open::git(root, &["ls-files", "--", &format!(":(literal){rel}")])
        .is_some_and(|listed| !listed.is_empty())
}

/// The refusal of a call on the old tracker layout or with the verbs at the old place, or `None`
/// when the call may go on: a call that [`runs_on_the_old_layout`] as typed, every request for
/// help, and a call whose root does not resolve (its own path reports why). Nothing is written:
/// this runs before anything else of the call.
fn old_layout_refusal(args: &BoxArgs, cwd: &Path, typed_runs_on_it: bool) -> Option<Outcome> {
    if typed_runs_on_it || asks_for_help(args) {
        return None;
    }
    let root = project_root(args, cwd).ok()?;
    let found = migrate::old_layout(&root);
    if !found.is_empty() {
        if wants_json(args) {
            let stdout = format!(
                "{}\n",
                json!({"done": false, "not_done": migrate::OLD_LAYOUT, "old_layout": found})
            );
            return Some(Outcome { code: 2, stdout });
        }
        return Some(not_done(false, &migrate::refusal_text(&found)));
    }
    if old_verb_place_is_a_link(&root) {
        if wants_json(args) {
            let stdout = format!(
                "{}\n",
                json!({"done": false, "not_done": OLD_VERB_PLACE_LINK_LINE, "old_verb_place": [names::OLD_SCRIPTS_DIR]})
            );
            return Some(Outcome { code: 2, stdout });
        }
        return Some(not_done(false, OLD_VERB_PLACE_LINK_LINE));
    }
    let verbs = old_verb_place(&root);
    let first = verbs.first()?;
    if wants_json(args) {
        let stdout = format!(
            "{}\n",
            json!({"done": false, "not_done": OLD_VERB_PLACE_LINE, "old_verb_place": verbs})
        );
        return Some(Outcome { code: 2, stdout });
    }
    let reason = format!(
        "{OLD_VERB_PLACE_LINE}\nfound {} file(s) at the old place, the first {first}",
        verbs.len()
    );
    Some(not_done(false, &reason))
}

/// The git root the call works in: `--project` (or `.`) taken from `cwd`, then the git root at or
/// above it. The one place a call resolves its root, so a row of the usage log names the same one.
fn project_root(args: &BoxArgs, cwd: &Path) -> Result<PathBuf> {
    let start = cwd.join(args.project.as_deref().unwrap_or(Path::new(".")));
    let start = std::fs::canonicalize(&start)
        .with_context(|| format!("cannot resolve {}", start.display()))?;
    lookup_git_root(&start).ok_or_else(|| {
        // With `--project` given, the advice to pass it would be wrong.
        let remedy = match args.project {
            Some(_) => "",
            None => {
                "; pass --project <repo-root> right after 'box' when running outside a git checkout"
            }
        };
        anyhow!("{} is not inside a git repository{remedy}", start.display())
    })
}

/// A box key that is a collection with an entry after it (`q/bugs/<entry>`).
struct Misplaced<'a> {
    collection: &'a str,
    entry: &'a str,
    /// The refusal of the loader for the key as typed.
    missing: String,
}

/// `None` when no collection stands in front, when the key names something, for a request for help
/// (which is answered for any key), and for `show`, which reads such a key itself.
fn misplaced_entry<'a>(root: &Path, args: &'a BoxArgs) -> Option<Misplaced<'a>> {
    use crate::librarian::lifecycle::collection::{resolve, CollectionLoadError};
    let key = args.key.as_deref()?;
    // A call with no box key carries the root ledger's (`root_form`): the caller typed no entry.
    if args.root_form
        || matches!(args.verb.as_deref(), Some("show" | "help"))
        || asks_for_help(args)
        || !matches!(names::aim(root, key), names::Aim::Collection(_))
    {
        return None;
    }
    let Err(missing @ CollectionLoadError::NotFound(_)) = resolve(root, key) else {
        return None;
    };
    let (collection, entry) = key
        .rmatch_indices('/')
        .map(|(at, _)| (&key[..at], &key[at + 1..]))
        .find(|(prefix, entry)| !entry.is_empty() && resolve(root, prefix).is_ok())?;
    Some(Misplaced {
        collection,
        entry,
        missing: missing.to_string(),
    })
}

/// The refusal of [`Misplaced`] in the words of the loader, with the call that works: the entry
/// after the verb for a verb that takes one, else the collection and the verb alone.
fn misplaced_refusal(m: &Misplaced, args: &BoxArgs) -> String {
    let Misplaced {
        collection,
        entry,
        missing,
    } = m;
    let verb = args.verb.as_deref().unwrap_or("show");
    let more = if args.args.is_empty() { "" } else { " …" };
    // Only a call that can work is printed. `end` is left out: with the entry dropped it would end
    // the whole stream. `timeline` and `decisions` take their entry as `--entry`, not as a word.
    let call = match verb {
        "now" | "edit" | "close" | "supersede" | "reaffirm" | "promote" => {
            format!("{collection} {verb} {entry}{more}")
        }
        "list" | "check" | "find" | "add" | "timeline" | "decisions" | "graph" => {
            format!("{collection} {verb}{more}")
        }
        _ => collection.to_string(),
    };
    format!("{missing}; \"{collection}\" is a collection: codescout box {call}")
}

/// The root of a `--project` that is another repository than the cwd's, else `None`. The Stop hook
/// flushes every checkout of the cwd's repository (they share one git common dir), so only another
/// repository stays unflushed at the end of the turn.
fn foreign_project(project: Option<&Path>, cwd: &Path, root: &Path) -> Option<PathBuf> {
    project?;
    let here = crate::librarian::lifecycle::resident::checkout_id(cwd).ok();
    let there = crate::librarian::lifecycle::resident::checkout_id(root).ok()?;
    (here.as_deref() != Some(there.as_str())).then(|| root.to_path_buf())
}

/// A batched write into a foreign repository prints the flush to run in place of the plain pending
/// line, since no hook of this turn commits that repository. Under `--json` the command is the
/// `flush` key.
fn with_foreign_pending(mut out: Outcome, foreign: Option<&Path>, json: bool) -> Outcome {
    let Some(root) = foreign else { return out };
    let command = format!(
        "codescout box --project {} flush",
        promote::quoted(&root.to_string_lossy())
    );
    if json {
        if let Ok(mut v) = serde_json::from_str::<serde_json::Value>(out.stdout.trim()) {
            if v["pending"] == json!(true) {
                v["flush"] = json!(command);
                out.stdout = format!("{v}\n");
            }
        }
        return out;
    }
    let line = format!(
        "pending: no hook of this turn commits the repository of --project; run {command}\n"
    );
    out.stdout = out
        .stdout
        .split_inclusive('\n')
        .map(|l| {
            if l.trim_end_matches('\n') == record::PENDING {
                line.clone()
            } else {
                l.to_string()
            }
        })
        .collect();
    out
}

#[allow(clippy::too_many_arguments)]
fn show(
    args: &BoxArgs,
    root: &Path,
    today: NaiveDate,
    exe: Result<&Path, &str>,
    json: bool,
    reason: &mut String,
    session: &Session,
    rec: &record::Recorder,
) -> Result<Outcome> {
    // A key-less verb's refusal: a core verb that a box has as its key, or no root ledger (which
    // the help of a key-less verb does not need).
    if let Some(refused) = root::refusal(args, root, asks_for_help(args)) {
        return Ok(not_done(json, &refused));
    }
    // The help of a command of the binary, in any spelling: `new`, `migrate`, `mv`, `relayout`,
    // `merge-entry`, `decisions`, `timeline`, `changes` and `target` answer it here, before their
    // own arm. `box <key> help new` stays the
    // lookup of a script verb: the call's key is then not `new`.
    if let Some(command) = Call::of(args).help_of {
        return help(json, root, None, Some(command));
    }
    if let Some(m) = misplaced_entry(root, args) {
        // A read with no verb has one meaning, so it runs as `show` and says so.
        if !matches!(args.verb.as_deref(), None | Some("--full")) {
            return Ok(not_shown(json, &misplaced_refusal(&m, args)));
        }
        let mut rest = vec![m.entry.to_string()];
        rest.extend(args.verb.clone());
        rest.extend(args.args.iter().cloned());
        let aimed = BoxArgs {
            key: Some(m.collection.to_string()),
            verb: Some("show".to_string()),
            args: rest.clone(),
            ..args.clone()
        };
        let out = run_a_verb(&aimed, root, m.collection, "show", exe, json, reason, rec)?;
        let note = format!(
            "read `box {}` as `box {} show {}`",
            args.key.as_deref().unwrap_or_default(),
            m.collection,
            rest.join(" ")
        );
        return Ok(read::with_notes(out, &[note], json));
    }
    match (args.key.as_deref(), args.verb.as_deref()) {
        // `codescout box --help`: the help of `box` itself.
        (None, None) if args.help => Ok(box_help(json)),
        (None, None) => open::open_root(root, exe, today, json, session),
        // `help` is a reserved key: `codescout box help [verb]`.
        (Some("help"), verb) => help(json, root, None, verb),
        // A flush is async and runs in `run` (`flush::flush_run`), never here.
        (Some("flush"), _) => Ok(not_done(
            json,
            "a flush runs in `run`, not in `evaluate`: nothing is flushed here",
        )),
        // `migrate` is async (its `--apply` takes the write lock) and runs in `run`
        // (`migrate::migrate_run`); its help is answered above.
        (Some("migrate"), _) => Ok(not_done(
            json,
            "a migrate runs in `run`, not in `evaluate`: nothing is read or moved here",
        )),
        // `mv` is async too (its `--apply` takes the write lock) and runs in `run`
        // (`mv::mv_run`); its help is answered above.
        (Some("mv"), _) => Ok(not_done(
            json,
            "a mv runs in `run`, not in `evaluate`: nothing is read or moved here",
        )),
        // `relayout` is async too (its `--apply` takes the write lock) and runs in `run`
        // (`replay::relayout_run`); its help is answered above.
        (Some("relayout"), _) => Ok(not_done(
            json,
            "a relayout runs in `run`, not in `evaluate`: nothing is read or moved here",
        )),
        // `merge-entry` is a git merge driver: the entry of the program answers it
        // ([`merge_driver`]), ahead of the argument parser and of this dispatch; its help is
        // answered above.
        (Some("merge-entry"), _) => Ok(Outcome {
            code: merge_entry::FAILED,
            ..not_done(
                json,
                "a merge-entry runs at the entry of the program: nothing is read or merged here",
            )
        }),
        // `decisions`, `timeline` and `graph` are reserved keys too: the same views over every box.
        (Some("decisions"), verb) => timeline::decisions(
            &RepoGraph::new(root),
            None,
            &root_view_args(args, verb),
            json,
        ),
        (Some("timeline"), verb) => timeline::timeline(
            &RepoGraph::new(root),
            None,
            &root_view_args(args, verb),
            json,
        ),
        (Some("graph"), verb) => graph::graph(root, None, &root_view_args(args, verb), json),
        // `changes` is a reserved key too: what changed in the boxes since this session last asked.
        (Some("changes"), verb) => changes::run(root, &root_view_args(args, verb), json, session),
        // `target` is a reserved key too: the branch finished work merges into; its help is
        // answered above.
        (Some("target"), verb) => target::run(root, &root_view_args(args, verb), json),
        (Some("new"), None) => Ok(new::list(root, json)),
        // A make is async and runs in `run` (`make_run`), never here: `evaluate` is not async.
        (Some("new"), Some(_)) => Ok(not_done(
            json,
            "a make runs in `run`, not in `evaluate`: nothing is made here",
        )),
        // `codescout box <key> --help` shows the card, as `codescout box <key> help` does.
        (Some(key), None) if args.help => help(json, root, Some(key), None),
        (Some(key), None) => open::open_box(root, key, today, json, session, false),
        // `codescout box <key> --full`: the flag stands where the verb is, and prints the readme
        // that this session printed already.
        (Some(key), Some("--full")) if args.args.is_empty() => {
            open::open_box(root, key, today, json, session, true)
        }
        // `key` is filled before `verb`, so a verb always comes with a key.
        (Some(key), Some(verb)) => run_a_verb(args, root, key, verb, exe, json, reason, rec),
        // A root verb: `moved` (through `as_root_verb`) moved the name of
        // `docs/boxes/scripts/<verb>.py` into `verb` and left the key empty, so a verb with no box
        // key is a verb of the root.
        (None, Some(verb)) => run_a_root_verb(args, root, verb, exe, json, reason),
    }
}

/// The help of `box` itself, from its arguments. The binary prints the longer text of the `box`
/// command (with its notes on safety) before it calls here, so this one is the fallback of a
/// caller that has no such command.
fn box_help(json: bool) -> Outcome {
    let mut cmd = BoxArgs::augment_args(clap::Command::new("box"));
    let text = cmd.render_long_help().to_string();
    Outcome {
        code: 0,
        stdout: help_stdout(json, text),
    }
}

/// `text` as the stdout of a shown help: the text, or one JSON object `{"shown":true,"help":…}`.
fn help_stdout(json: bool, text: String) -> String {
    if json {
        format!("{}\n", json!({"shown": true, "help": text}))
    } else if text.ends_with('\n') {
        text
    } else {
        format!("{text}\n")
    }
}

/// The help of the core, or of one verb of the box `key` (`None`: the root box). An unknown verb
/// is answered with the verbs the box has, exit 0.
fn help(json: bool, root: &Path, key: Option<&str>, verb: Option<&str>) -> Result<Outcome> {
    // A verb of the whole box comes first at a box key, as it does when it runs.
    let box_verb = key
        .and_then(|k| names::as_box_key(root, k))
        .zip(verb)
        .and_then(|(box_key, v)| names::box_script(root, &box_key, v));
    let text = match (box_verb, key.map(|k| names::aim(root, k))) {
        (Some(found), _) => core::script_help(&found),
        (None, Some(names::Aim::Box { key, collections })) => {
            on_box::help_text(root, &key, &collections, verb)
        }
        (None, Some(names::Aim::Collection(target))) => core::help_text(root, Some(&target), verb),
        (None, None) => core::help_text(root, None, verb),
    };
    match text {
        Ok(text) => Ok(Outcome {
            code: 0,
            stdout: help_stdout(json, text),
        }),
        Err(e) => match e.downcast::<run_verb::NotDone>() {
            Ok(refused) => Ok(not_done(json, &refused.0)),
            Err(e) => Err(e),
        },
    }
}

/// Run the verb `verb` of the box `key`. The verb's own output goes to the terminal unchanged, so
/// the outcome carries its exit code and no text; a refusal is a `NOT DONE` outcome. `json` is the
/// call's `--json` ([`wants_json`]). When the verb ran and exited non-zero, `reason` is set to the
/// one line its usage row keeps ([`run_verb::run_and_commit`]); a refusal's reason is in its text.
#[allow(clippy::too_many_arguments)]
fn run_a_verb(
    args: &BoxArgs,
    root: &Path,
    key: &str,
    verb: &str,
    exe: Result<&Path, &str>,
    json: bool,
    reason: &mut String,
    rec: &record::Recorder,
) -> Result<Outcome> {
    if asks_for_help(args) {
        return help(json, root, Some(key), Some(verb));
    }
    // `box list <collection>` and `box check <collection>`: the key slot held the verb, so
    // `root_form` moved the call to the root ledger and the word after the verb came along as an
    // argument. A word that names a box or a collection says which one to read; read it so, and say
    // so. Any other word stays an argument, as `list_args` notes for `list`.
    if args.root_form && matches!(verb, "list" | "check") {
        if let Some(target) = args.args.first().filter(|w| root::names_a_target(root, w)) {
            let aimed = BoxArgs {
                key: Some(target.clone()),
                args: args.args[1..].to_vec(),
                root_form: false,
                ..args.clone()
            };
            let out = run_a_verb(&aimed, root, target, verb, exe, json, reason, rec)?;
            return Ok(read::with_notes(
                out,
                &[format!("read `{verb} {target}` as `box {target} {verb}`")],
                json,
            ));
        }
    }
    // `box show <collection> <entry>`, `box show <collection>/<entry>` and `box <collection>/<entry>
    // show` name one collection and one entry: show that entry, and say how the call was read
    // ([`root::show_aim`]). A call it does not fit keeps its meaning and its refusal.
    if verb == "show" {
        if let Some((target, rest)) = root::show_aim(root, args.root_form, key, &args.args) {
            let typed = match args.root_form {
                true => format!("box show {}", args.args.join(" ")),
                false => format!("box {key} show {}", args.args.join(" ")),
            };
            let aimed = BoxArgs {
                key: Some(target.clone()),
                args: rest.clone(),
                root_form: false,
                ..args.clone()
            };
            let out = run_a_verb(&aimed, root, &target, verb, exe, json, reason, rec)?;
            return Ok(read::with_notes(
                out,
                &[format!(
                    "read `{}` as `box {target} show {}`",
                    typed.trim_end(),
                    rest.join(" ")
                )],
                json,
            ));
        }
    }
    // At a box key the verb of the whole box (`docs/boxes/<box>/scripts/<verb>.py`) comes first,
    // before a box of one collection is sent to it and before the collections are asked for the
    // verb. A core name is never a box verb, and neither is a natural verb of the one collection.
    if let Some(box_key) = names::as_box_key(root, key) {
        if verb == "help" {
            let (rest, _) = read::without_json(&args.args, json);
            return help(json, root, Some(key), rest.first().map(String::as_str));
        }
        if names::box_script(root, &box_key, verb).is_some() {
            return Ok(run_a_box_verb(
                args, root, &box_key, verb, exe, json, reason, rec,
            ));
        }
    }
    // A box key wins over a bare collection name: a box of several collections reads over them,
    // or routes the verb to the one collection it is for.
    let aim = names::aim(root, key);
    if let names::Aim::Box { key, collections } = &aim {
        if verb == "help" {
            let (rest, _) = read::without_json(&args.args, json);
            return help(json, root, Some(key), rest.first().map(String::as_str));
        }
        if on_box::reads_over(verb, &args.args) {
            return Ok(read_over(args, root, key, collections, verb, exe, json));
        }
        if core::is_write(verb) {
            return Ok(not_done(
                json,
                "a write runs in `run`, not in `evaluate`: nothing is written here",
            ));
        }
    }
    let on_box::Aimed {
        target,
        args: rest,
        note,
    } = match on_box::aimed(root, aim, verb, &args.args, json) {
        Ok(aimed) => aimed,
        Err(out) => return Ok(out),
    };
    let args = &BoxArgs {
        args: rest,
        ..args.clone()
    };
    let out = run_in_collection(args, root, &target, verb, exe, json, reason, rec)?;
    Ok(match note {
        Some(note) => read::with_notes(out, &[note], json),
        None => out,
    })
}

/// [`run_a_verb`] once the target names one collection.
#[allow(clippy::too_many_arguments)]
fn run_in_collection(
    args: &BoxArgs,
    root: &Path,
    key: &str,
    verb: &str,
    exe: Result<&Path, &str>,
    json: bool,
    reason: &mut String,
    rec: &record::Recorder,
) -> Result<Outcome> {
    // The core is asked before a script, so a script with a core name is never run as a verb; the
    // exception is `check.py`, which runs after the findings of the core `check`. `check` is the
    // box's own command: it reports first, and never commits.
    match verb {
        // The key-less `check` adds the candidates and the root checks to the ledger's findings;
        // `codescout box runtime check` is the ledger's own.
        "check" if args.root_form => {
            return root::check_root(exe, root, json, &args.args, &mut std::io::stdout())
        }
        "check" => {
            return check::check_box(
                exe,
                &RepoGraph::new(root),
                key,
                json,
                &args.args,
                &mut std::io::stdout(),
            )
        }
        "help" => {
            let (rest, _) = read::without_json(&args.args, json);
            return help(json, root, Some(key), rest.first().map(String::as_str));
        }
        // `list --ready` without a box key sweeps ready work items across every live box without
        // requiring `runtime/runtime`.
        "list" if args.root_form && read::asks_ready(&args.args) => {
            return read::list_ready_all(root, &args.args, json);
        }
        // `list` without a box key reads the root ledger; a filter asks for entries by what they are,
        // so it is a `find` over every box.
        "list" if args.root_form && read::asks_a_filter(&args.args) => {
            let out = read::find_all(root, &args.args, json)?;
            return Ok(read::with_notes(
                out,
                &["read `list` with a filter and no box key as `find` over every box".to_string()],
                json,
            ));
        }
        "list" => return read::list(root, key, &args.args, json),
        "show" if args.root_form => return read::show_keyless(root, key, &args.args, json),
        "show" => return read::show(root, key, &args.args, json),
        "find" if args.root_form => return read::find_all(root, &args.args, json),
        "find" => return read::find(root, key, &args.args, json),
        "decisions" => {
            return timeline::decisions(&RepoGraph::new(root), Some(key), &args.args, json)
        }
        "timeline" => {
            return timeline::timeline(&RepoGraph::new(root), Some(key), &args.args, json)
        }
        "graph" => return graph::graph(root, Some(key), &args.args, json),
        // A write is async and runs in `run` (`write_run`), never here: `evaluate` is not async.
        name if core::is_write(name) => {
            return Ok(not_done(
                json,
                "a write runs in `run`, not in `evaluate`: nothing is written here",
            ))
        }
        // Every other core name is asked of the table, not of a literal list: a verb added to
        // `CORE` never reaches the script path.
        name if core::is_core(name) => return Ok(not_done(json, "not built")),
        _ => {}
    }
    let exe = match exe {
        Ok(exe) => exe,
        Err(why) => return Ok(not_done(json, &format!("no codescout binary: {why}"))),
    };
    match run_verb::run_and_commit(exe, root, key, verb, &args.args, rec, reason) {
        Ok(code) => Ok(Outcome {
            code,
            stdout: String::new(),
        }),
        Err(e) => match e.downcast::<run_verb::NotDone>() {
            Ok(refused) => Ok(not_done(json, &refused.0)),
            Err(e) => Ok(not_done(json, &one_line(&e))),
        },
    }
}

/// Run the verb `verb` of the whole box `box_key` (`docs/boxes/<box>/scripts/<verb>.py`) and land
/// what it created ([`run_verb::run_box_and_commit_to`]). The outcome is as [`run_in_collection`]
/// gives it for a script verb: the exit code and no text, or a `NOT DONE`.
#[allow(clippy::too_many_arguments)]
fn run_a_box_verb(
    args: &BoxArgs,
    root: &Path,
    box_key: &crate::librarian::identity::key::Key,
    verb: &str,
    exe: Result<&Path, &str>,
    json: bool,
    reason: &mut String,
    rec: &record::Recorder,
) -> Outcome {
    let exe = match exe {
        Ok(exe) => exe,
        Err(why) => return not_done(json, &format!("no codescout binary: {why}")),
    };
    let ran = run_verb::run_box_and_commit_to(
        exe,
        root,
        box_key,
        verb,
        &args.args,
        rec,
        &mut std::io::stderr(),
        reason,
    );
    match ran {
        Ok(code) => Outcome {
            code,
            stdout: String::new(),
        },
        Err(e) => match e.downcast::<run_verb::NotDone>() {
            Ok(refused) => not_done(json, &refused.0),
            Err(e) => not_done(json, &one_line(&e)),
        },
    }
}

/// `verb` over every collection of the box `key` ([`on_box::reads_over`]): `find` as one search
/// whose hits name their collection, the others once per collection with each line naming it.
fn read_over(
    args: &BoxArgs,
    root: &Path,
    key: &str,
    collections: &[crate::librarian::lifecycle::address::Address],
    verb: &str,
    exe: Result<&Path, &str>,
    json: bool,
) -> Outcome {
    if verb == "find" {
        return read::find_in_box(root, key, collections, &args.args, json)
            .unwrap_or_else(|e| not_shown(json, &one_line(&e)));
    }
    if verb == "graph" {
        return graph::graph_in_box(root, key, collections, &args.args, json)
            .unwrap_or_else(|e| not_shown(json, &one_line(&e)));
    }
    if verb == "check" && check::asks_garden(&args.args) {
        return check::garden_in_box(root, key, collections, &args.args, json)
            .unwrap_or_else(|e| not_shown(json, &one_line(&e)));
    }
    let graph = RepoGraph::new(root);
    let shared_dag = (verb == "list" && read::asks_ready(&args.args)).then(|| graph.work_dag());
    on_box::over_each(key, collections, json, |address| {
        let target = address.to_string();
        let out = match verb {
            "list" => read::list_with_dag(root, &target, &args.args, json, shared_dag),
            "check" => check::check_box(
                exe,
                &graph,
                &target,
                json,
                &args.args,
                &mut std::io::stdout(),
            ),
            "decisions" => timeline::decisions(&graph, Some(&target), &args.args, json),
            _ => timeline::timeline(&graph, Some(&target), &args.args, json),
        };
        out.map(|out| view_with_project(out, args.project.as_deref(), json))
    })
}

/// Run the root verb `verb` (`docs/boxes/scripts/<verb>.py`). The verb's own output goes to the
/// terminal unchanged, so the outcome carries its exit code and no text; a refusal is a `NOT DONE`
/// outcome. `reason` is set as [`run_a_verb`] sets it. A root verb is no box, so nothing it creates is
/// committed here.
fn run_a_root_verb(
    args: &BoxArgs,
    root: &Path,
    verb: &str,
    exe: Result<&Path, &str>,
    json: bool,
    reason: &mut String,
) -> Result<Outcome> {
    if asks_for_help(args) {
        return help(json, root, None, Some(verb));
    }
    let exe = match exe {
        Ok(exe) => exe,
        Err(why) => return Ok(not_done(json, &format!("no codescout binary: {why}"))),
    };
    match run_verb::run_root_and_report(exe, root, verb, &args.args, reason) {
        Ok(code) => Ok(Outcome {
            code,
            stdout: String::new(),
        }),
        Err(e) => match e.downcast::<run_verb::NotDone>() {
            Ok(refused) => Ok(not_done(json, &refused.0)),
            Err(e) => Ok(not_done(json, &one_line(&e))),
        },
    }
}

/// The call `args` rewritten as a call of a root verb, or `None` when it is not one. `codescout box
/// <name> [args…]` is a root verb when no box has the name `<name>` and
/// `docs/boxes/scripts/<name>.py` can run: the key moves to `verb`, the key is left empty, and
/// what followed the key is the verb's arguments. A box wins: a box key, or the name of a collection
/// of any box ([`names::names_a_box`], the rule of `check` and the root view, so a box that fails to
/// load still wins); the binary's own root commands (`is_root_command`: `flush`, `help`, `migrate`, `new`,
/// `decisions` and `timeline`) are not rewritten, and a core name never runs a script, so it is not
/// rewritten either. An address `<box>/<collection>` is no script name.
fn as_root_verb(args: &BoxArgs, root: &Path) -> Option<BoxArgs> {
    let key = args.key.as_deref()?;
    if is_root_command(args)
        || names::names_a_box(root, key)
        || names::script(root, None, key).is_none()
    {
        return None;
    }
    Some(BoxArgs {
        key: None,
        verb: Some(key.to_string()),
        args: args.verb.iter().chain(args.args.iter()).cloned().collect(),
        project: args.project.clone(),
        json: args.json,
        help: args.help,
        root_form: false,
    })
}

/// Whether `word` is a help word: `--help` or `-h`. Every decider that reads a help word reads it
/// here (the box command, `migrate`, `mv`, `changes`, `new`, the root views, `scratch`, `at`, and
/// the usage row), so no two of them can disagree on which words ask for help.
pub(super) fn is_help_word(word: &str) -> bool {
    matches!(word, "--help" | "-h")
}

/// Whether the call is the command `key` (a key of the binary with no box: `new`, `migrate`, `mv`,
/// `relayout`, `merge-entry`, `decisions`, `timeline`, `changes`, `target`) and asks for its help:
/// the `--help` the parser took, or a help word in the verb position or among the arguments after
/// it. Every spelling is one request. This is the one rule of those nine commands; each one's usage and each one's usage row follow it.
fn asks_for_help_of(args: &BoxArgs, key: &str) -> bool {
    args.key.as_deref() == Some(key)
        && (args.help
            || args
                .verb
                .iter()
                .chain(args.args.iter())
                .any(|a| is_help_word(a)))
}

/// One typed call, read once. The dispatch ([`show`]), the answer ([`answer_of`]), the JSON switch
/// ([`wants_json`]), the help request ([`asks_for_help`]) and the usage row ([`usage_input`]) each
/// read a field of this value, so the rules that tell what the call is live here and nowhere else:
/// a change to one rule reaches every reader, and no two can disagree on it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Call {
    /// The call asks for the help of its verb: `--help` the parser took, or `--help` or `-h` among
    /// the arguments of a core verb. Among the arguments of a script verb they stay the script's.
    asks_for_help: bool,
    /// The command whose help the call asks for, when it is a command of the binary with its own
    /// help word rule: `new`, `migrate`, `mv`, `relayout`, `merge-entry`, `decisions`, `timeline`,
    /// `changes` or `target`. Each reads a help word in any of its places (the parsed flag, the verb word, the arguments).
    help_of: Option<&'static str>,
    /// The call wants JSON: the flag, or a `--json` among the arguments that are the binary's own
    /// (those of a root command or of a core verb). A script verb's arguments are its own.
    json: bool,
    /// How the call prints its answer.
    answer: Answer,
}

impl Call {
    fn of(args: &BoxArgs) -> Call {
        let core_verb = args.verb.as_deref().is_some_and(core::is_core);
        let root_command = is_root_command(args);
        let asks_for_help = args.help || core_verb && args.args.iter().any(|a| is_help_word(a));
        let json =
            args.json || (root_command || core_verb) && args.args.iter().any(|a| a == "--json");
        let help_of = [
            "new",
            "migrate",
            "mv",
            "relayout",
            "merge-entry",
            "decisions",
            "timeline",
            "graph",
            "changes",
            "target",
        ]
        .into_iter()
        .find(|key| asks_for_help_of(args, key));
        let answer = if root_command || asks_for_help {
            Answer::Whole
        } else {
            match args.verb.as_deref() {
                None => Answer::View,
                Some("check") => Answer::Check,
                Some(verb) if core::is_core(verb) => Answer::Whole,
                Some(_) => Answer::Script,
            }
        };
        Call {
            asks_for_help,
            help_of,
            json,
            answer,
        }
    }
}

/// Whether the call asks for the help of its verb: `--help` the parser took before the verb's
/// arguments began, or `--help` or `-h` among the arguments of a core verb (which takes no such
/// text). Among the arguments of a script verb `--help` stays the script's own.
fn asks_for_help(args: &BoxArgs) -> bool {
    Call::of(args).asks_for_help
}

/// The `--json` of the call. The parser leaves a `--json` that follows a verb's first argument
/// among the arguments: for a core verb, and for any verb after the reserved keys `help`, `new`,
/// `decisions` and `timeline`, those arguments are the binary's, so it counts. A script verb's
/// arguments are the script's own.
/// Whether `args` is a read-only `--json` call that must never sweep, write, commit, or
/// auto-initialize repository state.
pub(super) fn is_read_only_json(args: &BoxArgs) -> bool {
    if !wants_json(args)
        || is_make(args)
        || scratch::is_scratch(args)
        || is_write(args)
        || flush::is_flush(args)
        || migrate::is_migrate(args)
        || mv::is_mv(args)
        || replay::is_relayout(args)
    {
        return false;
    }
    if args.help
        || asks_for_help(args)
        || is_meaning(args)
        || (args.key.is_some() && args.verb.as_deref() == Some("--full") && args.args.is_empty())
    {
        return true;
    }
    matches!(
        (args.key.as_deref(), args.verb.as_deref()),
        (None, None)
            | (
                Some(
                    "decisions"
                        | "timeline"
                        | "graph"
                        | "changes"
                        | "target"
                        | "check"
                        | "help"
                        | "umbrella"
                ),
                _
            )
            | (Some(_), None)
            | (
                Some(_),
                Some(
                    "list"
                        | "show"
                        | "find"
                        | "decisions"
                        | "timeline"
                        | "graph"
                        | "check"
                        | "help"
                ),
            )
    )
}

/// Whether the repository has the folder of the boxes.
fn has_boxes(root: &Path) -> bool {
    root.join(crate::librarian::lifecycle::layout::BOXES_DIR)
        .exists()
}

/// Whether `args` reads box/collection contents under `--json` in an uninitialized repository
/// (neither `docs/boxes/` nor `.codescout/` exists). Calls that do not require an initialized
/// repository (such as `help`, `new`, `target`, `umbrella`) return `false`.
fn is_uninitialized_box_read(args: &BoxArgs, root: &Path) -> bool {
    if !is_read_only_json(args)
        || args.help
        || asks_for_help(args)
        || has_boxes(root)
        || root.join(".codescout").exists()
    {
        return false;
    }
    !matches!(
        args.key.as_deref(),
        Some("help" | "new" | "target" | "umbrella")
    ) && !matches!(args.verb.as_deref(), Some("help"))
}

fn wants_json(args: &BoxArgs) -> bool {
    Call::of(args).json
}

/// Whether the key of the call is `flush`, `help`, `migrate`, `mv`, `relayout`, `merge-entry`,
/// `new`, `decisions`, `timeline`, `changes`, `target` or `umbrella`: the
/// binary's own commands, which take no box. Everything that follows such a key is the binary's, so
/// a `--json` among it counts.
fn is_root_command(args: &BoxArgs) -> bool {
    matches!(
        args.key.as_deref(),
        Some(
            "flush"
                | "help"
                | "migrate"
                | "mv"
                | "relayout"
                | "merge-entry"
                | "new"
                | "decisions"
                | "timeline"
                | "graph"
                | "changes"
                | "target"
                | "umbrella"
        )
    )
}

/// The arguments of a root view: the word the parser took as the verb, then the rest. With no box
/// key in the way, the first argument (`--at`, `--since`) lands in the verb position.
fn root_view_args(args: &BoxArgs, verb: Option<&str>) -> Vec<String> {
    verb.map(str::to_string)
        .into_iter()
        .chain(args.args.iter().cloned())
        .collect()
}

/// How a call prints its answer, which decides where the core card goes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Answer {
    /// The root view or the view of a box: the core line or the card is its first item.
    View,
    /// A script verb: it writes to the terminal while it runs, and its output is its own.
    Script,
    /// `check`: in text mode it writes its report to the terminal while it runs.
    Check,
    /// Any other answer: the binary prints it whole.
    Whole,
}

fn answer_of(args: &BoxArgs) -> Answer {
    Call::of(args).answer
}

/// `out` with the core in front: a shown view starts with the card when `card` (the first box call
/// of the session) and with the core line otherwise, and under `--json` carries `"core"` and
/// `"core_card"`. Any other answer gets the card only when `card`: first on stdout, or as a
/// `"core_card"` key of a JSON object. A script's output is never changed, and an answer that is
/// the card already does not get it twice. In text mode a `Script` or `Check` answer had the card
/// printed before it ran.
fn with_core(out: Outcome, answer: Answer, card: bool, json: bool) -> Outcome {
    let card_text = format!("{}\n", core::CARD);
    if answer == Answer::View && out.code == 0 {
        let stdout = if json {
            let names: Vec<&str> = core::CORE.iter().map(|v| v.name).collect();
            with_keys(
                &out.stdout,
                &[
                    ("core", json!(names)),
                    (
                        "core_card",
                        if card { json!(core::CARD) } else { json!(null) },
                    ),
                ],
            )
        } else if card {
            format!("{card_text}{}", out.stdout)
        } else {
            format!("{}{}", core::core_line(), out.stdout)
        };
        return Outcome { stdout, ..out };
    }
    if !card || answer == Answer::Script {
        return out;
    }
    let stdout = if json {
        let has_card = serde_json::from_str::<serde_json::Value>(&out.stdout).is_ok_and(|v| {
            v.as_object()
                .is_some_and(|o| o.values().any(|x| x == core::CARD))
        });
        if has_card {
            out.stdout
        } else {
            with_keys(&out.stdout, &[("core_card", json!(core::CARD))])
        }
    } else if answer == Answer::Check || out.stdout.starts_with(core::CARD) {
        out.stdout
    } else if is_refusal_text(out.code, &out.stdout) {
        // The reason leads: the card is 20 lines, and the top of the answer is what gets read.
        format!("{}{card_text}", out.stdout)
    } else {
        format!("{card_text}{}", out.stdout)
    };
    Outcome { stdout, ..out }
}

/// Whether `stdout` is a text refusal: exit code 2, and the line `NOT DONE` or `NOT SHOWN` first.
fn is_refusal_text(code: i32, stdout: &str) -> bool {
    code == 2 && (stdout.starts_with("NOT DONE") || stdout.starts_with("NOT SHOWN"))
}

/// `stdout`, one JSON object and a newline, with `keys` added. Any other text stays as it is.
fn with_keys(stdout: &str, keys: &[(&str, serde_json::Value)]) -> String {
    match serde_json::from_str::<serde_json::Value>(stdout) {
        Ok(serde_json::Value::Object(mut map)) => {
            for (k, v) in keys {
                map.insert((*k).to_string(), v.clone());
            }
            format!("{}\n", serde_json::Value::Object(map))
        }
        _ => stdout.to_string(),
    }
}

/// Decide the outcome of `args` outside any session: the card is never printed unasked, and every
/// view starts with the core line. See [`evaluate_in`].
pub fn evaluate(args: &BoxArgs, cwd: &Path, today: NaiveDate, exe: Result<&Path, &str>) -> Outcome {
    evaluate_in(args, cwd, today, exe, &Session::none())
}

/// Decide the outcome of `args` in `session`, resolving `--project` against `cwd` and judging
/// staleness against `today`. `exe` is the `codescout` binary the `py status` line asks (`Err`
/// carries why there is none). The first box call of the session puts the core card first
/// ([`with_core`]); a script verb and `check` write while they run, so in text mode their card is
/// printed here, before they start. It returns no error: whatever stops it becomes a `NOT SHOWN`
/// outcome with code 2.
pub fn evaluate_in(
    args: &BoxArgs,
    cwd: &Path,
    today: NaiveDate,
    exe: Result<&Path, &str>,
    session: &Session,
) -> Outcome {
    let (args, reading) = moved(args.clone(), cwd);
    let out = evaluate_run(&args, cwd, today, exe, session).outcome;
    in_project(args.project.as_deref(), || {
        with_reading(out, reading, wants_json(&args))
    })
}

/// `out` with the note of the rewrite [`moved`] made, when it read a natural verb. A refusal that
/// names the `revisit_by` date of a verb that needs one also shows the usage of the verb, which has
/// the form that gives it.
fn with_reading(out: Outcome, reading: Option<natural::Reading>, json: bool) -> Outcome {
    let Some(natural::Reading { note, usage }) = reading else {
        return out;
    };
    let mut notes = vec![note];
    if let Some(usage) = usage.filter(|_| out.code != 0 && out.stdout.contains("revisit_by")) {
        notes.push(usage);
    }
    read::with_notes(out, &notes, json)
}

/// `args` as the dispatch reads it, rewritten once per call before any part of the dispatch reads
/// the key or the verb, so the answer, the card and the usage row agree. A role in the key slot
/// becomes its address ([`roles::apply`]). Then, in order: a core verb name in the key slot is
/// moved to the root ledger by [`root::root_form`] (a core name never runs a script, and `check.py`
/// of the root runs only after the core `check`); a natural verb of a typed collection becomes
/// `close` or `edit` ([`natural::apply`]), so it wins over a collection script of its name; when
/// it read none, a status word, a read word or an entry key in the verb slot becomes the core call
/// it means ([`verb_slot::apply`]), where a script of its name wins; any
/// other word that names a runnable root script `docs/boxes/scripts/<word>.py` becomes a root verb
/// with no key through [`as_root_verb`], which needs no ledger. A live box key wins over a root
/// script of its name. A call whose root does not resolve stays as typed, and the path it takes
/// reports why. The second value is what a rewritten verb says about its reading ([`natural::Reading`]).
fn moved(args: BoxArgs, cwd: &Path) -> (BoxArgs, Option<natural::Reading>) {
    let args = lift_project(args, cwd);
    let Ok(root) = project_root(&args, cwd) else {
        return (args, None);
    };
    let args = roles::apply(args, &root);
    let args = root::root_form(args);
    if args.root_form {
        return (args, None);
    }
    let (args, reading) = match natural::apply(args, &root) {
        (args, None) => verb_slot::apply(args, &root),
        read => read,
    };
    (as_root_verb(&args, &root).unwrap_or(args), reading)
}

/// `--project <dir>` or `--project=<dir>` among the arguments after the key, where `<dir>` is a
/// directory that exists, moved to `args.project`, which is where the flag belongs: the reading is
/// the only one, so the call goes on as if it had been typed before the key. A `--project` that
/// names no directory stays among the arguments, and the verb refuses it. A call that already has
/// a `--project` is left as it is.
fn lift_project(mut args: BoxArgs, cwd: &Path) -> BoxArgs {
    if args.project.is_some() {
        return args;
    }
    let mut i = 0;
    while i < args.args.len() {
        let (dir, width) = match args.args[i].strip_prefix("--project=") {
            Some(dir) => (dir.to_string(), 1),
            None if args.args[i] == "--project" && i + 1 < args.args.len() => {
                (args.args[i + 1].clone(), 2)
            }
            None => {
                i += 1;
                continue;
            }
        };
        if cwd.join(&dir).is_dir() {
            args.project = Some(PathBuf::from(dir));
            args.args.drain(i..i + width);
            return args;
        }
        i += 1;
    }
    args
}

/// What [`evaluate_run`] decided, and what the usage row of the run needs to know about it.
struct Evaluated {
    /// What the call prints and exits with.
    outcome: Outcome,
    /// The git root the call worked in; `None` when it could not be resolved.
    root: Option<PathBuf>,
    /// The one-line reason of a refusal (`NOT DONE` or `NOT SHOWN`), else empty. Taken before the
    /// card is put in front, so the card is never part of it.
    reason: String,
    /// Repo-relative paths this call actually wrote, recorded on `call:box` usage rows.
    written_paths: Vec<String>,
}

/// [`evaluate_in`], and the root and the refusal reason the call used. The commands that the answer
/// names carry the `--project` of the call.
fn evaluate_run(
    args: &BoxArgs,
    cwd: &Path,
    today: NaiveDate,
    exe: Result<&Path, &str>,
    session: &Session,
) -> Evaluated {
    in_project(args.project.as_deref(), || {
        evaluate_view(args, cwd, today, exe, session)
    })
}

fn evaluate_view(
    args: &BoxArgs,
    cwd: &Path,
    today: NaiveDate,
    exe: Result<&Path, &str>,
    session: &Session,
) -> Evaluated {
    let json = wants_json(args);
    let answer = answer_of(args);
    let card = core::first_box_call(session);
    let mut ran_reason = String::new();
    let rec = record::Recorder::of(session);
    if card && !json && matches!(answer, Answer::Script | Answer::Check) {
        use std::io::Write;
        let mut stdout = std::io::stdout();
        let _ = writeln!(stdout, "{}", core::CARD);
        let _ = stdout.flush();
    }
    let (out, root) = match project_root(args, cwd) {
        Ok(root) => {
            let out = show(
                args,
                &root,
                today,
                exe,
                json,
                &mut ran_reason,
                session,
                &rec,
            )
            .unwrap_or_else(|e| not_shown(json, &one_line(&e)));
            let out = view_with_project(out, args.project.as_deref(), json);
            (out, Some(root))
        }
        Err(e) => (not_shown(json, &one_line(&e)), None),
    };
    // A verb that ran has its reason from the end of its output; a refusal has it in its text.
    let reason = if ran_reason.is_empty() {
        refusal_reason(&out.stdout)
    } else {
        ran_reason
    };
    Evaluated {
        outcome: with_core(out, answer, card, json),
        root,
        reason,
        written_paths: rec.written_paths(),
    }
}
/// Whether the call makes a box: the key is `new`, a template follows, and it is not a request for
/// the help of `new` (any spelling of that is [`asks_for_help_of`], and makes nothing).
fn is_make(args: &BoxArgs) -> bool {
    args.key.as_deref() == Some("new") && args.verb.is_some() && !asks_for_help_of(args, "new")
}

/// [`evaluate_run`] for a make, which is async because it goes through the `doc` door. It takes the
/// same card, the same root and the same refusal reason, and its answer is `Answer::Whole`, so
/// `run` shares the tail (the usage row, the print and the exit) with every other answer.
async fn make_run(args: &BoxArgs, cwd: &Path, session: &Session) -> Evaluated {
    let json = wants_json(args);
    let card = core::first_box_call(session);
    let root = project_root(args, cwd).ok();
    let mut out = new::create(args, cwd).await;
    let reason = refusal_reason(&out.stdout);
    let made = skeleton::after_a_write(args, cwd, out.code).await;
    skeleton::attach(&mut out, &made, json);
    Evaluated {
        outcome: with_core(out, Answer::Whole, card, json),
        root,
        reason,
        written_paths: Vec::new(),
    }
}

/// [`evaluate_run`] for `codescout box scratch …` ([`scratch::run`]), which is async because
/// `promote` files through the `doc` door of the checkout. It takes the same root and the same
/// refusal reason, and its answer is `Answer::Whole`, with no core card. A terminal stdin is read
/// as empty, as in [`write`].
async fn scratch_run(args: &BoxArgs, cwd: &Path, session: &Session) -> Evaluated {
    use std::io::IsTerminal;
    let stdin = std::io::stdin();
    let mut empty = std::io::empty();
    let mut locked;
    let input: &mut dyn std::io::Read = if stdin.is_terminal() {
        &mut empty
    } else {
        locked = stdin.lock();
        &mut locked
    };
    let (rec, mut input) = record::Recorder::of(session).of_call(&args.args, input);
    let mut done = scratch_run_in(args, cwd, session, &mut input).await;
    if let Some(note) = scratch::unread_note(args) {
        done.outcome = note_unread_stdin(
            done.outcome,
            rec.has_read_stdin(),
            crate::platform::stdin_has_unread,
            note,
            scratch::wants_json(args),
        );
    }
    done
}

/// [`scratch_run`] with the input given.
async fn scratch_run_in(
    args: &BoxArgs,
    cwd: &Path,
    session: &Session,
    input: &mut dyn std::io::Read,
) -> Evaluated {
    let json = scratch::wants_json(args);
    // A scratch call teaches its own usage (`codescout box scratch --help`): it prints no core card
    // and does not record one, so the next box call of the session still prints it.
    let card = !scratch::is_scratch(args) && core::first_box_call(session);
    let root = project_root(args, cwd).ok();
    let ran = scratch::run(args, cwd, session, input);
    let out = in_project_async(args.project.as_deref(), ran).await;
    let out = view_with_project(out, args.project.as_deref(), json);
    let reason = refusal_reason(&out.stdout);
    Evaluated {
        outcome: with_core(out, Answer::Whole, card, json),
        root,
        reason,
        written_paths: Vec::new(),
    }
}

/// Whether the call runs a core write ([`core::WRITES`]): a box key, a write verb, and not a request
/// for the help of that verb (any spelling of that is [`asks_for_help`], and writes nothing).
fn is_write(args: &BoxArgs) -> bool {
    !is_root_command(args)
        && args.key.is_some()
        && args.verb.as_deref().is_some_and(core::is_write)
        && !asks_for_help(args)
}

/// [`evaluate_run`] for a core write, which is async because it goes through the `doc` door. It
/// takes the same card, the same root and the same refusal reason, and its answer is
/// `Answer::Whole`, so `run` shares the tail (the usage row, the print and the exit) with every
/// other answer. A failed commit step gives the row its words, as a script verb's run does.
async fn write_run(args: &BoxArgs, cwd: &Path, session: &Session) -> Evaluated {
    let json = wants_json(args);
    let card = core::first_box_call(session);
    let mut ran_reason = String::new();
    let rec = record::Recorder::of(session);
    let mut made = skeleton::Step::default();
    let (mut out, root) = match project_root(args, cwd) {
        Ok(root) => {
            let mut out = write(args, &root, cwd, json, &mut ran_reason, &rec, &mut made)
                .await
                .unwrap_or_else(|e| not_done(json, &one_line(&e)));
            out.stdout = record::commit_line_from(&out.stdout, &root, cwd, json);
            out = write::with_project(out, args.project.as_deref(), json);
            // Exit 2 says that nothing was written: a refusal after the make of the skeleton left files.
            if out.code == 2 && !made.lines.is_empty() {
                out.code = 1;
            }
            (out, Some(root))
        }
        Err(e) => (not_shown(json, &one_line(&e)), None),
    };
    let reason = if ran_reason.is_empty() {
        refusal_reason(&out.stdout)
    } else {
        ran_reason
    };
    let after = skeleton::after_a_write(args, cwd, out.code).await;
    made.lines.extend(after.lines);
    made.files.extend(after.files);
    skeleton::attach(&mut out, &made, json);
    Evaluated {
        outcome: with_core(out, Answer::Whole, card, json),
        root,
        reason,
        written_paths: rec.written_paths(),
    }
}
/// Whether the call asks the semantic index: a box key, the verb `find` with `--meaning` among its
/// arguments, and not a request for the help of `find` (any spelling of that is [`asks_for_help`],
/// and searches nothing). Every other `find` reads the folder and stays in the sync [`evaluate`].
/// The key-less form (`root_form`, which moved the call to the root ledger) asks the index over every
/// box, and [`meaning_run`] sends it there.
fn is_meaning(args: &BoxArgs) -> bool {
    !is_root_command(args)
        && args.key.is_some()
        && args.verb.as_deref() == Some("find")
        && !asks_for_help(args)
        && read::asks_for_meaning(&args.args)
}

/// [`evaluate_run`] for `find --meaning`, which is async because it goes through the `doc` door. It
/// takes the same card, the same root and the same refusal reason, and its answer is
/// `Answer::Whole`, so `run` shares the tail (the usage row, the print and the exit) with every
/// other answer. The row is the verb `find` with the arguments as given, the flag included. A query
/// reads and writes nothing, so it takes no write lock.
async fn meaning_run(args: &BoxArgs, cwd: &Path, session: &Session) -> Evaluated {
    let ranked = rank_by_meaning(args, cwd, session);
    in_project_async(args.project.as_deref(), ranked).await
}

async fn rank_by_meaning(args: &BoxArgs, cwd: &Path, session: &Session) -> Evaluated {
    let json = wants_json(args);
    let card = core::first_box_call(session);
    let (out, root) = match project_root(args, cwd) {
        Ok(root) if misplaced_entry(&root, args).is_some() => {
            let why = misplaced_entry(&root, args).map(|m| misplaced_refusal(&m, args));
            let out = not_shown(json, &why.unwrap_or_default());
            let out = view_with_project(out, args.project.as_deref(), json);
            (out, Some(root))
        }
        Ok(root) => {
            let key = args.key.as_deref().unwrap_or_default();
            let (rest, _) = read::without_json(&args.args, json);
            // The key-less form searches every collection; the key of a box of several searches
            // those; the key of one collection searches it.
            let out = if args.root_form {
                let targets = names::collection_targets(&root);
                read::find_many_by_meaning(&root, targets, None, &rest, json).await
            } else {
                match names::aim(&root, key) {
                    names::Aim::Box { key, collections } => {
                        let targets = collections
                            .iter()
                            .map(|a| (a.to_string(), a.clone()))
                            .collect();
                        read::find_many_by_meaning(&root, targets, Some(&key), &rest, json).await
                    }
                    names::Aim::Collection(target) => {
                        read::find_by_meaning(&root, &target, &rest, json).await
                    }
                }
            };
            let out = out.unwrap_or_else(|e| not_shown(json, &one_line(&e)));
            let out = view_with_project(out, args.project.as_deref(), json);
            (out, Some(root))
        }
        Err(e) => (not_shown(json, &one_line(&e)), None),
    };
    let reason = refusal_reason(&out.stdout);
    Evaluated {
        outcome: with_core(out, Answer::Whole, card, json),
        root,
        reason,
        written_paths: Vec::new(),
    }
}

/// Run the write verb of `args` in `root` with this process's stdin. A terminal stdin is read as
/// empty, so a call that sends nothing is refused instead of waiting for typing. `made` gets the step
/// of the skeleton that a first `add` makes before it files ([`skeleton::before_first_add`]).
async fn write(
    args: &BoxArgs,
    root: &Path,
    cwd: &Path,
    json: bool,
    reason: &mut String,
    rec: &record::Recorder,
    made: &mut skeleton::Step,
) -> Result<Outcome> {
    use std::io::IsTerminal;
    let (Some(key), Some(verb)) = (args.key.as_deref(), args.verb.as_deref()) else {
        return Ok(not_done(json, "a write needs a box key and a verb"));
    };
    if let Some(m) = misplaced_entry(root, args) {
        return Ok(not_done(json, &misplaced_refusal(&m, args)));
    }
    let (mut rest, _) = read::without_json(&args.args, json);
    // Every write but `add` goes to one collection: the one the key names, or the one of the box that
    // its entry is in; a box of several is refused naming each when none decides. It is read here,
    // before the recorder keeps the words of the call. `add` files by its kind (`write::add`), after
    // the ledger is made.
    let mut routed = None;
    let mut note = None;
    if verb != "add" {
        if let Some(refused) = root::refusal(args, root, false) {
            return Ok(not_done(json, &refused));
        }
        match on_box::aimed(root, names::aim(root, key), verb, &rest, json) {
            Ok(aimed) => {
                rest = aimed.args;
                note = aimed.note;
                routed = Some(aimed.target);
            }
            Err(out) => return Ok(out),
        }
    }
    let stdin = std::io::stdin();
    let mut empty = std::io::empty();
    let mut locked;
    let input: &mut dyn std::io::Read = if stdin.is_terminal() {
        &mut empty
    } else {
        locked = stdin.lock();
        &mut locked
    };
    let (rec, mut input) = rec.clone().of_call(&rest, input);
    // The first `add` of a repository makes the root ledger it files in. Its checks read the input, so
    // what they read is kept and the add reads it again.
    let mut read = Vec::new();
    if skeleton::makes_the_ledger(args, root) {
        let mut kept = Kept {
            inner: &mut input,
            read: &mut read,
        };
        *made = match skeleton::before_first_add(args, root, cwd, &rest, &mut kept).await {
            Ok(step) => step,
            Err(refused) => return Ok(write::refused(json, &refused)),
        };
        if let Some(why) = &made.ledger_refused {
            return Ok(not_done(
                json,
                &format!("{}: {why}", skeleton::LEDGER_NOT_MADE),
            ));
        }
    }
    let mut input = std::io::Read::chain(std::io::Cursor::new(read), input);
    let input: &mut dyn std::io::Read = &mut input;
    let target = match routed {
        Some(target) => target,
        None => {
            if let Some(refused) = root::refusal(args, root, false) {
                return Ok(not_done(json, &refused));
            }
            match names::aim(root, key) {
                names::Aim::Collection(target) => target,
                names::Aim::Box { .. } => key.to_string(),
            }
        }
    };
    let key = target.as_str();
    let out = match verb {
        "add" => write::add(root, key, &rest, json, input, reason, &rec).await,
        "now" => write::now(root, key, &rest, json, input, reason, &rec).await,
        "edit" => write::edit(root, key, &rest, json, input, reason, &rec).await,
        "close" => write::close(root, key, &rest, json, input, reason, &rec).await,
        "promote" => promote::promote(root, key, &rest, json, input, &rec).await,
        "supersede" => write::supersede(root, key, &rest, json, input, reason, &rec).await,
        "reaffirm" => write::reaffirm(root, key, &rest, json, input, reason, &rec).await,
        "end" => end::end(root, key, &rest, json, &rec).await,
        other => Ok(not_done(json, &format!("`{other}` is not a write verb"))),
    }?;
    // A call whose words or flags give the change leaves stdin alone: a loop may be reading it.
    let out = match unread_note(verb, &rest) {
        Some(unread) => note_unread_stdin(
            out,
            rec.has_read_stdin(),
            crate::platform::stdin_has_unread,
            unread,
            json,
        ),
        None => out,
    };
    Ok(match note {
        Some(note) => read::with_notes(out, &[note], json),
        None => out,
    })
}

/// A reader that keeps a copy of every byte it gives.
struct Kept<'a, R> {
    inner: &'a mut R,
    read: &'a mut Vec<u8>,
}

impl<R: std::io::Read> std::io::Read for Kept<'_, R> {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        let n = self.inner.read(buf)?;
        self.read.extend_from_slice(&buf[..n]);
        Ok(n)
    }
}

/// What the write `verb` with the words `rest` says about a stdin it left unread; `None` for a call
/// that takes no text (`end`, and `promote --to-file`, which writes no entry) and for one that files
/// an entry with a text from its words.
///
/// A loop or a script may own those bytes, and `-` there would take the next row for this entry:
/// each note names that case first, then what was not written, then the form that works.
fn unread_note(verb: &str, rest: &[String]) -> Option<&'static str> {
    match verb {
        "edit" => Some(
            "stdin was not read; that is right when a loop or a script feeds it, but if it holds \
             a JSON change for this entry, that change was not made: send it with `-`",
        ),
        "now" => Some(
            "stdin was not read; that is right when a loop or a script feeds it, but if it holds \
             the text for this entry, that text was not written: send it with `now <entry> -`",
        ),
        // `close` does not run twice on an entry: `now` is the one call that adds text blind.
        "close" => Some(
            "stdin was not read; that is right when a loop or a script feeds it, but if it holds \
             the reason for this entry, that reason was not written: add it with `now <entry> -`, \
             which writes its `## Now` section",
        ),
        "promote" if rest.iter().any(|w| w == "--to-file") => None,
        "add" | "promote" | "supersede" | "reaffirm" if gives_a_text(rest) => None,
        // Not `edit --text body -`: it would delete the relation lines that the verb wrote.
        "add" | "promote" | "supersede" => Some(
            "stdin was not read; that is right when a loop or a script feeds it, but if it holds \
             the text of the new entry, that text was not written: add it with \
             `now <new entry> -`, which writes its `## Now` section",
        ),
        "reaffirm" => Some(
            "stdin was not read; that is right when a loop or a script feeds it, but if it holds \
             the reason, that reason was not written: add it with \
             `reaffirm <entry> --text reason -`",
        ),
        _ => None,
    }
}

/// Whether the words of a call that files an entry give its text: a `--text`, a JSON object with a
/// text key, or an `@file`, which is not read here.
fn gives_a_text(words: &[String]) -> bool {
    words.iter().any(|w| {
        w == "--text"
            || w.starts_with('@')
            || serde_json::from_str::<serde_json::Map<String, serde_json::Value>>(w).is_ok_and(
                |o| {
                    ["body", "text", "reason"]
                        .iter()
                        .any(|k| o.contains_key(*k))
                },
            )
    })
}

/// `out` with `note` when the call wrote (exit 2 is a refusal, exit 1 a failure after the write), did
/// not read stdin and `waiting` finds bytes there.
fn note_unread_stdin(
    out: Outcome,
    was_read: bool,
    waiting: impl FnOnce() -> bool,
    note: &str,
    json: bool,
) -> Outcome {
    if out.code == 2 || was_read || !waiting() {
        return out;
    }
    read::with_notes(out, &[note.to_string()], json)
}

/// The reason of a refusal in `stdout` (a `NOT DONE — …` or `NOT SHOWN — …` line, or the object
/// `--json` prints), and an empty text for any other output.
fn refusal_reason(stdout: &str) -> String {
    for prefix in ["NOT DONE — ", "NOT SHOWN — "] {
        if let Some(rest) = stdout.strip_prefix(prefix) {
            return rest.lines().next().unwrap_or_default().to_string();
        }
    }
    serde_json::from_str::<serde_json::Value>(stdout)
        .ok()
        .and_then(|v| {
            let reason = v.get("not_done").or_else(|| v.get("not_shown"))?;
            reason.as_str().map(str::to_string)
        })
        .unwrap_or_default()
}

/// Evaluate with the current directory, today's date, this binary and the session of this process
/// ([`Session::from_env`]), write the usage row of a core verb run, a script verb run or an open,
/// print, and exit with the code when it is not `0`.
pub async fn run(args: BoxArgs) -> Result<()> {
    use std::io::Write;

    let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    // `at` runs in a harness hook after a native call: it reads the file's own repository, never
    // the current directory's, so it takes none of the steps below (the layout refusal, the
    // skeleton, the sweep and its commits, the `call:box` row) and writes its own row.
    if at::is_at(&args) {
        let out = at::at_run(&args, &cwd);
        let mut stdout = std::io::stdout();
        let _ = stdout.write_all(out.stdout.as_bytes());
        let _ = stdout.flush();
        if out.code != 0 {
            std::process::exit(out.code);
        }
        return Ok(());
    }
    if umbrella::is_umbrella(&args) {
        let out = umbrella::umbrella_run(&args, &cwd);
        let mut stdout = std::io::stdout();
        let _ = stdout.write_all(out.stdout.as_bytes());
        let _ = stdout.flush();
        if out.code != 0 {
            std::process::exit(out.code);
        }
        return Ok(());
    }
    let typed_runs_on_it = runs_on_the_old_layout(&args);
    let (args, reading) = moved(args, &cwd);
    if let Some(out) = old_layout_refusal(&args, &cwd, typed_runs_on_it) {
        let out = view_with_project(out, args.project.as_deref(), wants_json(&args));
        let mut stdout = std::io::stdout();
        let _ = stdout.write_all(out.stdout.as_bytes());
        let _ = stdout.flush();
        std::process::exit(out.code);
    }
    let session = Session::from_env();
    // The key of an entry of the session's scratch box in the verb slot needs the session, which
    // `moved` has not: read here, before anything reads the verb, so the usage row names `show`.
    let (args, reading) = match reading {
        None => scratch::entry_key_as_show(args, &cwd, &session),
        read => (args, read),
    };
    let read_only_json = is_read_only_json(&args);
    let resolved_root = project_root(&args, &cwd).ok();
    if let Some(root) = resolved_root.as_deref() {
        if is_uninitialized_box_read(&args, root) {
            let out = not_shown(
                true,
                &format!(
                    "no boxes in this repository; {}",
                    skeleton::first_write(root)
                ),
            );
            let out = view_with_project(out, args.project.as_deref(), true);
            let mut stdout = std::io::stdout();
            let _ = stdout.write_all(out.stdout.as_bytes());
            let _ = stdout.flush();
            std::process::exit(out.code);
        }
    }
    let skip_usage = read_only_json
        && resolved_root
            .as_deref()
            .is_some_and(|root| !root.join(".codescout").exists());
    let exe = self_exe();
    let exe_ref = exe.as_deref().map_err(|e| e.to_string());
    let started_at = crate::usage::db::now_timestamp();
    let timer = std::time::Instant::now();
    // The first box call of a session takes its `changes` baseline here, before the call acts, so
    // what the call writes shows in the next `changes`. Read-only `--json` calls skip baseline
    // writes, batched-box sweeps, and dead-scratch promotion so they never mutate git or disk state. A
    // repository with no box has nothing to compare, and a bare call there leaves no file.
    if !read_only_json {
        if let Some(root) = resolved_root.as_deref().filter(|r| has_boxes(r)) {
            changes::ensure_baseline(&args, root, &session);
        }
    }
    // Before the call, so a view shows what is left; the lines go with the answer below.
    let sweep_lines = if read_only_json {
        Vec::new()
    } else {
        pending::sweep(&args, &cwd).await
    };
    // The root view only: the open entries of a kind with a default target (friction, residual,
    // question, ruling) in the scratch boxes of the sessions that are gone go to their targets before
    // the view reads the scratch boxes.
    let promoted_lines = if read_only_json {
        Vec::new()
    } else {
        let promoted = scratch::promote_dead(&args, &cwd, &session);
        in_project_async(args.project.as_deref(), promoted).await
    };
    // The entry an editing verb is about to change, read before the verb runs (best effort: `None`
    // leaves the usage row as it was).
    let before = usage_input(&args)
        .zip(project_root(&args, &cwd).ok())
        .and_then(|(input, root)| entry_facts::before(&root, &input));
    let mut done = if is_make(&args) {
        make_run(&args, &cwd, &session).await
    } else if scratch::is_scratch(&args) {
        scratch_run(&args, &cwd, &session).await
    } else if is_write(&args) {
        write_run(&args, &cwd, &session).await
    } else if is_meaning(&args) {
        meaning_run(&args, &cwd, &session).await
    } else if flush::is_flush(&args) {
        flush::flush_run(&args, &cwd, &session).await
    } else if migrate::is_migrate(&args) {
        migrate::migrate_run(&args, &cwd).await
    } else if mv::is_mv(&args) {
        mv::mv_run(&args, &cwd).await
    } else if replay::is_relayout(&args) {
        replay::relayout_run(&args, &cwd).await
    } else {
        evaluate_run(
            &args,
            &cwd,
            Utc::now().date_naive(),
            exe_ref.as_ref().map(|p| &**p).map_err(|s| s.as_str()),
            &session,
        )
    };
    done.outcome = in_project(args.project.as_deref(), || {
        with_reading(done.outcome, reading, wants_json(&args))
    });
    if args.project.is_some() && done.outcome.stdout.contains("pending") {
        let foreign = resolved_root
            .as_deref()
            .and_then(|r| foreign_project(args.project.as_deref(), &cwd, r));
        done.outcome = with_foreign_pending(done.outcome, foreign.as_deref(), wants_json(&args));
    }
    pending::attach(&args, &mut done.outcome, &sweep_lines);
    pending::attach_lines(
        &args,
        &mut done.outcome,
        "scratch_promoted",
        &promoted_lines,
    );
    if !skip_usage {
        record_box_run(
            &args,
            &done,
            &started_at,
            timer.elapsed(),
            session.native_id(),
            before.as_ref(),
        );
    }
    if should_sync_after_box_run(
        &args,
        done.outcome.code,
        &done.written_paths,
        !promoted_lines.is_empty(),
    ) {
        if let Some(root) = done.root.as_deref().or(resolved_root.as_deref()) {
            crate::librarian::tools::reindex_derived::spawn_background_sync(root);
        }
    }
    let out = done.outcome;
    let mut stdout = std::io::stdout();
    let _ = stdout.write_all(out.stdout.as_bytes());
    let _ = stdout.flush();
    if out.code != 0 {
        std::process::exit(out.code);
    }
    Ok(())
}

/// Whether a completed `codescout box` command wrote markdown files into the repository and should
/// spawn the best-effort detached derived-vector sync.
///
/// `codescout box new` (`is_make`) is excluded here because `new::create` writes through
/// `cli::call::call_tool`, which already triggers `spawn_background_sync` in `run_recorded_tail`.
fn should_sync_after_box_run(
    args: &BoxArgs,
    exit_code: i32,
    written_paths: &[String],
    promoted_dead: bool,
) -> bool {
    if promoted_dead {
        return true;
    }
    if exit_code != 0 || is_make(args) {
        return false;
    }
    if scratch::is_scratch(args) {
        return scratch::is_promote(args);
    }
    is_write(args)
        || mv::is_mv(args)
        || migrate::is_migrate(args)
        || replay::is_relayout(args)
        || !written_paths.is_empty()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::Value;

    // mutation: a refused call gets the note too, or the note breaks the object of `--json`.
    #[test]
    fn the_note_of_an_unread_stdin_is_for_a_call_that_succeeded_and_keeps_the_json() {
        let out = |code: i32, stdout: &str| Outcome {
            code,
            stdout: stdout.to_string(),
        };
        let refused = note_unread_stdin(
            out(2, "NOT DONE — x\n"),
            false,
            || true,
            unread_note("edit", &[]).unwrap(),
            false,
        );
        assert_eq!(refused.stdout, "NOT DONE — x\n");
        let read = note_unread_stdin(
            out(0, "k\n"),
            true,
            || true,
            unread_note("edit", &[]).unwrap(),
            false,
        );
        assert_eq!(read.stdout, "k\n");
        let noted = note_unread_stdin(
            out(0, "{\"done\":true}\n"),
            false,
            || true,
            unread_note("edit", &[]).unwrap(),
            true,
        );
        let v: Value = serde_json::from_str(&noted.stdout).unwrap();
        assert_eq!(v["done"], true);
        let note = v["notes"][0].as_str().unwrap();
        assert!(note.contains("a loop or a script feeds it"), "{note}");
    }

    fn today() -> NaiveDate {
        NaiveDate::from_ymd_opt(2026, 11, 15).unwrap()
    }

    #[test]
    fn a_verb_over_a_whole_box_opens_the_index_once() {
        use crate::librarian::derived::reader::{open_fresh, READONLY_OPENS};
        const README: &str = "---\ntitle: L\nlifetime: ledger\nentry_kinds: [decision]\n\
            statuses: {accepted: open, superseded: terminal}\ninitial_status: accepted\n\
            anchored_kinds: [decision]\n---\nRules.\n";
        const ENTRY: &str = "---\nentry_kind: decision\ntitle: E\nstatus: accepted\n\
            status_since: 2026-11-01\ncreated: 2026-11-01\n---\nText.\n";
        let (_tmp, root) = crate::librarian::derived::testkit::opted_in(&[
            ("docs/boxes/q/one/readme.md", README),
            ("docs/boxes/q/one/first.md", ENTRY),
            ("docs/boxes/q/two/readme.md", README),
            ("docs/boxes/q/two/second.md", ENTRY),
        ]);
        drop(open_fresh(&root).unwrap());
        let names::Aim::Box { collections, .. } = names::aim(&root, "q") else {
            panic!("a box of two collections");
        };
        assert_eq!(collections.len(), 2);
        for verb in ["check", "decisions", "timeline"] {
            let args = BoxArgs {
                key: Some("q".into()),
                verb: Some(verb.into()),
                args: Vec::new(),
                project: None,
                json: false,
                help: false,
                root_form: false,
            };
            READONLY_OPENS.with(|n| n.set(0));
            read_over(&args, &root, "q", &collections, verb, Err("none"), false);
            assert_eq!(READONLY_OPENS.with(|n| n.get()), 1, "{verb}");
        }
    }

    /// Write the git hook `name` of the repository `root` with this `text`, executable. A child writes
    /// it: a fork of another test can hold a descriptor of this process open, and git then cannot
    /// exec the hook (`ETXTBSY`). It says so on stderr, and `git add` still exits 0.
    pub(crate) fn git_hook(root: &Path, name: &str, text: &str) {
        let path = root.join(".git/hooks").join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        if cfg!(not(unix)) {
            return std::fs::write(path, text).unwrap();
        }
        let wrote = std::process::Command::new("sh")
            .args(["-c", "printf %s \"$2\" > \"$1\" && chmod 755 \"$1\"", "sh"])
            .arg(path)
            .arg(text)
            .status()
            .unwrap();
        assert!(wrote.success(), "the hook {name}");
    }

    /// A temp directory with a `.git` folder, the fixture of `hot_view`'s tests. The read verbs'
    /// tests (`read.rs`) build their boxes on it too.
    pub(crate) struct Repo {
        dir: tempfile::TempDir,
    }

    impl Repo {
        /// A real, empty git repository: an empty `.git` folder would let `git` search the parent
        /// folders, and read the state of whatever repository holds the temp directory.
        pub(crate) fn new() -> Repo {
            let repo = Repo {
                dir: tempfile::tempdir().unwrap(),
            };
            // Without the variables that redirect git, which the caller may export (bug 768aba4b6416840c).
            let mut init = std::process::Command::new("git");
            init.arg("init").arg("-q").arg(repo.path());
            for var in crate::util::git_env::GIT_REDIRECTING_ENV {
                init.env_remove(var);
            }
            let init = init.status().unwrap();
            assert!(init.success(), "git init");
            repo
        }

        pub(crate) fn path(&self) -> &Path {
            self.dir.path()
        }

        pub(crate) fn write(&self, rel: &str, text: &str) {
            let p = self.path().join(rel);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, text).unwrap();
        }

        pub(crate) fn ledger(&self, key: &str) {
            self.write(
                        &format!("docs/boxes/{key}/{key}/readme.md"),
                        "---\ntitle: L\nlifetime: ledger\nentry_kinds: [f]\nstatuses: {open: open, fixed: terminal}\ninitial_status: open\n---\nThe readme body.\n",
                    );
        }

        fn entry(&self, key: &str, name: &str) {
            self.write(
                &format!("docs/boxes/{key}/{key}/{name}.md"),
                "---\nentry_kind: f\ntitle: t\nstatus: open\nstatus_since: 2026-11-10\ncreated: 2026-11-10\n---\n",
            );
        }
        /// An entry of the box `key` with this `title` (any text: it is written as a quoted scalar),
        /// `status` and `created` day. `archived` gives it an `archived:` line.
        pub(crate) fn entry_with(
            &self,
            key: &str,
            name: &str,
            title: &str,
            status: &str,
            created: &str,
            archived: bool,
        ) {
            let title = serde_json::to_string(title).unwrap();
            let archived = if archived {
                format!("archived: {created}\n")
            } else {
                String::new()
            };
            self.write(
                &format!("docs/boxes/{key}/{key}/{name}.md"),
                &format!(
                    "---\nentry_kind: f\ntitle: {title}\nstatus: {status}\nstatus_since: {created}\ncreated: {created}\n{archived}---\n"
                ),
            );
        }

        fn run(&self, key: Option<&str>, json: bool) -> Outcome {
            let args = BoxArgs {
                key: key.map(str::to_string),
                verb: None,
                args: Vec::new(),
                project: None,
                json,
                help: false,
                root_form: false,
            };
            evaluate(&args, self.path(), today(), Err("no binary in a unit test"))
        }
    }

    pub(crate) fn parse(out: &Outcome) -> Value {
        serde_json::from_str(&out.stdout)
            .unwrap_or_else(|e| panic!("stdout is JSON ({e}): {out:?}"))
    }
    fn args_of(key: Option<&str>, verb: Option<&str>, rest: &[&str], help: bool) -> BoxArgs {
        BoxArgs {
            key: key.map(str::to_string),
            verb: verb.map(str::to_string),
            args: rest.iter().map(|s| s.to_string()).collect(),
            project: None,
            json: false,
            help,
            root_form: false,
        }
    }

    /// One call of `codescout box` as `run` dispatches it (a make, a write, else the read), with no
    /// binary, no stdin and no process exit: the end-to-end path of a unit test.
    async fn drive(root: &Path, key: &str, verb: &str, rest: &[&str]) -> Outcome {
        let mut args = args_of(Some(key), Some(verb), rest, false);
        args.project = Some(root.to_path_buf());
        let session = Session::none();
        let (args, _) = moved(args, root);
        let done = if is_make(&args) {
            make_run(&args, root, &session).await
        } else if is_write(&args) {
            write_run(&args, root, &session).await
        } else if mv::is_mv(&args) {
            mv::mv_run(&args, root).await
        } else if replay::is_relayout(&args) {
            replay::relayout_run(&args, root).await
        } else {
            evaluate_run(
                &args,
                root,
                today(),
                Err("no binary in a unit test"),
                &session,
            )
        };
        done.outcome
    }

    /// The box `q` of two decision collections: `one` holds `2026-11-20-alpha`, and `two` holds the
    /// decisions `2026-11-21-beta` and `2026-11-22-gamma`.
    fn box_of_two() -> (tempfile::TempDir, PathBuf) {
        let readme = "---\ntitle: L\nlifetime: ledger\nentry_kinds: [decision]\nanchored_kinds: [decision]\nstatuses: {accepted: open, done: terminal, superseded: terminal, promoted: terminal}\ninitial_status: accepted\n---\nRules.\n";
        let entry = |title: &str| {
            format!("---\nentry_kind: decision\ntitle: {title}\nstatus: accepted\nstatus_since: 2026-11-01\ncreated: 2026-11-01\n---\nThe text.\n")
        };
        crate::librarian::derived::testkit::opted_in(&[
            ("docs/boxes/q/one/readme.md", readme),
            ("docs/boxes/q/two/readme.md", readme),
            (
                "docs/boxes/q/one/2026-11-20-alpha.md",
                &entry("Alpha thing"),
            ),
            ("docs/boxes/q/two/2026-11-21-beta.md", &entry("Beta thing")),
            (
                "docs/boxes/q/two/2026-11-22-gamma.md",
                &entry("Gamma thing"),
            ),
            ("body.md", "Because.\n"),
        ])
    }

    // mutation: route the call but hand the verb the words as typed, in the read or in the write path.
    // docs/boxes/quality/frictions/2026-12-30-box-measures-show-collection-key-is-refused-while-box-show.md
    #[tokio::test]
    async fn every_entry_verb_takes_an_entry_written_with_its_collection() {
        let calls: [(&str, &[&str]); 13] = [
            ("show", &["@", "--full"]),
            ("timeline", &["--entry", "@"]),
            ("timeline", &["--entry=@"]),
            ("now", &["@", "Next."]),
            (
                "edit",
                &[
                    "--rel",
                    "depends_on",
                    "2026-11-20-alpha",
                    "--title",
                    "New.",
                    "@",
                ],
            ),
            ("edit", &["--old", "The text.", "--new", "New.", "@"]),
            ("reaffirm", &["@", "--text", "reason", "body.md"]),
            ("close", &["@", "done", "Over."]),
            // The words of a flag stand before the entry; a reason is the key of an entry of `one`.
            ("close", &["--text", "reason", "body.md", "@", "done"]),
            ("close", &["@", "done", "2026-11-20-alpha"]),
            ("promote", &["--to", "q/one", "@"]),
            (
                "supersede",
                &["@", "--title", "Next", "--text", "body", "body.md"],
            ),
            (
                "supersede",
                &[
                    "@",
                    "two/2026-11-22-gamma",
                    "--title",
                    "Next",
                    "--text",
                    "body",
                    "body.md",
                ],
            ),
        ];
        for (verb, rest) in calls {
            // The key of the box, and the key of the one collection.
            for (key, entry) in [
                ("q", "two/2026-11-21-beta"),
                ("q", "q/two/2026-11-21-beta"),
                ("q", "q/2026-11-21-beta"),
                ("q", "two/beta"),
                ("q/two", "two/2026-11-21-beta"),
                ("q/two", "q/two/2026-11-21-beta"),
            ] {
                // Only a full key names a decision to replace.
                if verb == "supersede" && entry == "two/beta" {
                    continue;
                }
                let (_tmp, root) = box_of_two();
                let rest: Vec<String> = rest.iter().map(|w| w.replace('@', entry)).collect();
                let rest: Vec<String> = rest
                    .into_iter()
                    .map(|w| match w.as_str() {
                        "body.md" => root.join("body.md").display().to_string(),
                        _ => w,
                    })
                    .collect();
                let words: Vec<&str> = rest.iter().map(String::as_str).collect();
                let out = drive(&root, key, verb, &words).await;
                let call = format!("box {key} {verb} {words:?}: {}", out.stdout);
                assert_eq!(out.code, 0, "{call}");
                let note = match key {
                    "q" => "note: ran in q/two: ".to_string(),
                    _ => format!("note: read `{entry}` as the entry `2026-11-21-beta`"),
                };
                assert_eq!(out.stdout.matches(&note).count(), 1, "{call}");
                let text =
                    std::fs::read_to_string(root.join("docs/boxes/q/two/2026-11-21-beta.md"))
                        .unwrap();
                let wrote = match verb {
                    "now" => "Next.",
                    "edit" => "New.",
                    "reaffirm" => "Because.",
                    "close" => "status: done",
                    "promote" => "status: promoted",
                    "supersede" => "status: superseded",
                    _ => {
                        assert!(out.stdout.contains("2026-11-21-beta"), "{call}");
                        continue;
                    }
                };
                assert!(text.contains(wrote), "{call}\n{text}");
            }
        }
    }

    // mutation: leave the address of another collection in front of the entry that `supersede` names.
    #[tokio::test]
    async fn supersede_replaces_a_decision_of_another_collection_by_its_address() {
        let (_tmp, root) = box_of_two();
        let rest = ["q/two/2026-11-21-beta", "--title", "Next"];
        let out = drive(&root, "q/one", "supersede", &rest).await;
        assert_eq!(out.code, 0, "{out:?}");
        let text =
            std::fs::read_to_string(root.join("docs/boxes/q/two/2026-11-21-beta.md")).unwrap();
        assert!(text.contains("status: superseded"), "{text}");
    }

    // mutation: remove the address from every word of the call, not only from its entry.
    #[tokio::test]
    async fn a_reason_that_is_the_address_of_an_entry_stays_as_typed() {
        let (_tmp, root) = box_of_two();
        let rest = ["two/2026-11-21-beta", "done", "two/2026-11-22-gamma"];
        let out = drive(&root, "q", "close", &rest).await;
        assert_eq!(out.code, 0, "{out:?}");
        let text =
            std::fs::read_to_string(root.join("docs/boxes/q/two/2026-11-21-beta.md")).unwrap();
        assert!(text.contains("two/2026-11-22-gamma"), "{text}");
    }

    // mutation: drop the scope of `evaluate_run`, name the project in the whole answer, or print one
    // pointer with a plain `codescout box`.
    // docs/boxes/runtime/residuals/2026-12-30-views-and-check-of-a-project-call-print-follow-up-codescout.md
    #[test]
    fn a_view_of_a_project_call_names_the_project_in_its_commands_and_nowhere_else() {
        let r = Repo::new();
        let readme = |kind: &str, more: &str| {
            format!("---\ntitle: L\nlifetime: ledger\nentry_kinds: [{kind}]\n{more}statuses: {{open: open, done: terminal}}\ninitial_status: open\n---\nRules.\n")
        };
        let entry = |kind: &str, title: &str, more: &str| {
            format!("---\nentry_kind: {kind}\ntitle: {title}\nstatus: open\nstatus_since: 2026-11-01\ncreated: 2026-11-01\n{more}---\nThe text.\n")
        };
        // Typed by a user, with the words of a command: it stays as it is.
        const QUOTES: &str = "Why codescout box check is slow";
        let topics = "fields:\n  topics:\n    type: list\n";
        r.write(
            "docs/boxes/runtime/runtime/readme.md",
            &readme("note", topics),
        );
        for n in 0..5 {
            r.write(
                &format!("docs/boxes/runtime/runtime/2026-11-0{n}-n.md", n = n + 1),
                &entry("note", QUOTES, "topics: [gate]\n"),
            );
        }
        r.write(
            "docs/boxes/g/one/readme.md",
            &readme("decision", "anchored_kinds: [decision]\n"),
        );
        r.write(
            "docs/boxes/g/one/2026-11-01-a.md",
            &entry("decision", QUOTES, ""),
        );
        r.write(
            "docs/boxes/g/two/readme.md",
            &readme("task", "fields:\n  case:\n    type: ref\n    to: nowhere\n"),
        );
        // A relation to no entry, and a citation that could be a relation.
        r.write(
            "docs/boxes/g/two/2026-11-01-b.md",
            &format!(
                "{}It implements [[2026-11-01-a]].\n\n**Depends on:** [[2026-11-01-gone]]\n",
                entry("task", QUOTES, "")
            ),
        );
        r.write("docs/boxes/g/two/2026-11-02-bad.md", "no frontmatter\n");
        r.write("docs/boxes/dup/dup/readme.md", &readme("note", ""));
        // Enough collections that the root view gives them one line per box.
        for n in 0..120 {
            r.write(
                &format!("docs/boxes/many/collection-number-{n:03}/readme.md"),
                &readme("note", ""),
            );
        }
        r.write("a b/x.md", "x\n");

        let answer = |key: Option<&str>, verb: Option<&str>, rest: &[&str], named: bool, json| {
            let mut args = args_of(key, verb, rest, false);
            args.project = named.then(|| PathBuf::from("a b"));
            args.json = json;
            let (args, _) = moved(args, r.path());
            let exe = Err("no binary in a unit test");
            evaluate_run(&args, r.path(), today(), exe, &Session::none())
                .outcome
                .stdout
        };
        const NAMED: &str = " --project 'a b'";
        let calls: [(Option<&str>, Option<&str>, &[&str]); 21] = [
            (None, None, &[]),
            (Some("g"), None, &[]),
            (Some("g/one"), None, &[]),
            (Some("g/two"), None, &[]),
            (Some("g"), Some("list"), &[]),
            (Some("g/two"), Some("list"), &[]),
            (Some("g/two"), Some("list"), &["--ready", "--nope", "x"]),
            (Some("g"), Some("find"), &["slow"]),
            (Some("g/two"), Some("find"), &["slow"]),
            (Some("g/two"), Some("show"), &["2026-11-01-b"]),
            (Some("g/two"), Some("show"), &["nothing-like-it"]),
            (Some("g"), Some("show"), &["nothing-like-it"]),
            (Some("nobox"), Some("list"), &[]),
            (Some("check"), None, &[]),
            (Some("g/two"), Some("check"), &[]),
            (Some("check"), None, &["--garden"]),
            (Some("list"), None, &["--ready", "--nope", "x"]),
            (Some("g"), Some("check"), &["--garden"]),
            // A refusal of each collection, inside one answer.
            (Some("g"), Some("decisions"), &["--at", "bad"]),
            (Some("decisions"), None, &[]),
            (Some("timeline"), None, &[]),
        ];
        let mut all = String::new();
        for (key, verb, rest) in calls {
            for json in [false, true] {
                let call = format!("{key:?} {verb:?} {rest:?} json={json}");
                let plain = answer(key, verb, rest, false, json);
                assert!(!plain.contains("--project"), "{call}: {plain}");
                let named = answer(key, verb, rest, true, json);
                assert_eq!(named.replace(NAMED, ""), plain, "{call}");
                for (at, _) in named.match_indices("codescout box") {
                    let (before, after) = (&named[..at], &named[at + "codescout box".len()..]);
                    // The title, and the card of the core verbs, which names a help without a repository.
                    let left_alone = before.ends_with("Why ") || after.starts_with(" help)");
                    let has = after.starts_with(NAMED);
                    assert_eq!(has, !left_alone, "{call}: …codescout box{after}");
                }
                all.push_str(&named);
            }
        }
        for pointer in [
            "all collections of a box: codescout box --project 'a b' <box>",
            "see: codescout box --project 'a b' check",
            "open one: codescout box --project 'a b' g/<collection>",
            "does not parse: codescout box --project 'a b' g/two check",
            "move it: codescout box --project 'a b' mv dup/dup",
            "(`codescout box --project 'a b' <key> list --ready`)",
            "in the readme at an existing collection, as `codescout box --project 'a b'` lists them",
            "codescout box --project 'a b' g/two edit 2026-11-01-b --unrel",
            "codescout box --project 'a b' g/two edit 2026-11-01-b --rel",
            "usage: codescout box --project 'a b' [<key>] decisions",
            "list them with `codescout box --project 'a b' g/two list --all`",
        ] {
            assert!(all.contains(pointer), "{pointer}\n{all}");
        }
    }

    // mutation: drop `with_project`, leave out the quoting, or read the flag before `lift_project`
    // moved it.
    // docs/boxes/runtime/residuals/2026-12-30-follow-up-edit-command-in-box-add-notes-omits-project-dir.md
    #[tokio::test]
    async fn the_next_command_of_an_add_names_the_project_the_call_was_given() {
        let readme = "---\ntitle: K\nlifetime: ledger\nentry_kinds: [note]\nstatuses: {open: open, done: terminal}\ninitial_status: open\n---\n\nK.\n\n## Entry template\n\n<one line>\n";
        let (_tmp, root) =
            crate::librarian::derived::testkit::opted_in(&[("docs/boxes/k/k/readme.md", readme)]);
        std::fs::create_dir(root.join("a b")).unwrap();
        let above = root.parent().unwrap();
        let name = root.file_name().unwrap().to_str().unwrap();
        let spaced = format!("{name}/a b");
        let fill = "edit <entry> --text body -` replaces the whole body";
        // The directory the call is made in, the `--project` of the flag's own place, the one among the
        // arguments of the verb, and the start of the command of the note.
        let cases = [
            (root.as_path(), None, None, "`codescout box ".to_string()),
            (
                above,
                Some(name),
                None,
                format!("`codescout box --project {name} "),
            ),
            (
                above,
                None,
                Some(name),
                format!("`codescout box --project {name} "),
            ),
            (
                above,
                None,
                Some(spaced.as_str()),
                format!("`codescout box --project '{spaced}' "),
            ),
        ];
        for (n, (cwd, flag, lifted, start)) in cases.into_iter().enumerate() {
            for json in [false, true] {
                // A title that quotes a command is no next step: it stays as it is.
                let title = format!("Case {n} {json} of `codescout box k list`");
                let mut rest = vec!["--title", title.as_str()];
                if let Some(dir) = lifted {
                    rest.extend(["--project", dir]);
                }
                let mut args = args_of(Some("k/k"), Some("add"), &rest, false);
                args.project = flag.map(PathBuf::from);
                args.json = json;
                let (args, _) = moved(args, cwd);
                let out = write_run(&args, cwd, &Session::none()).await.outcome;
                assert_eq!(out.code, 0, "{out:?}");
                let said = match json {
                    true => parse(&out)["notes"].to_string(),
                    false => out.stdout.clone(),
                };
                assert!(said.contains(&format!("{start}k/k {fill}")), "{said}");
                assert_eq!(
                    said.matches("--project").count(),
                    usize::from(cwd == above),
                    "{said}"
                );
            }
        }
    }

    // mutation: rewrite a line that is no note, a command that names a project already or one for the
    // checkout of the target branch; or read only the commands that a backtick opens.
    #[test]
    fn with_project_names_it_in_the_notes_and_the_refusal_and_nowhere_else() {
        let said = |stdout: &str, project: Option<&str>, json| {
            let out = Outcome {
                code: 0,
                stdout: stdout.to_string(),
            };
            write::with_project(out, project.map(Path::new), json).stdout
        };
        let answer = "key of `codescout box k`\nnote: `codescout box k edit e`, `codescout box` or `codescout box --project q k`\n";
        assert_eq!(
            said(answer, Some("p"), false),
            "key of `codescout box k`\nnote: `codescout box --project p k edit e`, `codescout box --project p` or `codescout box --project q k`\n"
        );
        assert_eq!(said(answer, None, false), answer);
        let refusal = "NOT DONE — in no collection: codescout box k list\nclose each (codescout box k close <entry>), then `codescout box k end`\nfinish by hand:\ncodescout box k close e\ncd /t && codescout box k close e\n# codescout box find e names the box there\n";
        let named = "NOT DONE — in no collection: codescout box --project p k list\nclose each (codescout box --project p k close <entry>), then `codescout box --project p k end`\nfinish by hand:\ncodescout box --project p k close e\ncd /t && codescout box k close e\n# codescout box find e names the box there\n";
        assert_eq!(said(refusal, Some("p"), false), named);
        let object =
            |text: &str| json!({"title": refusal, "not_done": text, "hint": text, "notes": [text]});
        let v: Value =
            serde_json::from_str(&said(&object(refusal).to_string(), Some("p"), true)).unwrap();
        assert_eq!(v, object(named));
    }

    /// Two collections in the group `harness/evals` work through the real verbs: `new`, `add`, the
    /// group as a target (`list`), a bare leaf (`show`) and the first segment as a box (`find`), and a
    /// move of a flat collection into a group leaves `find` on the box working.
    #[tokio::test]
    async fn a_nested_collection_works_end_to_end() {
        let (_tmp, root) = crate::librarian::derived::testkit::opted_in(&[]);
        for leaf in ["cm", "recon"] {
            let out = drive(
                &root,
                "new",
                "worklog",
                &[&format!("harness/evals/{leaf}"), "--title", leaf],
            )
            .await;
            assert_eq!(out.code, 0, "new {leaf}: {}", out.stdout);
            assert!(
                root.join(format!("docs/boxes/harness/evals/{leaf}/readme.md"))
                    .is_file(),
                "{}",
                out.stdout
            );
        }
        assert!(
            !root.join("docs/boxes/harness/evals/readme.md").exists(),
            "a group folder holds no readme"
        );
        let out = drive(
            &root,
            "cm",
            "add",
            &["--kind", "friction", "--title", "Zebra crossing note"],
        )
        .await;
        assert_eq!(out.code, 0, "add to cm: {}", out.stdout);
        let out = drive(
            &root,
            "harness/evals/recon",
            "add",
            &["--kind", "friction", "--title", "Giraffe census note"],
        )
        .await;
        assert_eq!(out.code, 0, "add to recon: {}", out.stdout);

        let out = drive(&root, "harness/evals", "list", &[]).await;
        assert_eq!(out.code, 0, "list of the group: {}", out.stdout);
        for want in ["zebra-crossing-note", "giraffe-census-note"] {
            assert!(out.stdout.contains(want), "{want} not in:\n{}", out.stdout);
        }
        for address in ["harness/evals/cm", "harness/evals/recon"] {
            assert!(
                out.stdout.contains(address),
                "{address} not in:\n{}",
                out.stdout
            );
        }

        let entry = out
            .stdout
            .split(|c: char| c.is_whitespace())
            .find(|w| w.ends_with("zebra-crossing-note"))
            .unwrap()
            .rsplit('/')
            .next()
            .unwrap()
            .to_string();
        let out = drive(&root, "cm", "show", &[&entry]).await;
        assert_eq!(out.code, 0, "show by the bare leaf: {}", out.stdout);
        assert!(out.stdout.contains("Zebra crossing note"), "{}", out.stdout);

        let out = drive(&root, "harness", "find", &["giraffe"]).await;
        assert_eq!(out.code, 0, "find on the box: {}", out.stdout);
        assert!(out.stdout.contains("giraffe-census-note"), "{}", out.stdout);
        let out = drive(&root, "harness", "find", &["zebra"]).await;
        assert_eq!(out.code, 0, "find zebra on the box: {}", out.stdout);
        assert!(out.stdout.contains("zebra-crossing-note"), "{}", out.stdout);

        // A flat collection of the box moves into the group; `find` on the box still reads it.
        let out = drive(&root, "new", "worklog", &["harness/old", "--title", "Old"]).await;
        assert_eq!(out.code, 0, "new harness/old: {}", out.stdout);
        let out = drive(
            &root,
            "old",
            "add",
            &["--kind", "friction", "--title", "Okapi sighting note"],
        )
        .await;
        assert_eq!(out.code, 0, "add to old: {}", out.stdout);
        let git = crate::librarian::derived::testkit::git;
        git(&root, &["add", "-A"]);
        git(
            &root,
            &[
                "-c",
                "user.name=T",
                "-c",
                "user.email=t@example.invalid",
                "commit",
                "-qm",
                "the collections",
            ],
        );
        let out = drive(
            &root,
            "mv",
            "harness/old",
            &["harness/evals/old", "--apply"],
        )
        .await;
        assert_eq!(out.code, 0, "mv into the group: {}", out.stdout);
        assert!(root
            .join("docs/boxes/harness/evals/old/readme.md")
            .is_file());
        assert!(!root.join("docs/boxes/harness/old").exists());
        let out = drive(&root, "harness", "find", &["okapi"]).await;
        assert_eq!(out.code, 0, "find after the move: {}", out.stdout);
        assert!(out.stdout.contains("okapi-sighting-note"), "{}", out.stdout);
        assert!(out.stdout.contains("harness/evals/old"), "{}", out.stdout);
    }

    // A `--project` write into another repository: no Stop hook of this session flushes it, so the
    // pending line names the flush to run. A linked worktree of the same repository is flushed by
    // the hook (it flushes every checkout of the cwd's repository) and keeps the plain line.
    // docs/boxes/quality/bugs/2026-12-18-a-project-box-write-says-pending-committed-at-the-end-of-the.md
    #[test]
    fn a_project_write_into_another_repository_names_the_flush_to_run() {
        let git = |dir: &Path, args: &[&str]| {
            let mut cmd = std::process::Command::new("git");
            cmd.current_dir(dir)
                .args(["-c", "user.email=t@t", "-c", "user.name=t"])
                .args(["-c", "commit.gpgsign=false"])
                .args(args);
            for var in crate::util::git_env::GIT_REDIRECTING_ENV {
                cmd.env_remove(var);
            }
            assert!(cmd.status().unwrap().success(), "git {args:?}");
        };
        let here = Repo::new();
        let there = Repo::new();
        let root = there.path();
        let given = Some(Path::new("elsewhere"));
        assert_eq!(
            foreign_project(given, here.path(), root).as_deref(),
            Some(root)
        );
        assert_eq!(
            foreign_project(None, here.path(), root),
            None,
            "no --project"
        );
        assert_eq!(
            foreign_project(given, root, root),
            None,
            "the same checkout"
        );
        git(root, &["commit", "-q", "--allow-empty", "-m", "init"]);
        let linked = tempfile::tempdir().unwrap();
        let wt = linked.path().join("wt");
        git(root, &["worktree", "add", "-q", wt.to_str().unwrap()]);
        assert_eq!(foreign_project(given, &wt, root), None, "a linked worktree");

        let command = format!(
            "codescout box --project {} flush",
            promote::quoted(&root.to_string_lossy())
        );
        let pending = |stdout: String| Outcome { code: 0, stdout };
        let out = with_foreign_pending(
            pending(format!("2026-12-18-a\n{}\n", record::PENDING)),
            Some(root),
            false,
        );
        assert_eq!(
            out.stdout,
            format!(
                "2026-12-18-a\npending: no hook of this turn commits the repository of --project; run {command}\n"
            )
        );
        let out = with_foreign_pending(
            pending("{\"done\":true,\"pending\":true}\n".into()),
            Some(root),
            true,
        );
        let v: Value = serde_json::from_str(out.stdout.trim()).unwrap();
        assert_eq!(v["flush"], serde_json::json!(command), "{v}");
        // Not foreign, or nothing pending: the answer is unchanged.
        let plain = format!("2026-12-18-a\n{}\n", record::PENDING);
        assert_eq!(
            with_foreign_pending(pending(plain.clone()), None, false).stdout,
            plain
        );
        let committed = "{\"done\":true,\"commit\":\"git add\"}\n".to_string();
        assert_eq!(
            with_foreign_pending(pending(committed.clone()), Some(root), true).stdout,
            committed
        );
    }

    /// `box list <collection>` is what an agent types after `git branch list` or `ls <dir>`. The word
    /// after `list` names a collection, so the call lists that collection and says how it read it;
    /// before, the word was ignored and the root ledger came back, with a note at the very end.
    /// docs/boxes/quality/frictions/2026-12-17-box-list-with-the-collection-after-the-verb-prints-an-empty.md
    #[tokio::test]
    async fn list_with_the_collection_after_the_verb_lists_that_collection() {
        let (_tmp, root) = crate::librarian::derived::testkit::opted_in(&[]);
        for leaf in ["cm", "recon"] {
            let out = drive(
                &root,
                "new",
                "worklog",
                &[&format!("harness/evals/{leaf}"), "--title", leaf],
            )
            .await;
            assert_eq!(out.code, 0, "new {leaf}: {}", out.stdout);
        }
        let out = drive(
            &root,
            "cm",
            "add",
            &["--kind", "friction", "--title", "Zebra crossing note"],
        )
        .await;
        assert_eq!(out.code, 0, "add to cm: {}", out.stdout);
        let out = drive(
            &root,
            "recon",
            "add",
            &["--kind", "friction", "--title", "Giraffe census note"],
        )
        .await;
        assert_eq!(out.code, 0, "add to recon: {}", out.stdout);

        for typed in ["harness/evals/recon", "recon"] {
            let out = drive(&root, "list", typed, &[]).await;
            assert_eq!(out.code, 0, "list {typed}: {}", out.stdout);
            assert!(
                out.stdout.contains("giraffe-census-note"),
                "`list {typed}` must list that collection:\n{}",
                out.stdout
            );
            assert!(
                !out.stdout.contains("zebra-crossing-note"),
                "`list {typed}` must not list another collection:\n{}",
                out.stdout
            );
            assert!(
                out.stdout
                    .contains(&format!("read `list {typed}` as `box {typed} list`")),
                "the answer must say how the call was read:\n{}",
                out.stdout
            );
        }
        // A filter after the collection still filters that collection.
        let out = drive(&root, "list", "recon", &["--status", "open"]).await;
        assert!(out.stdout.contains("giraffe-census-note"), "{}", out.stdout);
    }

    /// `box check <collection>` is the same order as `box list <collection>`. The word after `check`
    /// names a collection, so the call checks that collection and says how it read it; before, the word
    /// was ignored and the check of the root ledger came back, named only in its first line. The text
    /// of `check` goes straight to the terminal, so the test reads the `--json` object.
    /// docs/boxes/quality/frictions/2026-12-20-box-check-key-verb-order-codescout-box-check-knowledge-adr.md
    #[tokio::test]
    async fn check_with_the_collection_after_the_verb_checks_that_collection() {
        let (_tmp, root) = crate::librarian::derived::testkit::opted_in(&[]);
        let out = drive(
            &root,
            "new",
            "worklog",
            &["harness/evals/recon", "--title", "r"],
        )
        .await;
        assert_eq!(out.code, 0, "new: {}", out.stdout);
        let object = |out: &Outcome| -> serde_json::Value {
            serde_json::from_str(out.stdout.trim())
                .unwrap_or_else(|e| panic!("not one JSON object ({e}):\n{}", out.stdout))
        };
        let direct = drive(&root, "recon", "check", &["--json"]).await;
        let folder = "(docs/boxes/harness/evals/recon)";
        let scope_of =
            |json: &serde_json::Value| json["scope"].as_str().unwrap_or_default().to_string();
        assert!(
            scope_of(&object(&direct)).contains(folder),
            "{}",
            direct.stdout
        );

        for typed in ["harness/evals/recon", "recon"] {
            let out = drive(&root, "check", typed, &["--json"]).await;
            assert_eq!(out.code, direct.code, "check {typed}: {}", out.stdout);
            let json = object(&out);
            assert!(
                scope_of(&json).contains(folder) && !scope_of(&json).contains("runtime/runtime"),
                "`check {typed}` must check that collection, not the root ledger:\n{}",
                out.stdout
            );
            let read_as = format!("read `check {typed}` as `box {typed} check`");
            assert!(
                json["notes"]
                    .as_array()
                    .is_some_and(|n| n.iter().any(|n| n.as_str() == Some(read_as.as_str()))),
                "the answer must say how the call was read:\n{}",
                out.stdout
            );
        }
    }

    /// `check` reads no flag of its own; only a box's `check.py` reads the words after it. A box with no
    /// script dropped them with no line, so `check --bogus` looked like the check that was asked for;
    /// it now says what it ignored, as `list` does. A call with no extra word gets no such note.
    /// docs/boxes/quality/frictions/2026-12-20-box-check-drops-an-unknown-flag-or-word-silently-where-box.md
    #[tokio::test]
    async fn check_says_which_words_it_ignored_when_the_box_has_no_check_script() {
        let (_tmp, root) = crate::librarian::derived::testkit::opted_in(&[]);
        let out = drive(
            &root,
            "new",
            "worklog",
            &["harness/evals/recon", "--title", "r"],
        )
        .await;
        assert_eq!(out.code, 0, "new: {}", out.stdout);
        let ignored_notes = |out: &Outcome| -> Vec<String> {
            let json: serde_json::Value = serde_json::from_str(out.stdout.trim())
                .unwrap_or_else(|e| panic!("not one JSON object ({e}):\n{}", out.stdout));
            json["notes"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|n| n.as_str())
                .filter(|n| n.starts_with("ignored "))
                .map(str::to_string)
                .collect()
        };

        let plain = drive(&root, "recon", "check", &["--json"]).await;
        assert_eq!(
            ignored_notes(&plain),
            Vec::<String>::new(),
            "{}",
            plain.stdout
        );

        let out = drive(&root, "recon", "check", &["--bogus", "word", "--json"]).await;
        assert_eq!(out.code, plain.code, "{}", out.stdout);
        let notes = ignored_notes(&out);
        assert_eq!(
            notes.len(),
            1,
            "one note names every ignored word:\n{}",
            out.stdout
        );
        assert!(
            notes[0].starts_with("ignored --bogus word: `check` takes no argument"),
            "{}",
            out.stdout
        );
    }

    /// An agent writes the entry after the collection three ways: `show <collection> <entry>`,
    /// `show <collection>/<entry>` and `<collection>/<entry> show`. Each names one collection and one
    /// entry, so each shows that entry and says how it was read; before, each was refused, and the
    /// refusal named a different call (71 of 1,380 `box` commands of one session).
    /// docs/boxes/quality/frictions/2026-12-15-box-show-agents-write-collection-entry-show-show-collection.md
    #[tokio::test]
    async fn show_reads_the_collection_and_entry_forms_an_agent_writes() {
        let (_tmp, root) = crate::librarian::derived::testkit::opted_in(&[]);
        let out = drive(
            &root,
            "new",
            "worklog",
            &["harness/evals/recon", "--title", "r"],
        )
        .await;
        assert_eq!(out.code, 0, "new: {}", out.stdout);
        let out = drive(
            &root,
            "recon",
            "add",
            &["--kind", "friction", "--title", "Giraffe census note"],
        )
        .await;
        assert_eq!(out.code, 0, "add: {}", out.stdout);
        let listed = drive(&root, "recon", "list", &[]).await;
        let entry = listed
            .stdout
            .split(char::is_whitespace)
            .find(|w| w.ends_with("giraffe-census-note"))
            .unwrap_or_else(|| panic!("entry not listed:\n{}", listed.stdout))
            .rsplit('/')
            .next()
            .unwrap()
            .to_string();

        let forms: [(&str, &str, Vec<String>); 3] = [
            ("show", "harness/evals/recon", vec![entry.clone()]),
            ("show", &format!("harness/evals/recon/{entry}"), vec![]),
            (&format!("harness/evals/recon/{entry}"), "show", vec![]),
        ];
        for (key, verb, rest) in forms {
            let rest: Vec<&str> = rest.iter().map(String::as_str).collect();
            let out = drive(&root, key, verb, &rest).await;
            assert_eq!(out.code, 0, "`box {key} {verb} {rest:?}`: {}", out.stdout);
            assert!(
                out.stdout.contains("Giraffe census note"),
                "`box {key} {verb} {rest:?}` must show the entry:\n{}",
                out.stdout
            );
            assert!(
                out.stdout.contains("read `box ") && out.stdout.contains(" show "),
                "the answer must say how the call was read:\n{}",
                out.stdout
            );
        }
        // A word that is no collection and holds no collection prefix stays refused.
        let out = drive(&root, "show", "nowhere/at-all", &[]).await;
        assert_eq!(out.code, 2, "{}", out.stdout);
    }

    // mutation: read the word before the `/` as a collection whatever that collection holds.
    // docs/boxes/runtime/residuals/2026-12-30-two-box-show-address-forms-are-refused-when-the-entry-sits.md
    #[tokio::test]
    async fn a_show_without_a_box_key_finds_a_title_that_holds_a_slash() {
        let (_tmp, root) = box_of_two();
        let boxes = root.join("docs/boxes");
        for collection in ["runtime/runtime", "r/three"] {
            let dir = boxes.join(collection);
            std::fs::create_dir_all(&dir).unwrap();
            std::fs::copy(boxes.join("q/one/readme.md"), dir.join("readme.md")).unwrap();
        }
        let alpha = std::fs::read_to_string(boxes.join("q/one/2026-11-20-alpha.md")).unwrap();
        std::fs::write(
            boxes.join("r/three/2026-11-23-split.md"),
            alpha.replace("Alpha thing", "The two/halves of a q/part"),
        )
        .unwrap();
        // `two` is a collection and `q` a box. The key slot reads the words the same way.
        let found = |out: Outcome, said: &str| {
            let text = &out.stdout;
            assert!(out.code == 0 && text.contains(said), "{text}");
            assert!(
                text.contains("\npath: docs/boxes/r/three/2026-11-23-split.md\n"),
                "{text}"
            );
        };
        for words in ["two/halves", "q/part"] {
            let said = format!("as `box r/three show {words}`");
            found(drive(&root, "show", words, &[]).await, &said);
            found(drive(&root, words, "show", &[]).await, &said);
        }
        // Behind a flag, and when two collections have the words, the ledger looks further.
        let understood = "understood: r/three\n";
        found(
            drive(&root, "show", "--full", &["two/halves"]).await,
            understood,
        );
        let twin = boxes.join("q/one/2026-11-24-twin.md");
        std::fs::write(&twin, alpha.replace("Alpha thing", "Also two/halves")).unwrap();
        let out = drive(&root, "show", "two/halves", &[]).await;
        let both = "fits entries of several collections: q/one, r/three";
        assert!(out.code == 2 && out.stdout.contains(both), "{}", out.stdout);
        // The key slot keeps the address then.
        let out = drive(&root, "two/halves", "show", &[]).await;
        assert!(
            out.stdout.contains("no entry matches \"halves\""),
            "{}",
            out.stdout
        );
        std::fs::remove_file(&twin).unwrap();
        // Controls: an address that holds the entry is read as before, and one that no reading fits
        // is refused by the collection it names.
        let out = drive(&root, "show", "two/beta", &[]).await;
        let note = "note: read `box show two/beta` as `box two show beta`";
        assert!(out.code == 0 && out.stdout.contains(note), "{}", out.stdout);
        let out = drive(&root, "show", "two/nope", &[]).await;
        let list = "two list --all`";
        assert!(out.code == 2 && out.stdout.contains(list), "{}", out.stdout);
        // None of it needs a root ledger.
        std::fs::remove_dir_all(boxes.join("runtime")).unwrap();
        let said = "as `box r/three show two/halves`";
        found(drive(&root, "show", "two/halves", &[]).await, said);
        found(
            drive(&root, "show", "--full", &["two/halves"]).await,
            understood,
        );
        std::fs::write(&twin, alpha.replace("Alpha thing", "Also two/halves")).unwrap();
        let out = drive(&root, "show", "two/halves", &[]).await;
        assert!(out.code == 2 && out.stdout.contains(both), "{}", out.stdout);
    }

    /// A checkout (a `.git` folder is enough) with one collection of the old layout.
    fn old_layout_checkout() -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join(".git")).unwrap();
        let old = dir.path().join("docs/trackers/ledgers/bugs");
        std::fs::create_dir_all(&old).unwrap();
        std::fs::write(old.join("readme.md"), "x\n").unwrap();
        dir
    }

    #[test]
    fn the_old_verb_place_lists_its_files_sorted_and_leaves_bytecode_out() {
        let dir = tempfile::tempdir().unwrap();
        assert!(old_verb_place(dir.path()).is_empty());
        let place = dir.path().join(".codescout/box/scripts");
        std::fs::create_dir_all(place.join("__pycache__")).unwrap();
        std::fs::create_dir_all(place.join("bugs/__pycache__")).unwrap();
        std::fs::write(place.join("__pycache__/a.pyc"), "x").unwrap();
        std::fs::write(place.join("bugs/__pycache__/b.pyc"), "x").unwrap();
        for cache in [".pytest_cache", ".mypy_cache", ".ruff_cache"] {
            std::fs::create_dir_all(place.join("bugs").join(cache)).unwrap();
            std::fs::write(place.join("bugs").join(cache).join(".gitignore"), "*\n").unwrap();
        }
        assert!(old_verb_place(dir.path()).is_empty());
        std::fs::write(place.join("zed.py"), "x").unwrap();
        std::fs::write(place.join("bugs/find.py"), "x").unwrap();
        assert_eq!(
            old_verb_place(dir.path()),
            [
                ".codescout/box/scripts/bugs/find.py",
                ".codescout/box/scripts/zed.py"
            ]
        );
    }

    // Proves the word test and the refusal; the order against `moved` is pinned through the
    // binary by `a_typed_migrate_runs_on_the_old_layout_even_when_a_root_script_takes_the_word`.
    // mutation: refuse `migrate` too, or never refuse another word.
    #[test]
    fn a_typed_migrate_is_not_refused_on_the_old_layout_and_any_other_word_is() {
        let dir = old_layout_checkout();
        let migrate = args_of(Some("migrate"), None, &[], false);
        assert!(runs_on_the_old_layout(&migrate));
        assert!(old_layout_refusal(&migrate, dir.path(), true).is_none());
        let list = args_of(Some("bugs"), Some("list"), &[], false);
        assert!(!runs_on_the_old_layout(&list));
        let out = old_layout_refusal(&list, dir.path(), false).expect("refused");
        assert_eq!(out.code, 2);
        assert_eq!(
            out.stdout.lines().next(),
            Some(format!("NOT DONE — {}", migrate::OLD_LAYOUT).as_str())
        );
    }

    #[test]
    fn the_json_refusal_of_the_old_layout_names_the_line_and_the_folders() {
        let dir = old_layout_checkout();
        let mut args = args_of(Some("bugs"), Some("list"), &[], false);
        args.json = true;
        let out = old_layout_refusal(&args, dir.path(), false).expect("refused");
        assert_eq!(out.code, 2);
        let v: serde_json::Value = serde_json::from_str(&out.stdout).unwrap();
        assert_eq!(v["done"], false);
        assert_eq!(v["not_done"], migrate::OLD_LAYOUT);
        assert_eq!(v["old_layout"], json!(["docs/trackers/ledgers/bugs"]));
    }

    #[test]
    fn the_input_of_a_row_names_the_key_and_the_verb_of_each_core_form() {
        let input = |key, verb, rest: &[&str], help| usage_input(&args_of(key, verb, rest, help));
        let want = |key: Option<&str>, verb: &str, rest: &[&str]| {
            Some(json!({"key": key, "verb": verb, "args": rest}))
        };
        assert_eq!(input(None, None, &[], false), want(None, "open", &[]));
        assert_eq!(
            input(Some("l"), None, &[], false),
            want(Some("l"), "open", &[])
        );
        assert_eq!(input(None, None, &[], true), want(None, "help", &[]));
        assert_eq!(
            input(Some("l"), None, &[], true),
            want(Some("l"), "help", &[])
        );
        assert_eq!(
            input(Some("help"), None, &[], false),
            want(None, "help", &[])
        );
        assert_eq!(
            input(Some("help"), Some("show"), &[], false),
            want(None, "help", &["show"])
        );
        assert_eq!(
            input(Some("l"), Some("help"), &["show"], false),
            want(Some("l"), "help", &["show"])
        );
        assert_eq!(
            input(Some("l"), Some("find"), &["a b", "--all"], false),
            want(Some("l"), "find", &["a b", "--all"])
        );
        // A help request for a core verb is one row, whichever way it was typed: the verb is
        // `help`, the arguments are the verb and what followed it, without the help flag.
        assert_eq!(
            input(Some("l"), Some("show"), &[], true),
            want(Some("l"), "help", &["show"])
        );
        assert_eq!(
            input(Some("l"), Some("show"), &["x", "--help"], false),
            want(Some("l"), "help", &["show", "x"])
        );
        assert_eq!(
            input(Some("l"), Some("show"), &["x", "-h"], false),
            want(Some("l"), "help", &["show", "x"])
        );
        assert_eq!(
            input(Some("l"), Some("help"), &["show"], false),
            want(Some("l"), "help", &["show"])
        );
        assert_eq!(
            input(Some("help"), Some("show"), &["--help"], true),
            want(None, "help", &["show"])
        );
        // A `--json` is the call's, not the verb's: it is never recorded, wherever it stands, so one
        // call is one input.
        assert_eq!(
            input(Some("l"), Some("list"), &["--all", "--json"], false),
            want(Some("l"), "list", &["--all"])
        );
        assert_eq!(
            input(Some("l"), Some("list"), &["--json", "--all"], false),
            want(Some("l"), "list", &["--all"])
        );
        assert_eq!(
            input(Some("l"), Some("help"), &["show", "--json"], false),
            want(Some("l"), "help", &["show"])
        );
        assert_eq!(
            input(Some("l"), Some("show"), &["--json"], true),
            want(Some("l"), "help", &["show"])
        );
        assert_eq!(
            input(Some("help"), Some("show"), &["--json"], false),
            want(None, "help", &["show"])
        );
        // A script verb has a row under its own name, with its arguments as given: a `--help` or a
        // `--json` among them is the script's own. Only the parser's `--help` is a help request.
        assert_eq!(
            input(Some("l"), Some("note"), &["x"], false),
            want(Some("l"), "note", &["x"])
        );
        assert_eq!(
            input(Some("l"), Some("note"), &["x", "--help", "--json"], false),
            want(Some("l"), "note", &["x", "--help", "--json"])
        );
        assert_eq!(
            input(Some("l"), Some("note"), &[], true),
            want(Some("l"), "help", &["note"])
        );
    }

    /// What [`Call::of`] reads from one typed call: the command whose help it asks for, whether it
    /// asks for the help of its verb, whether it wants JSON and how it prints. The dispatch, the
    /// usage row and the answer all read these fields, so this table is the one place a rule of the
    /// shape of a call is pinned. A `--help` or a `--json` among the arguments of a script verb is
    /// the script's own and counts for nothing.
    // mutation: drop the `mv` arm of `help_of`; stop `json` reading a root command's arguments.
    #[test]
    fn the_call_reads_help_json_and_answer_from_one_typed_form() {
        // (key, verb, arguments, parsed --help) => (help_of, asks_for_help, json, answer)
        type Want = (Option<&'static str>, bool, bool, Answer);
        type Row<'a> = (Option<&'a str>, Option<&'a str>, &'a [&'a str], bool, Want);
        let table: &[Row] = &[
            (None, None, &[], false, (None, false, false, Answer::View)),
            (None, None, &[], true, (None, true, false, Answer::Whole)),
            (
                Some("new"),
                None,
                &[],
                true,
                (Some("new"), true, false, Answer::Whole),
            ),
            (
                Some("mv"),
                Some("a"),
                &["-h"],
                false,
                (Some("mv"), false, false, Answer::Whole),
            ),
            (
                Some("migrate"),
                Some("x"),
                &["--help"],
                false,
                (Some("migrate"), false, false, Answer::Whole),
            ),
            (
                Some("decisions"),
                None,
                &["-h"],
                false,
                (Some("decisions"), false, false, Answer::Whole),
            ),
            (
                Some("timeline"),
                Some("-h"),
                &[],
                false,
                (Some("timeline"), false, false, Answer::Whole),
            ),
            (
                Some("changes"),
                None,
                &["--help"],
                false,
                (Some("changes"), false, false, Answer::Whole),
            ),
            (
                Some("relayout"),
                Some("--to"),
                &["dev", "-h"],
                false,
                (Some("relayout"), false, false, Answer::Whole),
            ),
            (
                Some("merge-entry"),
                Some("--help"),
                &[],
                false,
                (Some("merge-entry"), false, false, Answer::Whole),
            ),
            (
                Some("target"),
                None,
                &[],
                true,
                (Some("target"), true, false, Answer::Whole),
            ),
            // A root command's arguments are the binary's own: its `--json` counts.
            (
                Some("mv"),
                Some("a"),
                &["--json"],
                false,
                (None, false, true, Answer::Whole),
            ),
            // A core verb's are too, and a help word among them asks for the help of the verb.
            (
                Some("q"),
                Some("show"),
                &["x", "--help", "--json"],
                false,
                (None, true, true, Answer::Whole),
            ),
            (
                Some("q"),
                Some("check"),
                &[],
                false,
                (None, false, false, Answer::Check),
            ),
            // A script verb's arguments are its own: nothing in them counts.
            (
                Some("q"),
                Some("myscript"),
                &["--help", "--json"],
                false,
                (None, false, false, Answer::Script),
            ),
            // `help` of `new` as the verb of a box is the lookup of a script verb, not `new`'s help.
            (
                Some("q"),
                Some("help"),
                &["new"],
                false,
                (None, false, false, Answer::Whole),
            ),
        ];
        for &(key, verb, rest, help, want) in table {
            let call = Call::of(&args_of(key, verb, rest, help));
            let got = (call.help_of, call.asks_for_help, call.json, call.answer);
            assert_eq!(got, want, "{key:?} {verb:?} {rest:?} help={help}");
        }
    }

    /// The help words are `--help` and `-h`, and every decider of the box command that reads them
    /// reads both, in both places a call carries them: the verb position and the words after it.
    /// [`the_deciders_of_one_call_agree_on_help_and_json_for_every_typed_form`] runs the calls that
    /// need no path of their own; `migrate`, `mv`, `relayout` and `merge-entry` have one, so their rule is asserted here, on
    /// the decider.
    // mutation: drop `-h` from any one decider.
    #[test]
    fn every_decider_reads_both_help_words_in_the_verb_and_among_the_arguments() {
        let call =
            |key: &str, verb: Option<&str>, rest: &[&str]| args_of(Some(key), verb, rest, false);
        // The nine commands of the binary that take no box read one rule: `asks_for_help_of`.
        let of = |key: &str, verb: Option<&str>, rest: &[&str]| {
            asks_for_help_of(&call(key, verb, rest), key)
        };
        for word in ["--help", "-h"] {
            assert!(
                asks_for_help(&call("quality", Some("show"), &[word])),
                "{word}"
            );
            for key in [
                "migrate",
                "mv",
                "relayout",
                "merge-entry",
                "new",
                "decisions",
                "timeline",
                "changes",
                "target",
            ] {
                // After the verb.
                assert!(of(key, Some("x"), &[word]), "{key} {word}");
                assert!(of(key, Some("x"), &["d", word]), "{key} {word}");
                // In the verb position.
                assert!(of(key, Some(word), &[]), "{key} {word}");
            }
        }
        // The control: no help word, no help.
        // The word `help` among the arguments is a word of the call (a search for it, a title),
        // not a request for help: only the verb position of a core call reads it that way.
        for word in ["y", "help"] {
            assert!(
                !asks_for_help(&call("quality", Some("find"), &[word])),
                "{word}"
            );
            for key in [
                "migrate",
                "mv",
                "relayout",
                "merge-entry",
                "new",
                "decisions",
                "timeline",
                "changes",
                "target",
            ] {
                assert!(!of(key, Some("x"), &[word]), "{key} {word}");
            }
        }
        assert!(!asks_for_help(&call("quality", Some("show"), &["x"])));
        for key in [
            "migrate",
            "mv",
            "relayout",
            "merge-entry",
            "new",
            "decisions",
            "timeline",
            "changes",
            "target",
        ] {
            assert!(!of(key, Some("x"), &["y"]), "{key}");
        }
        // Another key is never the command's own help, whatever the words say.
        assert!(!asks_for_help_of(
            &call("quality", Some("x"), &["-h"]),
            "mv"
        ));
    }

    /// The deciders of one call ([`asks_for_help`], [`asks_for_help_of`], [`wants_json`] and
    /// [`usage_input`]) each classify
    /// the same `BoxArgs`. For every form a user can type for help, with `--json` in each place it
    /// can stand, the call must print help exactly when its usage row says `help`, print JSON
    /// exactly when it was asked for JSON, and never record the `--json` in the row.
    #[test]
    fn the_deciders_of_one_call_agree_on_help_and_json_for_every_typed_form() {
        let r = Repo::new();
        let mut bad: Vec<String> = Vec::new();
        // (key, verb, rest, help): the argv shapes the parser can hand over.
        type Form<'a> = (Option<&'a str>, Option<&'a str>, &'a [&'a str], bool);
        let forms: &[Form] = &[
            (None, None, &[], true),
            (Some("help"), None, &[], false),
            (Some("help"), Some("show"), &[], false),
            (Some("quality"), None, &[], true),
            (Some("quality"), Some("show"), &[], true),
            (Some("quality"), Some("show"), &["x", "--help"], false),
            (Some("quality"), Some("show"), &["x", "-h"], false),
            (Some("quality"), Some("help"), &["show"], false),
            (Some("new"), None, &[], true),
            (Some("new"), Some("--help"), &[], false),
            (Some("new"), Some("worklog"), &["-h"], false),
            (Some("mv"), None, &[], true),
            (Some("mv"), Some("--help"), &[], false),
            (Some("relayout"), None, &[], true),
            (Some("relayout"), Some("--help"), &[], false),
            (Some("relayout"), Some("-h"), &[], false),
            (Some("merge-entry"), None, &[], true),
            (Some("merge-entry"), Some("--help"), &[], false),
            (Some("merge-entry"), Some("-h"), &[], false),
            (Some("migrate"), Some("-h"), &[], false),
            (Some("migrate"), None, &[], true),
            (Some("decisions"), None, &[], true),
            (Some("decisions"), Some("--help"), &[], false),
            (Some("timeline"), Some("-h"), &[], false),
            (Some("timeline"), None, &["--help"], false),
            (Some("changes"), None, &[], false),
            (Some("changes"), None, &[], true),
            (Some("changes"), Some("--help"), &[], false),
            (Some("changes"), Some("-h"), &[], false),
            (Some("changes"), Some("--since"), &["2026-12-01"], false),
            (
                Some("changes"),
                Some("--since"),
                &["2026-12-01", "--help"],
                false,
            ),
            // The help word after the verb, for every command that has its own rule for it.
            (Some("mv"), Some("a"), &["-h"], false),
            (Some("mv"), Some("a"), &["--help"], false),
            (Some("relayout"), Some("--to"), &["dev", "-h"], false),
            (Some("relayout"), Some("--apply"), &["--help"], false),
            (Some("merge-entry"), Some("a"), &["b", "c", "-h"], false),
            (Some("merge-entry"), Some("a"), &["b", "c", "--help"], false),
            (Some("migrate"), Some("x"), &["--help"], false),
            (Some("migrate"), Some("x"), &["-h"], false),
            (Some("decisions"), None, &["-h"], false),
            (Some("decisions"), Some("x"), &["--help"], false),
            (Some("timeline"), None, &["-h"], false),
            (Some("timeline"), Some("x"), &["-h"], false),
            (Some("changes"), None, &["--help"], false),
            (Some("changes"), None, &["-h"], false),
            (Some("new"), None, &["-h"], false),
            (Some("new"), Some("worklog"), &["--help"], false),
        ];
        for &(key, verb, rest, help) in forms {
            for json_at in [None, Some(0usize), Some(usize::MAX)] {
                let mut rest: Vec<&str> = rest.to_vec();
                let mut json = false;
                match json_at {
                    None => {}
                    Some(0) => json = true,
                    // Without a verb the parser has no argument list to leave a `--json` in.
                    Some(_) if verb.is_none() => continue,
                    Some(_) => rest.push("--json"),
                }
                let args = BoxArgs {
                    key: key.map(str::to_string),
                    verb: verb.map(str::to_string),
                    args: rest.iter().map(|s| s.to_string()).collect(),
                    project: Some(r.path().to_path_buf()),
                    json,
                    help,
                    root_form: false,
                };
                let label = format!("{key:?} {verb:?} {rest:?} help={help} json={json}");
                let out = evaluate(&args, r.path(), today(), Err("no binary in a unit test"));
                let row = usage_input(&args).unwrap_or_else(|| panic!("a row for {label}"));
                let row_args = row["args"].as_array().unwrap();
                let head: String = out.stdout.chars().take(60).collect();
                if row_args.iter().any(|a| a == "--json") {
                    bad.push(format!("the row records a --json: {label}: {row}"));
                }
                let json_out = serde_json::from_str::<Value>(&out.stdout).is_ok();
                let asked_json = json || rest.contains(&"--json");
                if json_out != asked_json {
                    bad.push(format!(
                        "JSON output {json_out} vs asked {asked_json}: {label}: {head:?}"
                    ));
                }
                let printed_help = if json_out {
                    parse(&out).get("help").is_some()
                } else {
                    // `box --help` alone is the parser's own help.
                    ["codescout box", "Usage: box", "box core:"]
                        .iter()
                        .any(|p| out.stdout.starts_with(p))
                };
                if printed_help != (row["verb"] == "help") {
                    bad.push(format!(
                        "help printed {printed_help} vs row {row}: {label}: {head:?}"
                    ));
                }
            }
        }
        assert!(bad.is_empty(), "the deciders disagree:\n{}", bad.join("\n"));
    }

    #[test]
    fn a_very_long_argument_is_cut_in_the_input_of_a_row() {
        let long = "x".repeat(5000);
        let input = usage_input(&args_of(Some("l"), Some("find"), &[&long], false)).unwrap();
        let kept = input["args"][0].as_str().unwrap();
        assert_eq!(
            kept.chars().count(),
            1001,
            "1,000 characters and the ellipsis"
        );
    }

    #[test]
    fn the_reason_of_a_refusal_is_its_line_and_never_the_card() {
        assert_eq!(refusal_reason("NOT DONE — no entry\n"), "no entry");
        assert_eq!(refusal_reason("NOT SHOWN — no box\n"), "no box");
        assert_eq!(
            refusal_reason("{\"done\":false,\"not_done\":\"no entry\"}\n"),
            "no entry"
        );
        assert_eq!(
            refusal_reason("{\"shown\":false,\"not_shown\":\"no box\"}\n"),
            "no box"
        );
        // Shown output has no reason.
        assert_eq!(refusal_reason("a view\n"), "");
        assert_eq!(refusal_reason("{\"shown\":true}\n"), "");
        assert_eq!(refusal_reason(""), "");
    }

    // A refusal on the first call of a session leads: the card is 20 lines, and an agent that reads
    // the top of the answer must meet the reason first. The card follows, so the call still teaches.
    // mutation: `with_core` puts the card in front of a refusal again.
    #[test]
    fn a_refusal_on_the_first_call_comes_before_the_card() {
        for line in ["NOT DONE — no entry\n", "NOT SHOWN — no box\n"] {
            let out = Outcome {
                stdout: line.to_string(),
                code: 2,
            };
            let done = with_core(out, Answer::Whole, true, false);
            assert!(done.stdout.starts_with(line), "{:?}", done.stdout);
            assert!(
                done.stdout.ends_with(&format!("{}\n", core::CARD)),
                "{:?}",
                done.stdout
            );
        }
        // An answer that is no refusal keeps the card first, and so does a later call (no card).
        let ok = Outcome {
            stdout: "done\n".to_string(),
            code: 0,
        };
        let done = with_core(ok, Answer::Whole, true, false);
        assert!(done.stdout.starts_with(core::CARD), "{:?}", done.stdout);
        let refused = Outcome {
            stdout: "NOT DONE — no entry\n".to_string(),
            code: 2,
        };
        let done = with_core(refused, Answer::Whole, false, false);
        assert_eq!(done.stdout, "NOT DONE — no entry\n");
    }

    #[test]
    fn the_evaluation_hands_back_the_root_and_the_reason_without_the_card() {
        let r = Repo::new();
        r.ledger("l");
        let args = args_of(Some("l"), Some("show"), &[], false);
        // A session with no ledger directory never gets the card, so the card is made by a
        // session with a ledger of its own.
        let dir = tempfile::tempdir().unwrap();
        let session = Session::new(Some("s-eval".into()), Some(dir.path().to_path_buf()));
        let done = evaluate_run(&args, r.path(), today(), Err("none"), &session);
        // The refusal leads and the card follows it.
        assert!(
            done.outcome.stdout.starts_with("NOT DONE"),
            "{:?}",
            done.outcome
        );
        assert!(
            done.outcome.stdout.ends_with(&format!("{}\n", core::CARD)),
            "{:?}",
            done.outcome
        );
        assert_eq!(done.outcome.code, 2);
        assert!(!done.reason.is_empty() && !done.reason.contains(core::CARD));
        assert_eq!(
            done.root.as_deref().map(|p| p.canonicalize().unwrap()),
            Some(r.path().canonicalize().unwrap())
        );
        let outside = tempfile::tempdir().unwrap();
        let done = evaluate_run(
            &args,
            outside.path(),
            today(),
            Err("none"),
            &Session::none(),
        );
        assert_eq!(done.root, None);
        assert!(
            done.reason.contains("not inside a git repository"),
            "{}",
            done.reason
        );
    }

    #[test]
    fn check_is_dispatched_to_the_check_command_and_a_missing_box_is_not_shown() {
        let r = Repo::new();
        r.ledger("l");
        let args = |key: &str| BoxArgs {
            key: Some(key.into()),
            verb: Some("check".into()),
            args: Vec::new(),
            project: Some(r.path().to_path_buf()),
            json: true,
            help: false,
            root_form: false,
        };
        // No `check.py`, so no binary is needed: the report is the whole result.
        let out = evaluate(
            &args("l"),
            r.path(),
            today(),
            Err("no binary in a unit test"),
        );
        assert_eq!(out.code, 0, "{out:?}");
        let v = parse(&out);
        assert_eq!(v["shown"], true);
        assert_eq!(v["box_check"]["ran"], false);
        assert!(
            !r.path().join(".codescout/box/state").exists(),
            "nothing ran"
        );

        let out = evaluate(&args("nope"), r.path(), today(), Err("none"));
        assert_eq!(out.code, 2, "{out:?}");
        assert_eq!(parse(&out)["shown"], false, "{out:?}");
    }

    #[test]
    fn a_verb_that_cannot_start_is_not_done_and_not_not_shown() {
        let r = Repo::new();
        r.ledger("l");
        r.write("docs/boxes/l/l/scripts/file.py", "\"\"\"F.\"\"\"\n");
        let args = BoxArgs {
            key: Some("l".into()),
            verb: Some("file".into()),
            args: Vec::new(),
            project: Some(r.path().to_path_buf()),
            json: false,
            help: false,
            root_form: false,
        };
        let out = evaluate(
            &args,
            r.path(),
            today(),
            Ok(Path::new("/nonexistent/codescout")),
        );
        assert_eq!(out.code, 2, "{out:?}");
        assert!(out.stdout.starts_with("NOT DONE — "), "{out:?}");
        assert!(out.stdout.contains("/nonexistent/codescout"), "{out:?}");
    }

    #[test]
    fn opening_a_box_lists_a_verb_and_forgets_it_when_deleted() {
        let r = Repo::new();
        r.ledger("l");
        let readme_before =
            std::fs::read_to_string(r.path().join("docs/boxes/l/l/readme.md")).unwrap();
        r.write(
            "docs/boxes/l/l/scripts/file.py",
            "\"\"\"File one finding.\n\nMore.\"\"\"\nimport os\n",
        );
        let out = r.run(Some("l"), false);
        assert_eq!(out.code, 0, "{out:?}");
        assert!(out.stdout.contains("The readme body."), "{out:?}");
        assert!(
            !out.stdout.contains("entry_kinds"),
            "no frontmatter: {out:?}"
        );
        assert!(out.stdout.contains("hot view: l "), "{out:?}");
        assert!(
            out.stdout
                .contains("own verbs:\n- file: File one finding.\n"),
            "{out:?}"
        );

        std::fs::remove_file(r.path().join("docs/boxes/l/l/scripts/file.py")).unwrap();
        let out = r.run(Some("l"), false);
        assert_eq!(out.code, 0, "{out:?}");
        assert!(out.stdout.contains("own verbs: none\n"), "{out:?}");
        assert!(!out.stdout.contains("- file:"), "{out:?}");
        let readme_after =
            std::fs::read_to_string(r.path().join("docs/boxes/l/l/readme.md")).unwrap();
        assert_eq!(readme_before, readme_after, "the readme was not edited");
    }

    #[test]
    fn a_verb_without_a_docstring_has_an_empty_description() {
        let r = Repo::new();
        r.ledger("l");
        r.write("docs/boxes/l/l/scripts/bare.py", "print('x')\n");
        let out = r.run(Some("l"), false);
        assert!(out.stdout.contains("own verbs:\n- bare:\n"), "{out:?}");
    }

    #[test]
    fn an_unknown_box_exits_2_not_shown() {
        let r = Repo::new();
        r.ledger("l");
        let out = r.run(Some("nope"), false);
        assert_eq!(out.code, 2, "{out:?}");
        assert!(out.stdout.starts_with("NOT SHOWN — "), "{out:?}");
        assert!(out.stdout.contains("nope"), "{out:?}");
        assert_eq!(out.stdout.lines().count(), 1, "one line: {out:?}");
    }

    // mutation: send a root verb to the box lookup (NOT SHOWN); look the root script up before the
    // box; record a root verb under its first argument.
    #[test]
    fn a_root_verb_runs_through_box_and_a_box_key_wins_over_a_root_verb_of_its_name() {
        let r = Repo::new();
        r.ledger("l");
        r.write("docs/boxes/scripts/top.py", "\"\"\"Top.\"\"\"\n");
        r.write(
            "docs/boxes/scripts/l.py",
            "\"\"\"Same name as the box.\"\"\"\n",
        );
        let args = |key: &str, verb: Option<&str>| BoxArgs {
            key: Some(key.into()),
            verb: verb.map(Into::into),
            args: Vec::new(),
            project: Some(r.path().to_path_buf()),
            json: false,
            help: false,
            root_form: false,
        };
        let gone = Ok(Path::new("/nonexistent/codescout"));
        // The run reached the start of the script, which fails here: NOT DONE, not NOT SHOWN.
        for verb in [Some("{}"), None] {
            let out = evaluate(&args("top", verb), r.path(), today(), gone);
            assert_eq!(out.code, 2, "{out:?}");
            assert!(out.stdout.starts_with("NOT DONE — "), "{out:?}");
            assert!(out.stdout.contains("/nonexistent/codescout"), "{out:?}");
        }
        // A box of the same name stays the box: its view, not a run of `l.py`.
        let out = evaluate(&args("l", None), r.path(), today(), gone);
        assert_eq!(out.code, 0, "{out:?}");
        assert!(!out.stdout.contains("NOT "), "{out:?}");
        // A name that is neither stays a missing box.
        let out = evaluate(&args("nope", None), r.path(), today(), gone);
        assert_eq!(out.code, 2, "{out:?}");
        assert!(out.stdout.starts_with("NOT SHOWN — "), "{out:?}");
    }

    #[test]
    fn a_scratch_call_carries_the_scratchpad_tag_and_no_other_call_does() {
        let scratch = usage_input(&args_of(
            Some("scratch"),
            Some("add"),
            &["--title", "T"],
            false,
        ))
        .unwrap();
        assert_eq!(scratch["tag"], "scratchpad", "{scratch}");
        assert_eq!(scratch["key"], "scratch", "{scratch}");
        let open = usage_input(&args_of(Some("scratch"), None, &[], false)).unwrap();
        assert_eq!(open["tag"], "scratchpad", "{open}");
        for (key, verb) in [
            (Some("k"), Some("add")),
            (None, None),
            (Some("l"), Some("list")),
        ] {
            let other = usage_input(&args_of(key, verb, &[], false)).unwrap();
            assert!(other.get("tag").is_none(), "{other}");
        }
    }

    #[test]
    fn the_row_of_a_root_verb_run_has_a_null_key_and_the_verb_name() {
        let input = usage_input(&args_of(None, Some("top"), &["{}", "--x"], false));
        assert_eq!(
            input,
            Some(json!({"key": null, "verb": "top", "args": ["{}", "--x"]}))
        );
    }

    // mutation: let the open view take any key with a `/`, or refuse an address.
    #[test]
    fn a_key_that_is_no_target_exits_2_not_shown_and_an_address_opens() {
        let r = Repo::new();
        r.ledger("l");
        let out = r.run(Some("l/../x"), false);
        assert_eq!(out.code, 2, "{out:?}");
        assert!(out.stdout.starts_with("NOT SHOWN — "), "{out:?}");
        assert!(out.stdout.contains("plain name"), "{out:?}");
        assert_eq!(out.stdout.lines().count(), 1, "one line: {out:?}");
        let out = r.run(Some("l/l"), false);
        assert_eq!(out.code, 0, "{out:?}");
        assert!(!out.stdout.contains("NOT "), "{out:?}");
    }

    #[test]
    fn a_collection_with_verbs_has_no_collection_invalid_finding() {
        let r = Repo::new();
        r.ledger("l");
        r.entry("l", "one");
        r.write("docs/boxes/l/l/scripts/file.py", "\"\"\"File.\"\"\"\n");
        r.write(".codescout/box/state/l/l/seen.json", "{}\n");
        let hot = crate::cli::hot_view::evaluate(
            &crate::cli::hot_view::HotViewArgs {
                collection: "l".into(),
                project: Some(r.path().to_path_buf()),
                json: false,
            },
            r.path(),
            today(),
        );
        assert_eq!(hot.code, 0, "{hot:?}");
        assert!(!hot.stdout.contains("problems found"), "{hot:?}");
        let out = r.run(Some("l"), false);
        assert!(!out.stdout.contains("problems found"), "{out:?}");
        assert!(out.stdout.contains("- [[one]]"), "{out:?}");
    }

    #[test]
    fn the_root_names_a_state_folder_whose_box_is_gone() {
        let r = Repo::new();
        r.ledger("l");
        r.write(".codescout/box/state/lost/s.json", "{}\n");
        r.write(".codescout/box/state/l/l/s.json", "{}\n");
        r.write("docs/boxes/l/l/scripts/file.py", "\"\"\"File.\"\"\"\n");
        let out = r.run(None, false);
        assert_eq!(out.code, 0, "{out:?}");
        assert!(out.stdout.contains(".codescout/box/state/lost"), "{out:?}");
        assert!(
            !out.stdout.contains("box missing: .codescout/box/state/l/l")
                && !out.stdout.contains("box missing: docs/boxes"),
            "a live box is not named: {out:?}"
        );
    }

    #[test]
    fn the_root_prints_the_index_the_state_lines_and_the_collections() {
        let r = Repo::new();
        r.write(".codescout/harness.md", "# Harness\nIndex text.\n");
        r.ledger("l");
        r.entry("l", "one");
        r.write("docs/boxes/scripts/top.py", "\"\"\"Top verb.\"\"\"\n");
        r.write(".codescout/memories/a.md", "x");
        r.write(".codescout/memories/research/b.md", "x");
        r.write(".codescout/memories/a.anchors.toml", "x");
        let out = r.run(None, false);
        assert_eq!(out.code, 0, "{out:?}");
        let t = &out.stdout;
        assert!(
            t.starts_with(&format!(
                "{}Index text.\n(the rest: .codescout/harness.md)\n",
                core::core_line()
            )),
            "{out:?}"
        );
        let repository = crate::librarian::identity::repo_name::suggest(r.path());
        for needle in [
            format!("repository: {repository};"),
            format!("codescout: {};", env!("CARGO_PKG_VERSION")),
            format!("os: {} {};", std::env::consts::OS, std::env::consts::ARCH),
            "dirty paths: 2;".to_string(),
            "python environment: unknown (no binary in a unit test);".to_string(),
            "\n  l (ledger) 1 hot  The readme body.\n".to_string(),
            "root scripts: top\n".to_string(),
            "memory topics: 2\n".to_string(),
        ] {
            assert!(t.contains(&needle), "missing {needle:?}: {out:?}");
        }
    }

    /// A linked worktree's folder name is not the repository's name: the name is the main
    /// checkout's `repo.toml`.
    #[test]
    fn a_linked_worktree_reports_the_repositorys_name_not_its_folder() {
        let tmp = tempfile::tempdir().unwrap();
        let main = tmp.path().join("main-folder");
        let wt = tmp.path().join("wt-folder");
        let admin = main.join(".git/worktrees/wt-folder");
        std::fs::create_dir_all(&admin).unwrap();
        std::fs::create_dir_all(&wt).unwrap();
        std::fs::write(wt.join(".git"), format!("gitdir: {}\n", admin.display())).unwrap();
        crate::librarian::identity::repo_name::write(
            &main,
            &crate::librarian::identity::repo_name::RepoName::parse("the-real-name").unwrap(),
        )
        .unwrap();
        let args = BoxArgs {
            key: None,
            verb: None,
            args: Vec::new(),
            project: Some(wt.clone()),
            json: false,
            help: false,
            root_form: false,
        };
        let out = evaluate(&args, &wt, today(), Err("-"));
        assert_eq!(out.code, 0, "{out:?}");
        assert!(out.stdout.contains("repository: the-real-name;"), "{out:?}");
        assert!(!out.stdout.contains("wt-folder"), "{out:?}");
    }

    #[test]
    fn a_missing_index_is_one_line() {
        let r = Repo::new();
        let out = r.run(None, false);
        assert_eq!(out.code, 0, "{out:?}");
        assert!(
            out.stdout.starts_with(&format!(
                "{}The root index .codescout/harness.md is missing.\n",
                core::core_line()
            )),
            "{out:?}"
        );
        assert!(out.stdout.contains("root scripts: none\n"), "{out:?}");
    }

    #[test]
    fn json_shapes() {
        let r = Repo::new();
        r.ledger("l");
        r.write("docs/boxes/l/l/scripts/file.py", "\"\"\"File.\"\"\"\n");
        let root = parse(&r.run(None, true));
        assert_eq!(root["shown"], true, "{root}");
        assert_eq!(root["collections"][0]["key"], "l", "{root}");
        assert_eq!(root["core"][13], "show", "{root}");
        assert!(root["core_card"].is_null(), "{root}");
        let key = parse(&r.run(Some("l"), true));
        assert_eq!(key["shown"], true, "{key}");
        assert_eq!(key["verbs"][0]["name"], "file", "{key}");
        assert_eq!(key["core"][0], "add", "{key}");
        assert!(key["core_card"].is_null(), "{key}");
        assert!(key["readme"].is_string(), "{key}");
        assert_eq!(key["verbs"][0]["description"], "File.", "{key}");
        assert_eq!(key["hot_view"]["shown"], true, "{key}");
        let bad = r.run(Some("nope"), true);
        assert_eq!(bad.code, 2, "{bad:?}");
        let bad = parse(&bad);
        assert_eq!(bad["shown"], false, "{bad}");
        assert!(bad["not_shown"].as_str().unwrap().contains("nope"), "{bad}");
    }

    #[test]
    fn running_a_verb_without_a_binary_is_not_done() {
        let r = Repo::new();
        r.ledger("l");
        let args = BoxArgs {
            key: Some("l".into()),
            verb: Some("file".into()),
            args: vec!["--x".into()],
            project: Some(r.path().to_path_buf()),
            json: false,
            help: false,
            root_form: false,
        };
        let out = evaluate(&args, r.path(), today(), Err("-"));
        assert_eq!(out.code, 2, "{out:?}");
        assert_eq!(out.stdout, "NOT DONE — no codescout binary: -\n");
    }

    /// `codescout box [key [verb [rest…]]]` with no binary, as a unit test has none.
    pub(crate) fn call(
        r: &Repo,
        key: Option<&str>,
        verb: Option<&str>,
        rest: &[&str],
        help: bool,
        json: bool,
    ) -> Outcome {
        let args = BoxArgs {
            key: key.map(str::to_string),
            verb: verb.map(str::to_string),
            args: rest.iter().map(|s| s.to_string()).collect(),
            project: None,
            json,
            help,
            root_form: false,
        };
        evaluate(&args, r.path(), today(), Err("no binary in a unit test"))
    }

    /// A session with `id` whose ledgers live in `hints`.
    fn session(id: &str, hints: &Path) -> Session {
        Session {
            id: Some(id.to_string()),
            hints_dir: Some(hints.to_path_buf()),
        }
    }

    /// [`call`] in `session`.
    fn call_in(
        r: &Repo,
        session: &Session,
        key: Option<&str>,
        verb: Option<&str>,
        rest: &[&str],
        json: bool,
    ) -> Outcome {
        let args = BoxArgs {
            key: key.map(str::to_string),
            verb: verb.map(str::to_string),
            args: rest.iter().map(|s| s.to_string()).collect(),
            project: None,
            json,
            help: false,
            root_form: false,
        };
        evaluate_in(
            &args,
            r.path(),
            today(),
            Err("no binary in a unit test"),
            session,
        )
    }

    const CORE_LINE: &str =
        "core: add check close decisions edit end find graph help list now promote reaffirm show supersede timeline (codescout box help)\n";

    fn card_first_line() -> &'static str {
        core::CARD.lines().next().unwrap()
    }

    #[test]
    fn the_first_box_call_of_a_session_prints_the_card_and_the_second_prints_the_core_line() {
        let r = Repo::new();
        r.ledger("l");
        let hints = tempfile::tempdir().unwrap();
        let s = session("sess-a", hints.path());
        let first = call_in(&r, &s, Some("l"), None, &[], false);
        assert_eq!(first.code, 0, "{first:?}");
        assert!(
            first.stdout.starts_with(&format!("{}\n", core::CARD)),
            "{first:?}"
        );
        assert!(!first.stdout.contains(CORE_LINE), "{first:?}");
        assert!(
            hints.path().join("box-sess-a.json").is_file(),
            "the session's box ledger is a file of its own"
        );
        // A subagent shares its parent's session id: it gets the line, not the card.
        let second = call_in(&r, &s, Some("l"), None, &[], false);
        assert_eq!(second.code, 0, "{second:?}");
        assert!(second.stdout.starts_with(CORE_LINE), "{second:?}");
        assert!(!second.stdout.contains(card_first_line()), "{second:?}");
    }

    #[test]
    fn box_key_full_prints_the_readme_again_and_the_second_plain_open_does_not() {
        let r = Repo::new();
        r.ledger("l");
        let hints = tempfile::tempdir().unwrap();
        let s = session("sess-r", hints.path());
        let first = call_in(&r, &s, Some("l"), None, &[], false);
        assert!(first.stdout.contains("The readme body."), "{first:?}");
        let second = call_in(&r, &s, Some("l"), None, &[], false);
        assert!(!second.stdout.contains("The readme body."), "{second:?}");
        assert!(
            second.stdout.contains("codescout box l --full."),
            "{second:?}"
        );
        let full = call_in(&r, &s, Some("l"), Some("--full"), &[], false);
        assert_eq!(full.code, 0, "{full:?}");
        assert!(full.stdout.contains("The readme body."), "{full:?}");
        assert!(!full.stdout.contains("readme printed earlier"), "{full:?}");
    }

    #[test]
    fn another_session_gets_the_card_again() {
        let r = Repo::new();
        r.ledger("l");
        let hints = tempfile::tempdir().unwrap();
        for id in ["sess-a", "sess-b"] {
            let out = call_in(&r, &session(id, hints.path()), Some("l"), None, &[], false);
            assert!(
                out.stdout.starts_with(&format!("{}\n", core::CARD)),
                "{id}: {out:?}"
            );
        }
    }

    #[test]
    fn no_session_id_never_prints_the_card_and_always_prints_the_core_line() {
        let r = Repo::new();
        r.ledger("l");
        let hints = tempfile::tempdir().unwrap();
        let s = Session {
            id: None,
            hints_dir: Some(hints.path().to_path_buf()),
        };
        for _ in 0..2 {
            let open = call_in(&r, &s, Some("l"), None, &[], false);
            assert!(open.stdout.starts_with(CORE_LINE), "{open:?}");
            assert!(!open.stdout.contains(card_first_line()), "{open:?}");
            let list = call_in(&r, &s, Some("l"), Some("list"), &[], false);
            assert!(!list.stdout.contains(card_first_line()), "{list:?}");
        }
        assert_eq!(
            std::fs::read_dir(hints.path()).unwrap().count(),
            0,
            "no ledger is written without a session"
        );
        assert_eq!(Session::new(Some(String::new()), None).id, None);
    }

    #[test]
    fn the_card_of_a_session_is_spent_by_a_verb_run_as_well_as_by_an_open() {
        let r = Repo::new();
        r.ledger("l");
        let hints = tempfile::tempdir().unwrap();
        let s = session("sess-a", hints.path());
        let list = call_in(&r, &s, Some("l"), Some("list"), &[], false);
        assert_eq!(list.code, 0, "{list:?}");
        assert_eq!(
            list.stdout,
            format!(
                "{}\n0 live of 0 entries; 0 terminal and 0 archived are not shown (--all)\n",
                core::CARD
            )
        );
        let open = call_in(&r, &s, Some("l"), None, &[], false);
        assert!(open.stdout.starts_with(CORE_LINE), "{open:?}");
        assert!(!open.stdout.contains(card_first_line()), "{open:?}");
    }

    #[test]
    fn a_core_verb_after_the_card_is_spent_prints_no_line_before_its_answer() {
        let r = Repo::new();
        r.ledger("l");
        let hints = tempfile::tempdir().unwrap();
        let s = session("sess-a", hints.path());
        call_in(&r, &s, Some("l"), None, &[], false);
        let list = call_in(&r, &s, Some("l"), Some("list"), &[], false);
        assert_eq!(
            list.stdout,
            "0 live of 0 entries; 0 terminal and 0 archived are not shown (--all)\n"
        );
    }

    #[test]
    fn help_as_the_first_call_prints_the_card_once() {
        let r = Repo::new();
        r.ledger("l");
        let hints = tempfile::tempdir().unwrap();
        let s = session("sess-a", hints.path());
        let out = call_in(&r, &s, Some("l"), Some("help"), &[], false);
        assert_eq!(out.stdout, core::CARD);
    }

    #[test]
    fn a_json_flag_among_the_arguments_of_a_core_verb_puts_the_card_in_the_object() {
        let r = Repo::new();
        r.ledger("l");
        let hints = tempfile::tempdir().unwrap();
        let s = session("sess-a", hints.path());
        let out = call_in(&r, &s, Some("l"), Some("list"), &["--all", "--json"], false);
        assert_eq!(out.code, 0, "{out:?}");
        // The whole stdout is one object: no card text before it.
        let v = parse(&out);
        assert_eq!(v["core_card"], core::CARD, "{v}");
        assert_eq!(v["shown"], true, "{v}");
        assert_eq!(v["entries"], json!([]), "{v}");
        let again = parse(&call_in(
            &r,
            &s,
            Some("l"),
            Some("list"),
            &["--json"],
            false,
        ));
        assert!(again.get("core_card").is_none(), "{again}");
    }

    #[test]
    fn a_json_flag_after_the_verb_of_help_gives_json_help() {
        let r = Repo::new();
        r.ledger("l");
        for rest in [&["list", "--json"][..], &["--json"][..]] {
            let out = call(&r, Some("l"), Some("help"), rest, false, false);
            assert_eq!(out.code, 0, "{rest:?}: {out:?}");
            let v = parse(&out);
            assert_eq!(v["shown"], true, "{rest:?}: {v}");
            let help = v["help"].as_str().unwrap();
            if rest.len() == 2 {
                assert!(help.contains("codescout box <key> list"), "{help}");
            } else {
                assert_eq!(help, core::CARD);
            }
        }
    }

    #[test]
    fn a_refusal_of_a_core_verb_under_a_json_argument_is_json() {
        let r = Repo::new();
        r.ledger("l");
        // The help of an unknown verb is an answer, and under `--json` it is one object.
        let out = call(
            &r,
            Some("l"),
            Some("help"),
            &["nope", "--json"],
            false,
            false,
        );
        assert_eq!(out.code, 0, "{out:?}");
        let v = parse(&out);
        assert_eq!(v["shown"], true, "{out:?}");
        assert!(
            v["help"].as_str().unwrap().contains("no verb \"nope\""),
            "{v}"
        );
        // A core verb that is refused is JSON too: a write asked of `evaluate`.
        let out = call(&r, Some("l"), Some("add"), &["--json"], false, false);
        assert_eq!(out.code, 2, "{out:?}");
        assert_eq!(parse(&out)["done"], false, "{out:?}");
    }

    #[test]
    fn a_script_verb_under_json_gets_no_card_key() {
        let r = Repo::new();
        r.ledger("l");
        r.write("docs/boxes/l/l/scripts/file.py", "\"\"\"F.\"\"\"\n");
        let hints = tempfile::tempdir().unwrap();
        let s = session("sess-a", hints.path());
        let out = call_in(&r, &s, Some("l"), Some("file"), &[], true);
        assert_eq!(out.code, 2, "{out:?}");
        let v = parse(&out);
        assert!(v.get("core_card").is_none(), "{v}");
    }

    #[test]
    fn the_open_view_puts_the_schema_and_the_verbs_before_the_hot_view_and_the_readme_last() {
        let r = Repo::new();
        r.ledger("l");
        r.write("docs/boxes/l/l/scripts/file.py", "\"\"\"File.\"\"\"\n");
        let out = r.run(Some("l"), false);
        assert_eq!(out.code, 0, "{out:?}");
        let t = &out.stdout;
        assert!(t.starts_with(CORE_LINE), "{t}");
        let at = |needle: &str| {
            t.find(needle)
                .unwrap_or_else(|| panic!("no {needle:?}: {t}"))
        };
        let order = [
            at("\nl (ledger): L\n"),
            at("\nkinds: f\n"),
            at("\nstatuses: fixed (terminal), open (open); a new entry starts as open\n"),
            at("\nown verbs:\n- file: File.\n"),
            at("\nhot view: l "),
            at("\nThe readme body."),
        ];
        assert!(order.windows(2).all(|w| w[0] < w[1]), "{order:?}: {t}");
        assert!(
            !t.contains("\nfields:"),
            "no fields line without fields: {t}"
        );
        assert!(!t.contains("shadowed"), "{t}");
        assert!(t.ends_with("The readme body.\n"), "{t}");
    }

    /// A box of two kinds that sets `entry_cap` and `anchored_kinds`, the shape of the `laws` box.
    fn write_limits_box(r: &Repo) {
        r.write(
            "docs/boxes/laws/laws/readme.md",
            "---\ntitle: Laws\nlifetime: ledger\nentry_kinds: [law, gotcha]\nstatuses: {new: open, gone: terminal}\ninitial_status: new\nentry_cap: 8192\nanchored_kinds: [law]\n---\nThe readme body.\n",
        );
    }

    #[test]
    fn the_open_view_prints_what_the_readme_limits_on_the_line_after_the_statuses() {
        let r = Repo::new();
        write_limits_box(&r);
        let out = r.run(Some("laws"), false);
        assert_eq!(out.code, 0, "{out:?}");
        let t = &out.stdout;
        let statuses = t
            .find("\nstatuses: ")
            .unwrap_or_else(|| panic!("no statuses line: {t}"));
        let write = t
            .find("\nwrite: entry_cap 8192 B; anchors on law\n")
            .unwrap_or_else(|| panic!("no write line: {t}"));
        let line_after_statuses = t[statuses + 1..]
            .find('\n')
            .map(|n| statuses + 1 + n)
            .unwrap();
        assert_eq!(
            write, line_after_statuses,
            "the write line comes right after the statuses line: {t}"
        );
    }

    #[test]
    fn a_box_that_sets_neither_limit_prints_no_write_line_in_text_or_json() {
        let r = Repo::new();
        r.ledger("l");
        let text = r.run(Some("l"), false);
        assert!(!text.stdout.contains("write:"), "{text:?}");
        let json = parse(&r.run(Some("l"), true));
        assert!(
            json["schema"].get("write").is_none(),
            "no write key in the schema: {json}"
        );
    }

    #[test]
    fn the_json_open_view_carries_the_write_line_in_its_schema() {
        let r = Repo::new();
        write_limits_box(&r);
        let json = parse(&r.run(Some("laws"), true));
        assert_eq!(
            json["schema"]["write"], "write: entry_cap 8192 B; anchors on law",
            "{json}"
        );
    }

    #[test]
    fn a_script_with_a_core_name_is_listed_as_shadowed_and_check_reports_it() {
        let r = Repo::new();
        r.ledger("k");
        r.write("docs/boxes/k/k/scripts/list.py", "\"\"\"Shadow.\"\"\"\n");
        r.write("docs/boxes/k/k/scripts/note.py", "\"\"\"N.\"\"\"\n");
        let out = r.run(Some("k"), false);
        assert_eq!(out.code, 0, "{out:?}");
        assert!(out.stdout.contains("own verbs:\n- note: N.\n"), "{out:?}");
        assert!(!out.stdout.contains("- list:"), "{out:?}");
        assert!(
            out.stdout
                .contains("shadowed scripts, never run: docs/boxes/k/k/scripts/list.py\n"),
            "{out:?}"
        );
        let check = call(&r, Some("k"), Some("check"), &[], false, true);
        assert_eq!(check.code, 1, "a shadowed script is a finding: {check:?}");
        assert_eq!(
            parse(&check)["shadowed"],
            json!(["docs/boxes/k/k/scripts/list.py"]),
            "{check:?}"
        );
    }

    #[test]
    fn the_root_view_keeps_its_text_after_the_core_line() {
        let r = Repo::new();
        r.write(".codescout/harness.md", "# Harness\nIndex text.\n");
        r.ledger("l");
        let out = r.run(None, false);
        assert_eq!(out.code, 0, "{out:?}");
        let today_text = open::open_root_in(
            r.path(),
            Err("no binary in a unit test"),
            today(),
            false,
            None,
        )
        .unwrap()
        .stdout;
        assert_eq!(out.stdout, format!("{CORE_LINE}{today_text}"));
    }

    #[test]
    fn json_of_the_open_view_carries_core_schema_and_shadowed() {
        let r = Repo::new();
        r.ledger("k");
        r.write("docs/boxes/k/k/scripts/show.py", "\"\"\"Shadow.\"\"\"\n");
        r.write("docs/boxes/k/k/scripts/note.py", "\"\"\"N.\"\"\"\n");
        let v = parse(&r.run(Some("k"), true));
        assert_eq!(v["shown"], true, "{v}");
        assert_eq!(
            v["core"],
            json!([
                "add",
                "check",
                "close",
                "decisions",
                "edit",
                "end",
                "find",
                "graph",
                "help",
                "list",
                "now",
                "promote",
                "reaffirm",
                "show",
                "supersede",
                "timeline"
            ])
        );
        assert!(v["core_card"].is_null(), "{v}");
        assert_eq!(
            v["schema"],
            json!({
                "title": "L",
                "kinds": ["f"],
                "fields": [],
                "field_values": {},
                "required_fields": [],
                "statuses": {"open": "open", "fixed": "terminal"},
                "initial_status": "open",
            }),
            "{v}"
        );
        assert_eq!(v["shadowed"], json!(["docs/boxes/k/k/scripts/show.py"]));
        assert_eq!(v["verbs"], json!([{"name": "note", "description": "N."}]));
        assert_eq!(v["readme"], "The readme body.");
        assert_eq!(v["hot_view"]["shown"], true, "{v}");

        let hints = tempfile::tempdir().unwrap();
        let s = session("sess-j", hints.path());
        let first = parse(&call_in(&r, &s, Some("k"), None, &[], true));
        assert_eq!(first["core_card"], core::CARD, "{first}");
        let second = parse(&call_in(&r, &s, Some("k"), None, &[], true));
        assert!(second["core_card"].is_null(), "{second}");
    }

    #[test]
    fn a_box_with_check_py_lists_it_among_its_own_verbs_in_text_and_json() {
        let r = Repo::new();
        r.ledger("k");
        r.write("docs/boxes/k/k/scripts/note.py", "\"\"\"N.\"\"\"\n");
        r.write(
            "docs/boxes/k/k/scripts/check.py",
            "\"\"\"Checks more.\n\nDetails.\"\"\"\n",
        );
        let out = r.run(Some("k"), false);
        assert_eq!(out.code, 0, "{out:?}");
        let t = &out.stdout;
        let at = |needle: &str| {
            t.find(needle)
                .unwrap_or_else(|| panic!("no {needle:?}: {t}"))
        };
        let order = [
            at("\nstatuses: "),
            at("\nown verbs:\n- check: Checks more. (runs after the core check)\n- note: N.\n"),
            at("\nhot view: k "),
        ];
        assert!(order.windows(2).all(|w| w[0] < w[1]), "{order:?}: {t}");
        assert!(!t.contains("shadowed"), "{t}");
        let v = parse(&r.run(Some("k"), true));
        assert_eq!(
            v["verbs"],
            json!([
                {"name": "check", "description": "Checks more.", "runs_after_core_check": true},
                {"name": "note", "description": "N."},
            ]),
            "{v}"
        );
        assert_eq!(v["shadowed"], json!([]), "{v}");

        // Without a docstring the line holds the note alone.
        r.write("docs/boxes/k/k/scripts/check.py", "print(1)\n");
        let out = r.run(Some("k"), false);
        assert!(
            out.stdout
                .contains("own verbs:\n- check: (runs after the core check)\n- note: N.\n"),
            "{out:?}"
        );
        let v = parse(&r.run(Some("k"), true));
        assert_eq!(
            v["verbs"][0],
            json!({"name": "check", "description": "", "runs_after_core_check": true}),
            "{v}"
        );
    }

    #[test]
    fn a_box_without_check_py_has_no_check_line_and_its_own_verbs_are_unchanged() {
        let r = Repo::new();
        r.ledger("k");
        r.write("docs/boxes/k/k/scripts/note.py", "\"\"\"N.\"\"\"\n");
        let out = r.run(Some("k"), false);
        assert!(out.stdout.contains("own verbs:\n- note: N.\n\n"), "{out:?}");
        assert!(!out.stdout.contains("- check:"), "{out:?}");
        assert!(!out.stdout.contains("runs after the core check"), "{out:?}");
        let v = parse(&r.run(Some("k"), true));
        assert_eq!(
            v["verbs"],
            json!([{"name": "note", "description": "N."}]),
            "{v}"
        );
    }

    #[test]
    fn a_script_with_a_core_name_is_not_run() {
        let r = Repo::new();
        r.ledger("k");
        // `check.py` runs on purpose, after the findings of the box: it is the one core name that
        // has a script. Every other core name is answered by the binary and its script never runs.
        for verb in core::CORE.iter().map(|v| v.name).filter(|n| *n != "check") {
            r.write(
                &format!("docs/boxes/k/k/scripts/{verb}.py"),
                "\"\"\"Shadow.\"\"\"\n",
            );
            let out = call(&r, Some("k"), Some(verb), &[], false, false);
            assert!(
                !out.stdout.contains("no codescout binary"),
                "{verb}: the script path was reached: {out:?}"
            );
            if verb == "help" {
                assert_eq!(out.code, 0, "{verb}: {out:?}");
                assert_eq!(out.stdout, core::CARD, "{verb}");
            } else if verb == "list" {
                // The core answered: the fixture box has no entry, and `list.py` did not run.
                assert_eq!(out.code, 0, "{verb}: {out:?}");
                assert_eq!(
                    out.stdout,
                    "0 live of 0 entries; 0 terminal and 0 archived are not shown (--all)\n",
                    "{verb}"
                );
            } else if verb == "show" {
                // The core answered: with no entry named it refuses and shows its usage line, and
                // `show.py` did not run.
                assert_eq!(out.code, 2, "{verb}: {out:?}");
                assert!(out.stdout.starts_with("NOT DONE — "), "{verb}: {out:?}");
                assert!(
                    out.stdout.contains("codescout box <key> show <entry>"),
                    "{verb}: {out:?}"
                );
            } else if verb == "find" {
                // The core answered: with no text it refuses and says what it needs, and `find.py`
                // did not run.
                assert_eq!(out.code, 2, "{verb}: {out:?}");
                assert!(out.stdout.starts_with("NOT DONE — "), "{verb}: {out:?}");
                assert!(
                    out.stdout.contains("`find` needs a text to look for"),
                    "{verb}: {out:?}"
                );
            } else if verb == "decisions" || verb == "timeline" {
                // The core answered: the box has no decision, and the script did not run.
                assert_eq!(out.code, 0, "{verb}: {out:?}");
                assert!(
                    out.stdout
                        .starts_with(&format!("{verb}: k (docs/boxes/k/k)")),
                    "{verb}: {out:?}"
                );
            } else if verb == "graph" {
                // The core answered: the box has no edges, and the script did not run.
                assert_eq!(out.code, 0, "{verb}: {out:?}");
                assert!(
                    out.stdout
                        .starts_with("no edges among the live entries of k/k"),
                    "{verb}: {out:?}"
                );
            } else if matches!(
                verb,
                "add" | "now" | "edit" | "close" | "promote" | "end" | "supersede" | "reaffirm"
            ) {
                // A write runs in the async path of `run`: the sync `evaluate` refuses it and
                // writes nothing, and its script did not run.
                assert_eq!(out.code, 2, "{verb}: {out:?}");
                assert_eq!(
                    out.stdout,
                    "NOT DONE — a write runs in `run`, not in `evaluate`: nothing is written here\n",
                    "{verb}"
                );
            } else {
                // A core verb with no assertion above would pass this loop unchecked.
                panic!("{verb}: a core verb this test does not assert on");
            }
        }
    }
    #[test]
    fn a_write_verb_takes_the_async_path_and_its_help_does_not() {
        let add = |rest: &[&str], help| args_of(Some("k"), Some("add"), rest, help);
        assert!(is_write(&add(&["--title", "T"], false)));
        // Its help, in each spelling, is answered by `evaluate` and writes nothing.
        assert!(!is_write(&add(&["--help"], false)));
        assert!(!is_write(&add(&["-h"], false)));
        assert!(!is_write(&add(&[], true)));
        // `add` is a write only as a verb of a box: not after the reserved keys, not as a key.
        assert!(!is_write(&args_of(Some("new"), Some("add"), &[], false)));
        assert!(!is_write(&args_of(Some("help"), Some("add"), &[], false)));
        assert!(!is_write(&args_of(Some("k"), Some("list"), &[], false)));
        // `now`, `edit`, `close`, `promote`, `end`, `supersede` and `reaffirm` take the same path, and their help is as
        // quiet as `add`'s.
        for verb in [
            "now",
            "edit",
            "close",
            "promote",
            "end",
            "supersede",
            "reaffirm",
        ] {
            let args = |rest: &[&str], help| args_of(Some("k"), Some(verb), rest, help);
            assert!(is_write(&args(&["x"], false)), "{verb}");
            assert!(!is_write(&args(&["--help"], false)), "{verb}");
            assert!(!is_write(&args(&[], true)), "{verb}");
            // The row is the verb under the key of the box, with the arguments as given and no
            // `--json`.
            assert_eq!(
                usage_input(&args(
                    &["x", "done", "--text", "reason", "-", "--json"],
                    false
                )),
                Some(json!({
                    "key": "k", "verb": verb, "args": ["x", "done", "--text", "reason", "-"]
                })),
                "{verb}"
            );
        }
        // Its row is the verb `add` of the box, with the arguments as given, `--json` left out.
        assert_eq!(
            usage_input(&add(&["--title", "T", "--json"], false)),
            Some(json!({"key": "k", "verb": "add", "args": ["--title", "T"]}))
        );
    }
    /// The one rule that keeps a plain `find` off the door: only a `find` with `--meaning` takes the
    /// async path (`meaning_run`, which opens the context); every other `find` stays in the sync
    /// `evaluate`.
    #[test]
    fn only_a_find_with_meaning_takes_the_async_path_and_a_plain_find_does_not() {
        let find = |rest: &[&str], help| args_of(Some("k"), Some("find"), rest, help);
        assert!(is_meaning(&find(&["--meaning", "how retries end"], false)));
        assert!(is_meaning(&find(&["q", "--meaning", "x"], false)));
        assert!(is_meaning(&find(&["--meaning", "q", "--json"], false)));
        // Each is a `find` of the folder path: a text, `--all`, `--limit` (text without
        // `--meaning`), no argument at all.
        for rest in [
            &["retry"][..],
            &["--all", "x"],
            &["--limit", "3"],
            &["--json", "retry"],
            &[],
        ] {
            assert!(!is_meaning(&find(rest, false)), "{rest:?}");
        }
        // Its help, in each spelling, is answered by `evaluate` and asks nothing.
        assert!(!is_meaning(&find(&["--meaning", "--help"], false)));
        assert!(!is_meaning(&find(&["--meaning", "-h"], false)));
        assert!(!is_meaning(&find(&["--meaning", "q"], true)));
        // `--meaning` belongs to `find` of a box: not to another verb, not after a reserved key.
        assert!(!is_meaning(&args_of(
            Some("k"),
            Some("list"),
            &["--meaning", "q"],
            false
        )));
        assert!(!is_meaning(&args_of(
            Some("new"),
            Some("find"),
            &["--meaning", "q"],
            false
        )));
        assert!(!is_meaning(&args_of(
            Some("help"),
            Some("find"),
            &["--meaning", "q"],
            false
        )));
        assert!(!is_meaning(&args_of(
            None,
            Some("find"),
            &["--meaning", "q"],
            false
        )));
        // The key-less form, which `root_form` moved to the root ledger, asks the index over every
        // box; its help does not.
        let keyless = |help| BoxArgs {
            root_form: true,
            ..args_of(Some("runtime"), Some("find"), &["--meaning", "q"], help)
        };
        assert!(is_meaning(&keyless(false)));
        assert!(!is_meaning(&keyless(true)));
        let keyless_text = BoxArgs {
            root_form: true,
            ..args_of(Some("runtime"), Some("find"), &["lock"], false)
        };
        assert!(!is_meaning(&keyless_text));
    }

    #[test]
    fn a_project_flag_after_the_key_that_names_a_directory_is_moved_to_the_project() {
        let dir = tempfile::tempdir().unwrap();
        let sub = dir.path().join("proj");
        std::fs::create_dir(&sub).unwrap();
        let cwd = dir.path();
        // Both spellings, wherever the flag stands among the arguments of the verb.
        for rest in [
            &["--title", "T", "--project", "proj"][..],
            &["--project=proj", "--title", "T"][..],
        ] {
            let lifted = lift_project(args_of(Some("k"), Some("add"), rest, false), cwd);
            assert_eq!(
                lifted.project.as_deref(),
                Some(Path::new("proj")),
                "{rest:?}"
            );
            assert_eq!(lifted.args, ["--title", "T"], "{rest:?}");
        }
        // A flag that names no directory stays among the arguments, and the verb refuses it.
        let stays = lift_project(
            args_of(Some("k"), Some("add"), &["--project", "nope"], false),
            cwd,
        );
        assert_eq!(stays.project, None);
        assert_eq!(stays.args, ["--project", "nope"]);
        // A call that has a project already keeps it, and its arguments.
        let mut given = args_of(Some("k"), Some("add"), &["--project", "proj"], false);
        given.project = Some(PathBuf::from("other"));
        let kept = lift_project(given, cwd);
        assert_eq!(kept.project.as_deref(), Some(Path::new("other")));
        assert_eq!(kept.args, ["--project", "proj"]);
    }

    #[test]
    fn box_help_prints_the_card() {
        let r = Repo::new();
        let out = call(&r, Some("help"), None, &[], false, false);
        assert_eq!(out.code, 0, "{out:?}");
        // At the root the card is followed by the commands that need no key.
        assert_eq!(out.stdout, format!("{}{}", core::CARD, core::ROOT_HELP));
    }

    #[test]
    fn box_key_help_prints_the_card() {
        let r = Repo::new();
        r.ledger("k");
        let out = call(&r, Some("k"), Some("help"), &[], false, false);
        assert_eq!(out.code, 0, "{out:?}");
        assert_eq!(out.stdout, core::CARD);
    }
    #[test]
    fn box_new_lists_the_builtin_template() {
        let r = Repo::new();
        let out = call(&r, Some("new"), None, &[], false, false);
        assert_eq!(out.code, 0);
        assert!(out.stdout.starts_with("templates"), "{}", out.stdout);
        let line = out
            .stdout
            .lines()
            .find(|l| l.trim_start().starts_with("worklog"))
            .unwrap();
        assert!(
            line.contains("stream") && line.contains("frictions, wins and residuals"),
            "{line}"
        );
        assert!(!out.stdout.contains("broken:"));
    }

    #[test]
    fn box_new_lists_a_repository_template_and_a_broken_one_and_still_exits_0() {
        let r = Repo::new();
        r.write(
            ".codescout/box/templates/notes/readme.md",
            "---\nlifetime: ledger\nsingleton: true\nsummary: repo notes\nentry_kinds: [note]\nstatuses: {open: open, done: terminal}\ninitial_status: open\nkey_style: dated\n---\n\n# {title}\n",
        );
        r.write(
            ".codescout/box/templates/broken/readme.md",
            "---\nsummary: no lifetime\n---\n",
        );
        let out = call(&r, Some("new"), None, &[], false, false);
        assert_eq!(out.code, 0);
        let notes = out
            .stdout
            .lines()
            .find(|l| l.trim_start().starts_with("notes"))
            .unwrap();
        assert!(
            notes.contains("ledger")
                && notes.contains("(repo)")
                && notes.contains("one per repository"),
            "{notes}"
        );
        assert!(out.stdout.contains("broken: broken/: "), "{}", out.stdout);
        assert!(out.stdout.contains("worklog"));
    }

    // mutation: list the scratch template as `one per repository` under the header of `box new`, which
    // refuses it.
    #[test]
    fn box_new_lists_scratch_as_one_per_session_made_by_scratch_add() {
        let r = Repo::new();
        let out = call(&r, Some("new"), None, &[], false, false);
        assert_eq!(out.code, 0, "{out:?}");
        let scratch = out
            .stdout
            .lines()
            .find(|l| l.trim_start().starts_with("scratch"))
            .unwrap();
        assert!(scratch.contains("one per session"), "{scratch}");
        assert!(!scratch.contains("one per repository"), "{scratch}");
        assert!(
            out.stdout
                .contains("scratch: made by codescout box scratch add --title <title>\n"),
            "{}",
            out.stdout
        );
    }

    // mutation: leave `made_by` out of the JSON of the scratch template, or add it to every template.
    #[test]
    fn box_new_json_says_what_makes_the_scratch_box_and_no_other_template_says_it() {
        let r = Repo::new();
        let v = parse(&call(&r, Some("new"), None, &[], false, true));
        for t in v["templates"].as_array().unwrap() {
            if t["name"] == "scratch" {
                assert_eq!(
                    t["made_by"], "codescout box scratch add --title <title>",
                    "{t}"
                );
            } else {
                assert!(t.get("made_by").is_none(), "{t}");
            }
        }
    }

    #[test]
    fn box_new_under_json_is_one_object() {
        let r = Repo::new();
        let v = parse(&call(&r, Some("new"), None, &[], false, true));
        assert_eq!(v["shown"], true);
        let names: Vec<&str> = v["templates"]
            .as_array()
            .unwrap()
            .iter()
            .map(|t| t["name"].as_str().unwrap())
            .collect();
        assert_eq!(
            names,
            [
                "adr",
                "constitution",
                "issues",
                "laws",
                "memory",
                "residuals",
                "rulings",
                "runtime",
                "scratch",
                "worklog"
            ]
        );
        assert_eq!(v["templates"][0]["origin"], "builtin");
        assert_eq!(v["templates"][1]["origin"], "builtin");
        assert_eq!(v["templates"][2]["origin"], "builtin");
        assert_eq!(v["templates"][3]["origin"], "builtin");
        assert_eq!(v["broken"], serde_json::json!([]));
    }

    #[test]
    fn box_new_json_object_carries_every_field_of_a_repository_template() {
        let r = Repo::new();
        r.write(
            ".codescout/box/templates/notes/readme.md",
            "---\nlifetime: ledger\nsingleton: true\nsummary: repo notes\nentry_kinds: [note]\nstatuses: {open: open, done: terminal}\ninitial_status: open\nkey_style: dated\n---\n\n# {title}\n",
        );
        r.write(".codescout/box/templates/broken/readme.md", "no header\n");
        let v = parse(&call(&r, Some("new"), None, &[], false, true));
        let notes = v["templates"]
            .as_array()
            .unwrap()
            .iter()
            .find(|t| t["name"] == "notes")
            .unwrap();
        assert_eq!(notes["lifetime"], "ledger");
        assert_eq!(notes["singleton"], true);
        assert_eq!(notes["summary"], "repo notes");
        assert_eq!(notes["origin"], "repo");
        assert_eq!(v["broken"][0]["entry"], "broken/");
        assert!(v["broken"][0]["reason"].as_str().unwrap().len() > 3, "{v}");
    }

    #[test]
    fn a_json_flag_after_the_key_new_belongs_to_the_binary() {
        let r = Repo::new();
        // `--json` after the first argument after `new` stays among the arguments for the parser.
        let out = call(
            &r,
            Some("new"),
            Some("worklog"),
            &["x", "--json"],
            false,
            false,
        );
        assert_eq!(out.code, 2, "{out:?}");
        let v = parse(&out);
        assert_eq!(v["done"], false, "{v}");
    }

    #[test]
    fn help_names_new_at_the_root_only_and_the_card_is_unchanged() {
        let r = Repo::new();
        r.ledger("k");
        let root = call(&r, Some("help"), None, &[], false, false);
        assert_eq!(root.stdout, format!("{}{}", core::CARD, core::ROOT_HELP));
        let boxed = call(&r, Some("k"), Some("help"), &[], false, false);
        assert_eq!(boxed.stdout, core::CARD);
        assert!(core::CARD.len() <= 1150);
    }

    #[test]
    fn help_new_in_a_box_is_the_script_lookup_of_that_box() {
        let r = Repo::new();
        r.ledger("k");
        let none = call(&r, Some("k"), Some("help"), &["new"], false, false);
        assert_eq!(none.code, 0, "{none:?}");
        assert!(none.stdout.starts_with("no verb \"new\""), "{none:?}");
        r.write(
            "docs/boxes/k/k/scripts/new.py",
            "\"\"\"Makes a new thing.\"\"\"\n",
        );
        let some = call(&r, Some("k"), Some("help"), &["new"], false, false);
        assert_eq!(some.stdout, "Makes a new thing.\n");
    }

    // mutation: drop `!asks_for_help_of(args, "new")` from `is_make`: `new worklog x --title T -h` would
    // make the box `x` (the binary test `every_way_to_ask_for_the_help_of_new_after_its_arguments_makes_nothing`
    // reads the same guard through the real make path).
    #[test]
    fn only_a_template_after_new_without_a_help_request_is_a_make() {
        let make = |key, verb, rest: &[&str], help| is_make(&args_of(key, verb, rest, help));
        assert!(make(
            Some("new"),
            Some("worklog"),
            &["x", "--title", "T"],
            false
        ));
        assert!(make(Some("new"), Some("worklog"), &[], false));
        // The list, and each spelling of the help of `new`, make nothing.
        assert!(!make(Some("new"), None, &[], false));
        assert!(!make(Some("new"), None, &[], true));
        assert!(!make(Some("new"), None, &["--help"], false));
        assert!(!make(Some("new"), Some("worklog"), &["--help"], false));
        assert!(!make(
            Some("new"),
            Some("worklog"),
            &["x", "--title", "T", "-h"],
            false
        ));
        assert!(!make(
            Some("new"),
            Some("worklog"),
            &["x", "--title", "T", "--help"],
            false
        ));
        // `new` is reserved at the key position only: a box's verb `new` is a script verb.
        assert!(!make(Some("l"), Some("new"), &["x"], false));
        assert!(!make(Some("help"), Some("new"), &[], false));
        assert!(!make(None, None, &[], false));
    }

    #[test]
    fn every_way_to_ask_for_the_help_of_new_prints_its_usage_and_makes_nothing() {
        let r = Repo::new();
        for (key, verb, args, help) in [
            (Some("help"), Some("new"), vec![], false),
            (Some("new"), None, vec![], true),
            (Some("new"), None, vec!["--help"], false),
            (Some("new"), Some("worklog"), vec!["--help"], false),
            (
                Some("new"),
                Some("worklog"),
                vec!["x", "--title", "T", "-h"],
                false,
            ),
        ] {
            let out = call(&r, key, verb, &args, help, false);
            assert_eq!(out.code, 0, "{key:?} {verb:?} {args:?}");
            assert_eq!(out.stdout, new::NEW_USAGE, "{key:?} {verb:?} {args:?}");
        }
        assert!(!r.path().join("docs/boxes/x/x").exists());
        let v = parse(&call(&r, Some("new"), None, &[], true, true));
        assert_eq!(v["help"], new::NEW_USAGE);
    }

    #[test]
    fn box_new_help_states_the_grammar() {
        let r = Repo::new();
        let out = call(&r, Some("new"), Some("worklog"), &["--help"], false, false);
        assert_eq!(out.code, 0, "{out:?}");
        for line in [
            "codescout box new <template> [<name>] --title \"<title>\"",
            "codescout box new <template> <box>/<collection> --title \"<title>\"",
        ] {
            assert!(out.stdout.contains(line), "{line}\n{}", out.stdout);
        }
        assert!(
            out.stdout
                .contains("<name> is the collection in the template's default box"),
            "{}",
            out.stdout
        );
        assert!(
            !out.stdout.contains("a name with no slash"),
            "{}",
            out.stdout
        );
    }

    #[test]
    fn the_first_session_call_of_new_puts_the_card_before_the_list_and_the_second_does_not() {
        let r = Repo::new();
        let hints = tempfile::tempdir().unwrap();
        let s = session("s-new", hints.path());
        let first = call_in(&r, &s, Some("new"), None, &[], false);
        assert_eq!(first.code, 0, "{first:?}");
        assert!(
            first.stdout.starts_with(&format!("{}\n", core::CARD)),
            "{}",
            first.stdout
        );
        assert!(first.stdout.contains("\ntemplates"), "{}", first.stdout);
        let second = call_in(&r, &s, Some("new"), None, &[], false);
        assert!(second.stdout.starts_with("templates"), "{}", second.stdout);
        // Under --json the card is a key of the object, and the object stays the answer.
        let hints = tempfile::tempdir().unwrap();
        let s = session("s-new-json", hints.path());
        let v = parse(&call_in(&r, &s, Some("new"), None, &[], true));
        assert_eq!(v["core_card"], core::CARD, "{v}");
        assert_eq!(v["shown"], true);
        assert!(v.get("core").is_none(), "{v}");
    }

    // mutation: ask `first_box_call` in `scratch_run_in`; the scratch refusal then carries the card,
    // and the next box call is no longer the first one.
    #[tokio::test]
    async fn a_scratch_call_prints_no_card_and_leaves_it_for_the_next_box_call() {
        let r = Repo::new();
        let hints = tempfile::tempdir().unwrap();
        let s = session("s-scratch-card", hints.path());
        let args = BoxArgs {
            key: Some("scratch".into()),
            verb: Some("frobnicate".into()),
            args: Vec::new(),
            project: Some(r.path().to_path_buf()),
            json: false,
            help: false,
            root_form: false,
        };
        let done = scratch_run_in(&args, r.path(), &s, &mut std::io::empty()).await;
        assert_eq!(done.outcome.code, 2, "{:?}", done.outcome);
        assert!(
            done.outcome.stdout.starts_with("NOT DONE — "),
            "{}",
            done.outcome.stdout
        );
        assert_eq!(
            done.outcome.stdout.lines().count(),
            1,
            "the refusal alone, no card: {}",
            done.outcome.stdout
        );
        // The card was not recorded: the next box call prints it, once.
        let first = call_in(&r, &s, Some("new"), None, &[], false);
        assert!(
            first.stdout.starts_with(&format!("{}\n", core::CARD)),
            "{}",
            first.stdout
        );
        let second = call_in(&r, &s, Some("new"), None, &[], false);
        assert!(!second.stdout.contains(core::CARD), "{}", second.stdout);
    }

    // mutation: `moved` does not call `natural::apply`, so the script of the name runs instead.
    #[test]
    fn fix_typed_on_a_bug_ledger_is_moved_to_close_even_beside_a_script_of_the_name() {
        let r = Repo::new();
        r.write(
            "docs/boxes/bugs/readme.md",
            "---\nkind: box\ntitle: Bugs\n---\n",
        );
        r.write(
            "docs/boxes/bugs/bugs/readme.md",
            "---\ntitle: Bugs\nlifetime: ledger\ntype: bug\n---\n",
        );
        r.write("docs/boxes/bugs/bugs/scripts/fix.py", "\"\"\"Mine.\"\"\"\n");
        let (out, _) = moved(args_of(Some("bugs"), Some("fix"), &["x"], false), r.path());
        assert_eq!(out.verb.as_deref(), Some("close"), "{out:?}");
        assert_eq!(out.args, ["x", "fixed"], "{out:?}");
    }

    #[test]
    fn the_input_of_a_row_of_new_is_the_verb_new_under_a_null_key() {
        let input = |key, verb, rest: &[&str], help| usage_input(&args_of(key, verb, rest, help));
        let want =
            |verb: &str, rest: &[&str]| Some(json!({"key": null, "verb": verb, "args": rest}));
        assert_eq!(input(Some("new"), None, &[], false), want("new", &[]));
        assert_eq!(
            input(
                Some("new"),
                Some("worklog"),
                &["x", "--title", "A B", "--json"],
                false
            ),
            want("new", &["worklog", "x", "--title", "A B"])
        );
        assert_eq!(
            input(Some("new"), Some("worklog"), &["--json", "x"], false),
            want("new", &["worklog", "x"])
        );
        // Help of `new` is one row in every spelling: the verb is `help`, the argument is `new`.
        for (key, verb, rest, help) in [
            (Some("help"), Some("new"), vec![], false),
            (Some("help"), Some("new"), vec!["--json"], false),
            (Some("new"), None, vec![], true),
            (Some("new"), None, vec!["--help"], false),
            (Some("new"), None, vec!["-h"], false),
            (Some("new"), Some("worklog"), vec!["--help"], false),
            (
                Some("new"),
                Some("worklog"),
                vec!["x", "-h", "--json"],
                false,
            ),
            (Some("new"), Some("worklog"), vec!["x"], true),
        ] {
            assert_eq!(
                input(key, verb, &rest, help),
                want("help", &["new"]),
                "{key:?} {verb:?} {rest:?} {help}"
            );
        }
        // A box named like a verb of `new` is untouched: `box k new` is a script verb of `k`, recorded
        // under the key `k` like any script verb, never as the `new` command with a null key.
        assert_eq!(
            input(Some("k"), Some("new"), &["x"], false),
            Some(serde_json::json!({"key": "k", "verb": "new", "args": ["x"]}))
        );
    }

    #[test]
    fn help_under_json_is_one_object() {
        let r = Repo::new();
        r.ledger("k");
        let out = call(&r, Some("k"), Some("help"), &[], false, true);
        assert_eq!(out.code, 0, "{out:?}");
        assert!(out.stdout.ends_with('\n'), "{out:?}");
        let v = parse(&out);
        assert_eq!(v["shown"], true);
        assert_eq!(v["help"], core::CARD);
    }

    #[test]
    fn help_of_a_verb_prints_that_verb() {
        let r = Repo::new();
        r.ledger("k");
        r.write(
            "docs/boxes/k/k/scripts/note.py",
            "\"\"\"Files a note.\"\"\"\n",
        );
        let core_verb = call(&r, Some("k"), Some("help"), &["list"], false, false);
        assert_eq!(core_verb.code, 0, "{core_verb:?}");
        assert!(core_verb.stdout.contains("codescout box <key> list"));
        let script = call(&r, Some("k"), Some("help"), &["note"], false, false);
        assert!(script.stdout.contains("Files a note."), "{script:?}");
        // `box help list` has no key, so the verb is looked up in the core and the root box.
        let no_key = call(&r, Some("help"), Some("list"), &[], false, false);
        assert!(
            no_key.stdout.contains("codescout box <key> list"),
            "{no_key:?}"
        );
    }

    #[test]
    fn help_of_an_unknown_verb_names_the_verbs_and_is_not_a_refusal() {
        let r = Repo::new();
        r.ledger("k");
        r.write("docs/boxes/k/k/scripts/note.py", "\"\"\"N.\"\"\"\n");
        // An answer that lists what the box has, not a refusal.
        let out = call(&r, Some("k"), Some("help"), &["nope"], false, false);
        assert_eq!(out.code, 0, "{out:?}");
        assert!(out.stdout.starts_with("no verb \"nope\""), "{out:?}");
        assert!(
            out.stdout.contains("list") && out.stdout.contains("note"),
            "{out:?}"
        );
    }

    #[test]
    fn the_help_flag_after_a_verb_asks_for_that_verbs_help() {
        let r = Repo::new();
        r.ledger("k");
        r.write(
            "docs/boxes/k/k/scripts/note.py",
            "\"\"\"Files a note.\"\"\"\n",
        );
        // The flag the parser took before the arguments started.
        let core_verb = call(&r, Some("k"), Some("list"), &[], true, false);
        assert!(
            core_verb.stdout.contains("codescout box <key> list"),
            "{core_verb:?}"
        );
        let script = call(&r, Some("k"), Some("note"), &[], true, false);
        assert!(script.stdout.contains("Files a note."), "{script:?}");
        // Among the arguments of a core verb it is the core verb's help.
        for flag in ["--help", "-h"] {
            let out = call(&r, Some("k"), Some("find"), &[flag], false, false);
            assert_eq!(out.code, 0, "{out:?}");
            assert!(out.stdout.contains("codescout box <key> find"), "{out:?}");
        }
        // Among the arguments of a script verb it stays the script's: the script is reached.
        let out = call(
            &r,
            Some("k"),
            Some("note"),
            &["title", "--help"],
            false,
            false,
        );
        assert!(out.stdout.contains("no codescout binary"), "{out:?}");
    }

    #[test]
    fn help_with_no_key_prints_the_help_of_box_itself() {
        let r = Repo::new();
        let out = call(&r, None, None, &[], true, false);
        assert_eq!(out.code, 0, "{out:?}");
        assert!(out.stdout.contains("Project root override"), "{out:?}");
    }

    #[test]
    fn the_python_line_says_unknown_when_the_binary_cannot_be_spawned() {
        let r = Repo::new();
        let line = open::python_line(Path::new("/nonexistent/codescout"), r.path());
        assert!(line.starts_with("python environment: unknown ("), "{line}");
    }

    /// The verb `changes`: the first-call baseline, the answer and its refusals.
    mod changes_verb {
        use super::*;
        use crate::cli::boxes::changes as chg;

        /// A repository with the ledger `k` holding the entries `one` and `two`.
        fn repo() -> Repo {
            let r = Repo::new();
            r.ledger("k");
            r.entry_with("k", "one", "First", "open", "2026-11-10", false);
            r.entry_with("k", "two", "Second", "open", "2026-11-11", false);
            r
        }

        /// What `codescout box changes <rest>` answers in `session`, without the card the first
        /// box call of a session puts in front.
        fn ask(r: &Repo, session: &Session, rest: &[&str], json: bool) -> Outcome {
            let (verb, tail) = match rest.split_first() {
                Some((verb, tail)) => (Some(*verb), tail),
                None => (None, &[][..]),
            };
            let mut out = call_in(r, session, Some("changes"), verb, tail, json);
            if let Some(rest) = out.stdout.strip_prefix(&format!("{}\n", core::CARD)) {
                out.stdout = rest.to_string();
            }
            // The card of a first call stands as a key of a JSON answer.
            if let Ok(Value::Object(mut object)) = serde_json::from_str::<Value>(&out.stdout) {
                object.remove("core_card");
                out.stdout = format!("{}\n", Value::Object(object));
            }
            out
        }

        /// What the first box call of `session` does before it runs.
        fn first_call(r: &Repo, session: &Session) {
            let typed = args_of(Some("changes"), None, &[], false);
            chg::ensure_baseline(&typed, r.path(), session);
        }

        #[test]
        fn the_first_box_call_writes_the_baseline_and_changes_then_shows_nothing() {
            let r = repo();
            let hints = tempfile::tempdir().unwrap();
            let s = session("sess-c1", hints.path());
            assert!(chg::load(r.path(), "sess-c1").is_none());
            first_call(&r, &s);
            let stored = chg::load(r.path(), "sess-c1").expect("the first call wrote a baseline");
            assert_eq!(
                stored.collections["k/k"].keys().collect::<Vec<_>>(),
                ["one", "two"]
            );
            let out = ask(&r, &s, &[], false);
            assert_eq!(out.code, 0, "{out:?}");
            assert_eq!(
                out.stdout,
                format!(
                    "no changes since {} (1 collection, 2 entries; 0 unread)\n",
                    stored.taken
                )
            );
        }

        #[test]
        fn changes_shows_an_added_edited_moved_and_gone_entry_once_and_the_next_call_shows_nothing()
        {
            let r = repo();
            r.entry_with("k", "three", "Third", "open", "2026-11-12", false);
            r.entry_with("k", "four", "Fourth", "open", "2026-11-13", false);
            let hints = tempfile::tempdir().unwrap();
            let s = session("sess-c2", hints.path());
            first_call(&r, &s);
            let taken = chg::load(r.path(), "sess-c2").unwrap().taken;
            r.entry_with("k", "five", "Fifth", "open", "2026-11-14", false);
            r.entry_with("k", "two", "Second, reworded", "open", "2026-11-11", false);
            r.entry_with("k", "three", "Third", "fixed", "2026-11-12", false);
            std::fs::remove_file(r.path().join("docs/boxes/k/k/four.md")).unwrap();
            let out = ask(&r, &s, &[], false);
            assert_eq!(out.code, 0, "{out:?}");
            assert_eq!(
                out.stdout,
                format!(
                    "changes since {taken} (1 collection, 4 entries)\n\
                     k/k\n\
                     \x20 + five  f  open  Fifth\n\
                     \x20 > three  f  fixed  Third  was open\n\
                     \x20 ~ two  f  open  Second, reworded  edited\n\
                     \x20 - four  gone\n"
                ),
                "{out:?}"
            );
            let next = ask(&r, &s, &[], false);
            assert!(
                next.stdout.starts_with("no changes since "),
                "the printed changes are seen: {next:?}"
            );
            let stored = chg::load(r.path(), "sess-c2").unwrap();
            assert_eq!(
                stored.collections["k/k"].keys().collect::<Vec<_>>(),
                ["five", "one", "three", "two"]
            );
            assert_ne!(stored.taken, "", "the baseline carries its time");
        }

        #[test]
        fn changes_in_json_is_one_object_with_the_scope_and_the_changes() {
            let r = repo();
            r.ledger("m");
            let hints = tempfile::tempdir().unwrap();
            let s = session("sess-c2j", hints.path());
            // The baseline holds `k/k` only: `m/m` is a collection that is new since.
            let mut old = chg::read_boxes(r.path()).snapshot;
            old.remove("m/m");
            chg::store(
                r.path(),
                "sess-c2j",
                &chg::Stored::new("2026-12-15T06:12:03Z".into(), old),
            )
            .unwrap();
            r.entry_with("k", "three", "Third", "open", "2026-11-12", false);
            r.entry_with("k", "one", "First", "fixed", "2026-11-10", false);
            std::fs::remove_file(r.path().join("docs/boxes/k/k/two.md")).unwrap();
            let out = ask(&r, &s, &[], true);
            assert_eq!(out.code, 0, "{out:?}");
            let v = parse(&out);
            assert_eq!(
                v,
                json!({
                    "since": "2026-12-15T06:12:03Z",
                    "collections": 2,
                    "entries": 2,
                    "unread": 0,
                    "unloaded": [],
                    "changed": [
                        {"address": "k/k", "new_collection": false, "changes": [
                            {"op": "moved", "key": "one", "kind": "f", "title": "First", "status": "fixed", "from": "open"},
                            {"op": "added", "key": "three", "kind": "f", "title": "Third", "status": "open"},
                            {"op": "gone", "key": "two"}
                        ]},
                        {"address": "m/m", "new_collection": true, "entries": 0, "changes": []}
                    ]
                })
            );
        }

        #[test]
        fn a_new_collection_is_one_line_with_its_entry_count() {
            let r = repo();
            let hints = tempfile::tempdir().unwrap();
            let s = session("sess-c2n", hints.path());
            first_call(&r, &s);
            r.ledger("m");
            r.entry_with("m", "a", "A", "open", "2026-11-10", false);
            r.entry_with("m", "b", "B", "open", "2026-11-10", false);
            let out = ask(&r, &s, &[], false);
            assert!(
                out.stdout
                    .lines()
                    .any(|l| l == "m/m  + collection (2 entries)"),
                "{out:?}"
            );
            assert!(!out.stdout.contains("+ a  "), "no entry line: {out:?}");
        }

        #[test]
        fn changes_since_a_date_moves_no_baseline_and_a_plain_changes_shows_the_entry_once() {
            let r = repo();
            let hints = tempfile::tempdir().unwrap();
            let s = session("sess-c3", hints.path());
            first_call(&r, &s);
            let before = std::fs::read(chg::seen_path(r.path(), "sess-c3").unwrap()).unwrap();
            r.entry_with("k", "three", "Third", "open", "2026-12-20", false);
            // `--since` prints it and moves nothing: the entry stays unseen.
            let since = ask(&r, &s, &["--since", "2026-12-01"], false);
            assert!(
                since.stdout.contains("+ three  f  open  Third"),
                "{since:?}"
            );
            let after = std::fs::read(chg::seen_path(r.path(), "sess-c3").unwrap()).unwrap();
            assert_eq!(before, after, "--since stores nothing");
            let plain = ask(&r, &s, &[], false);
            assert!(
                plain.stdout.contains("+ three  f  open  Third"),
                "{plain:?}"
            );
            let again = ask(&r, &s, &[], false);
            assert!(again.stdout.starts_with("no changes since "), "{again:?}");
        }

        /// The changed collections an answer lists by their address line (a whole collection, a counts
        /// line or a new-collection line), in order.
        fn listed(stdout: &str) -> Vec<String> {
            stdout
                .lines()
                .filter(|l| {
                    !l.starts_with(' ') && l.contains('/') && !l.starts_with("changes since")
                })
                .map(|l| l.split_whitespace().next().unwrap().to_string())
                .collect()
        }

        /// `n` new collections `c000/c000`, ... with one entry each.
        fn many_collections(r: &Repo, n: usize) -> Vec<String> {
            (0..n)
                .map(|i| {
                    let key = format!("c{i:03}");
                    r.ledger(&key);
                    r.entry_with(
                        &key,
                        "a",
                        "An entry of the new collection",
                        "open",
                        "2026-11-10",
                        false,
                    );
                    format!("{key}/{key}")
                })
                .collect()
        }

        // mutation: store the whole new snapshot after a cut answer, or drop the cut.
        #[test]
        fn changes_moves_the_baseline_only_for_the_collections_it_printed() {
            let r = repo();
            let hints = tempfile::tempdir().unwrap();
            let s = session("sess-cap1", hints.path());
            first_call(&r, &s);
            let all = many_collections(&r, 120);
            let first = ask(&r, &s, &[], false);
            assert_eq!(first.code, 0, "{first:?}");
            let (body, trailer) = first.stdout.trim_end().rsplit_once('\n').unwrap();
            assert!(
                body.len() <= chg::CHANGES_CAP,
                "{} bytes: the cap holds the text before the trailer",
                body.len()
            );
            let printed = listed(body);
            let (left, entries) = {
                let words: Vec<&str> = trailer.split_whitespace().collect();
                assert_eq!(&words[1..3], ["more", "collections"], "{trailer}");
                assert!(trailer.ends_with("): run changes again"), "{trailer}");
                (
                    words[0].parse::<usize>().unwrap(),
                    words[4].trim_start_matches('(').parse::<usize>().unwrap(),
                )
            };
            assert!(left > 0 && !printed.is_empty(), "{first:?}");
            assert_eq!(printed.len() + left, all.len(), "{first:?}");
            assert_eq!(
                entries, left,
                "a new collection counts its entries: one each"
            );
            assert_eq!(printed, all[..printed.len()], "address order");
            // What was left out is still unseen: the next call shows it, and not what was printed.
            let mut seen = printed;
            for _ in 0..10 {
                let next = ask(&r, &s, &[], false);
                if next.stdout.starts_with("no changes since ") {
                    break;
                }
                let page = listed(&next.stdout);
                assert!(
                    page.iter().all(|a| !seen.contains(a)),
                    "a printed collection shows once: {next:?}"
                );
                seen.extend(page);
            }
            assert_eq!(seen, all, "every collection shows once, in address order");
        }

        // mutation: leave the collection that shows by its counts out of the stored baseline.
        #[test]
        fn a_collection_over_the_cap_shows_its_counts_and_takes_its_new_baseline() {
            let r = repo();
            let hints = tempfile::tempdir().unwrap();
            let s = session("sess-cap2", hints.path());
            first_call(&r, &s);
            for i in 0..200 {
                r.entry_with(
                    "k",
                    &format!("e{i:03}"),
                    &format!("Title number {i:03}"),
                    "open",
                    "2026-11-12",
                    false,
                );
            }
            r.entry_with("k", "one", "First, reworded", "open", "2026-11-10", false);
            let out = ask(&r, &s, &[], false);
            assert!(
                out.stdout
                    .contains("\nk/k  +200 ~1  codescout box k/k list\n"),
                "{out:?}"
            );
            assert!(!out.stdout.contains("e001"), "no entry line: {out:?}");
            assert!(!out.stdout.contains("more collections"), "{out:?}");
            assert!(out.stdout.len() <= chg::CHANGES_CAP, "{}", out.stdout.len());
            let next = ask(&r, &s, &[], false);
            assert!(next.stdout.starts_with("no changes since "), "{next:?}");
        }

        // mutation: apply the cap to `changes` only, not to `--since`.
        #[test]
        fn since_caps_its_answer_and_stores_nothing() {
            let r = repo();
            let hints = tempfile::tempdir().unwrap();
            let s = session("sess-cap3", hints.path());
            first_call(&r, &s);
            many_collections(&r, 120);
            let before = std::fs::read(chg::seen_path(r.path(), "sess-cap3").unwrap()).unwrap();
            let out = ask(&r, &s, &["--since", "2026-11-01"], false);
            assert_eq!(out.code, 0, "{out:?}");
            let lines: Vec<&str> = out.stdout.lines().collect();
            let trailer = lines[lines.len() - 2];
            assert!(
                trailer.contains(" more collections changed (")
                    && trailer.ends_with("): narrow the date"),
                "{out:?}"
            );
            assert!(
                lines[lines.len() - 1].starts_with("note: --since"),
                "the note stays last: {out:?}"
            );
            let body_len: usize = lines[..lines.len() - 2].iter().map(|l| l.len() + 1).sum();
            assert!(body_len <= chg::CHANGES_CAP, "{body_len}");
            let after = std::fs::read(chg::seen_path(r.path(), "sess-cap3").unwrap()).unwrap();
            assert_eq!(before, after, "--since stores nothing");
        }

        // mutation: leave `more` out of the JSON answer, or cap the JSON separately.
        #[test]
        fn the_json_answer_applies_the_same_cap_and_says_what_it_left_out() {
            let r = repo();
            let hints = tempfile::tempdir().unwrap();
            let s = session("sess-cap4", hints.path());
            first_call(&r, &s);
            let all = many_collections(&r, 120);
            let v = parse(&ask(&r, &s, &[], true));
            let shown = v["changed"].as_array().unwrap().len();
            let more = &v["more"];
            assert!(
                shown > 0 && more["collections"].as_u64().unwrap() > 0,
                "{v}"
            );
            assert_eq!(shown as u64 + more["collections"].as_u64().unwrap(), 120);
            assert_eq!(more["entries"], more["collections"], "one entry each");
            assert_eq!(v["changed"][0]["address"], all[0].as_str());
            // The rest of the collections come next, and nothing is left out then.
            let next = parse(&ask(&r, &s, &[], true));
            assert_eq!(
                next["changed"].as_array().unwrap().len(),
                120 - shown,
                "{next}"
            );
            assert!(next.get("more").is_none(), "{next}");
            assert_eq!(next["changed"][0]["address"], all[shown].as_str());
            let quiet = parse(&ask(&r, &s, &["--since", "2027-01-01"], true));
            assert!(quiet.get("more").is_none(), "{quiet}");
        }

        // mutation: a collection over the cap prints no counts in JSON.
        #[test]
        fn a_collection_over_the_cap_has_counts_in_json() {
            let r = repo();
            let hints = tempfile::tempdir().unwrap();
            let s = session("sess-cap5", hints.path());
            first_call(&r, &s);
            for i in 0..200 {
                r.entry_with(
                    "k",
                    &format!("e{i:03}"),
                    &format!("Title number {i:03}"),
                    "open",
                    "2026-11-12",
                    false,
                );
            }
            let v = parse(&ask(&r, &s, &[], true));
            assert_eq!(
                v["changed"],
                json!([{
                    "address": "k/k",
                    "new_collection": false,
                    "counts": {"added": 200, "edited": 0, "moved": 0, "gone": 0}
                }]),
                "{v}"
            );
            assert!(v.get("more").is_none(), "{v}");
        }

        /// The pre-baseline state of the cut tests: the entries `m00` to `m29` of `m/m`, `n00` to `n09` of
        /// `n/n`, and the empty collection `a/a`.
        fn paged_repo() -> Repo {
            let r = repo();
            for (key, count) in [("a", 0), ("m", 30), ("n", 10)] {
                r.ledger(key);
                for i in 0..count {
                    r.entry_with(
                        key,
                        &format!("{key}{i:02}"),
                        &format!("Entry {key}{i:02}"),
                        "open",
                        "2026-11-10",
                        false,
                    );
                }
            }
            r
        }

        /// 85 new entries in `a/a`: the collection that takes most of a page (about 3,000 bytes).
        fn fill_a(r: &Repo) {
            for i in 0..85 {
                r.entry_with(
                    "a",
                    &format!("x{i:03}"),
                    &format!("Title number {i:03}"),
                    "open",
                    "2026-11-12",
                    false,
                );
            }
        }

        // mutation: count a collection that does not fit the rest of the page, though it fits a page.
        #[test]
        fn a_collection_that_fits_the_next_page_is_cut_and_not_reduced_to_its_counts() {
            let r = paged_repo();
            let hints = tempfile::tempdir().unwrap();
            let s = session("sess-page1", hints.path());
            first_call(&r, &s);
            fill_a(&r);
            // 30 changes of `m/m`: about 1,100 bytes, more than the rest of the page, less than a page.
            for i in 0..30 {
                r.entry_with(
                    "m",
                    &format!("y{i:03}"),
                    &format!("Added entry {i:03}"),
                    "open",
                    "2026-11-12",
                    false,
                );
            }
            let out = ask(&r, &s, &[], false);
            assert_eq!(listed(&out.stdout), ["a/a"], "{out:?}");
            assert!(
                out.stdout.contains("  + x084  f  open"),
                "a/a is whole: {out:?}"
            );
            assert!(
                !out.stdout.contains("m/m"),
                "m/m is not even counted: {out:?}"
            );
            assert!(
                out.stdout
                    .ends_with("1 more collection changed (30 entries): run changes again\n"),
                "{out:?}"
            );
            let stored = chg::load(r.path(), "sess-page1").unwrap();
            assert_eq!(
                stored.collections["m/m"].len(),
                30,
                "m/m keeps its old rows: {:?}",
                stored.collections["m/m"].keys().collect::<Vec<_>>()
            );
            assert_eq!(stored.collections["a/a"].len(), 85);
            let next = ask(&r, &s, &[], false);
            assert_eq!(listed(&next.stdout), ["m/m"], "{next:?}");
            assert_eq!(
                next.stdout.matches("  + y").count(),
                30,
                "the entries of m/m show whole: {next:?}"
            );
            assert!(!next.stdout.contains("more collection"), "{next:?}");
        }

        // mutation: make the restore of a cut collection (`kept.insert` of its old rows) a no-op, or
        // return a wrong entry count from `entries_of`.
        #[test]
        fn a_cut_collection_that_was_known_shows_its_edits_and_moves_next_and_is_counted_by_entries(
        ) {
            let r = paged_repo();
            let hints = tempfile::tempdir().unwrap();
            let text = session("sess-page2", hints.path());
            let json_session = session("sess-page2j", hints.path());
            first_call(&r, &text);
            first_call(&r, &json_session);
            fill_a(&r);
            // `m/m`: 20 edits and 10 moves; `n/n`: 10 edits. Both are known collections, and neither
            // fits the rest of the page.
            for i in 0..20 {
                r.entry_with(
                    "m",
                    &format!("m{i:02}"),
                    &format!("Reworded m{i:02}"),
                    "open",
                    "2026-11-10",
                    false,
                );
            }
            for i in 20..30 {
                r.entry_with(
                    "m",
                    &format!("m{i:02}"),
                    &format!("Entry m{i:02}"),
                    "fixed",
                    "2026-11-12",
                    false,
                );
            }
            for i in 0..10 {
                r.entry_with(
                    "n",
                    &format!("n{i:02}"),
                    &format!("Reworded n{i:02}"),
                    "open",
                    "2026-11-10",
                    false,
                );
            }
            let out = ask(&r, &text, &[], false);
            assert_eq!(listed(&out.stdout), ["a/a"], "{out:?}");
            assert!(
                out.stdout
                    .ends_with("2 more collections changed (40 entries): run changes again\n"),
                "the trailer counts the changed entries of ordinary collections: {out:?}"
            );
            let v = parse(&ask(&r, &json_session, &[], true));
            assert_eq!(v["more"], json!({"collections": 2, "entries": 40}), "{v}");
            // The next call shows the edits and the moves, and nothing was lost.
            let next = ask(&r, &text, &[], false);
            assert_eq!(listed(&next.stdout), ["m/m", "n/n"], "{next:?}");
            assert_eq!(next.stdout.matches("  ~ ").count(), 30, "{next:?}");
            assert_eq!(next.stdout.matches("  > ").count(), 10, "{next:?}");
            assert!(
                next.stdout
                    .contains("  ~ m00  f  open  Reworded m00  edited\n"),
                "{next:?}"
            );
            assert!(
                next.stdout
                    .contains("  > m20  f  fixed  Entry m20  was open\n"),
                "{next:?}"
            );
            assert!(!next.stdout.contains("more collection"), "{next:?}");
            let last = ask(&r, &text, &[], false);
            assert!(last.stdout.starts_with("no changes since "), "{last:?}");
        }

        #[test]
        fn a_call_without_a_session_id_refuses_in_one_line() {
            let r = repo();
            let reason = "no session id (CLAUDE_CODE_SESSION_ID, CODEX_SESSION_ID or ANTIGRAVITY_CONVERSATION_ID): changes compares with what this session last saw, and this call has none";
            let hints = tempfile::tempdir().unwrap();
            let none = Session {
                id: None,
                hints_dir: Some(hints.path().to_path_buf()),
            };
            let out = ask(&r, &none, &[], false);
            assert_eq!(out.code, 2, "{out:?}");
            assert_eq!(out.stdout, format!("NOT DONE — {reason}\n"));
            let out = ask(&r, &none, &[], true);
            assert_eq!(out.code, 2, "{out:?}");
            assert_eq!(parse(&out), json!({"done": false, "not_done": reason}));
            // A Codex root is no usable id either.
            let codex = session("_codex-abc", hints.path());
            let out = ask(&r, &codex, &[], false);
            assert_eq!(out.code, 2, "{out:?}");
            assert_eq!(out.stdout, format!("NOT DONE — {reason}\n"));
            assert!(
                !r.path().join(chg::SEEN_DIR).exists(),
                "a refusal writes nothing"
            );
        }

        #[test]
        fn changes_without_a_session_id_refuses_but_since_works() {
            let r = repo();
            let none = Session::none();
            let refused = ask(&r, &none, &[], false);
            assert_eq!(refused.code, 2, "{refused:?}");
            let since = ask(&r, &none, &["--since", "2026-11-11"], false);
            assert_eq!(since.code, 0, "{since:?}");
            assert!(since.stdout.contains("+ two  f  open  Second"), "{since:?}");
            assert!(!since.stdout.contains("+ one  "), "{since:?}");
        }

        #[test]
        fn a_corrupt_state_file_restarts_the_baseline_and_says_so() {
            let r = repo();
            let hints = tempfile::tempdir().unwrap();
            let s = session("sess-c4", hints.path());
            let path = chg::seen_path(r.path(), "sess-c4").unwrap();
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(&path, "{ not json").unwrap();
            first_call(&r, &s);
            assert_eq!(
                std::fs::read_to_string(&path).unwrap(),
                "{ not json",
                "the first call leaves an unreadable file for `changes` to report"
            );
            let out = ask(&r, &s, &[], false);
            assert_eq!(out.code, 0, "{out:?}");
            assert_eq!(
                out.stdout.lines().next(),
                Some("baseline restarted: the state file could not be read"),
                "{out:?}"
            );
            assert!(!out.stdout.contains("  + "), "nothing is listed: {out:?}");
            assert!(
                chg::load(r.path(), "sess-c4").is_some(),
                "a baseline is stored"
            );
            let next = ask(&r, &s, &[], false);
            assert!(next.stdout.starts_with("no changes since "), "{next:?}");
        }

        #[test]
        fn a_session_with_no_file_takes_a_baseline_and_says_so() {
            let r = repo();
            let hints = tempfile::tempdir().unwrap();
            let s = session("sess-c4b", hints.path());
            let out = ask(&r, &s, &[], false);
            assert_eq!(out.code, 0, "{out:?}");
            assert!(out.stdout.starts_with("baseline taken: "), "{out:?}");
            assert!(chg::load(r.path(), "sess-c4b").is_some());
        }

        #[test]
        fn a_key_less_changes_does_not_read_a_box_named_changes_as_a_box() {
            let r = repo();
            r.ledger("changes");
            r.entry_with("changes", "mine", "Mine", "open", "2026-11-10", false);
            let hints = tempfile::tempdir().unwrap();
            let s = session("sess-c5", hints.path());
            first_call(&r, &s);
            let out = ask(&r, &s, &[], false);
            assert!(
                out.stdout.starts_with("no changes since "),
                "the reserved key wins: {out:?}"
            );
            assert!(!out.stdout.contains("The readme body."), "{out:?}");
            // The box is a finding of `check`, which names the reserved word.
            let found =
                crate::cli::boxes::check::findings(&RepoGraph::new(r.path()), "changes").unwrap();
            assert_eq!(found.reserved_key.as_deref(), Some("changes"), "{found:?}");
        }

        #[test]
        fn an_empty_answer_names_its_scope() {
            let r = repo();
            let hints = tempfile::tempdir().unwrap();
            let s = session("sess-c6", hints.path());
            chg::store(
                r.path(),
                "sess-c6",
                &chg::Stored::new(
                    "2026-12-15T06:12:03Z".into(),
                    chg::read_boxes(r.path()).snapshot,
                ),
            )
            .unwrap();
            let out = ask(&r, &s, &[], false);
            assert_eq!(
                out.stdout,
                "no changes since 2026-12-15T06:12:03Z (1 collection, 2 entries; 0 unread)\n"
            );
            // The answer moved the baseline: the next one is since that time.
            let taken = chg::load(r.path(), "sess-c6").unwrap().taken;
            assert_ne!(taken, "2026-12-15T06:12:03Z");
            let v = parse(&ask(&r, &s, &[], true));
            assert_eq!(v["since"], taken, "{v}");
            assert_eq!(
                (&v["collections"], &v["entries"], &v["unread"]),
                (&json!(1), &json!(2), &json!(0))
            );
            assert_eq!(v["changed"], json!([]));
        }

        #[test]
        fn an_unreadable_entry_is_neither_gone_nor_changed() {
            let r = repo();
            let hints = tempfile::tempdir().unwrap();
            let s = session("sess-c7", hints.path());
            first_call(&r, &s);
            // Bytes that are no UTF-8: the file cannot be read now.
            let mut bad = std::fs::read(r.path().join("docs/boxes/k/k/two.md")).unwrap();
            bad.extend_from_slice(&[0xff, 0xfe]);
            std::fs::write(r.path().join("docs/boxes/k/k/two.md"), bad).unwrap();
            r.entry_with("k", "three", "Third", "open", "2026-11-12", false);
            let out = ask(&r, &s, &[], false);
            assert!(out.stdout.contains("+ three  f  open  Third"), "{out:?}");
            assert!(
                !out.stdout.contains("two"),
                "two is neither gone nor changed: {out:?}"
            );
            assert!(out.stdout.contains("1 unread"), "{out:?}");
            let stored = chg::load(r.path(), "sess-c7").unwrap();
            assert_eq!(
                stored.collections["k/k"].keys().collect::<Vec<_>>(),
                ["one", "three", "two"],
                "the old row of the unread entry is kept"
            );
            let next = ask(&r, &s, &[], false);
            assert!(next.stdout.starts_with("no changes since "), "{next:?}");
            assert!(next.stdout.contains("1 unread"), "{next:?}");
        }

        #[test]
        fn a_collection_that_did_not_load_keeps_its_old_baseline_and_is_named() {
            let r = repo();
            r.ledger("m");
            r.entry_with("m", "a", "A", "open", "2026-11-10", false);
            let hints = tempfile::tempdir().unwrap();
            let s = session("sess-c8", hints.path());
            first_call(&r, &s);
            r.write(
                "docs/boxes/m/m/readme.md",
                "---\ntitle: [unclosed\nlifetime: ledger\n---\nbody\n",
            );
            r.entry_with("k", "three", "Third", "open", "2026-11-12", false);
            let out = ask(&r, &s, &[], false);
            assert!(out.stdout.contains("+ three  f  open  Third"), "{out:?}");
            assert!(!out.stdout.contains("gone"), "m/m is not gone: {out:?}");
            assert!(
                out.stdout.contains("1 collection did not load: m/m"),
                "{out:?}"
            );
            let stored = chg::load(r.path(), "sess-c8").unwrap();
            assert_eq!(
                stored.collections["m/m"].keys().collect::<Vec<_>>(),
                ["a"],
                "the collection keeps its old rows"
            );
            let json = parse(&ask(&r, &s, &[], true));
            assert_eq!(json["unloaded"][0]["address"], "m/m", "{json}");
        }

        #[test]
        fn since_lists_entries_by_date_and_stores_nothing() {
            let r = repo();
            r.entry_with("k", "late", "Late one", "open", "2026-12-01", false);
            // An old entry that moved to another status late.
            r.write(
                "docs/boxes/k/k/moved.md",
                "---\nentry_kind: f\ntitle: Moved late\nstatus: fixed\nstatus_since: 2026-12-03\ncreated: 2026-10-01\n---\n",
            );
            let hints = tempfile::tempdir().unwrap();
            let s = session("sess-c9", hints.path());
            first_call(&r, &s);
            let before = std::fs::read(chg::seen_path(r.path(), "sess-c9").unwrap()).unwrap();
            let out = ask(&r, &s, &["--since", "2026-11-20"], false);
            assert_eq!(out.code, 0, "{out:?}");
            let lines: Vec<&str> = out.stdout.lines().collect();
            assert!(lines[0].starts_with("since 2026-11-20 "), "{out:?}");
            assert!(lines.contains(&"k/k"), "{out:?}");
            assert!(lines.contains(&"  + late  f  open  Late one"), "{out:?}");
            assert!(
                lines.contains(&"  + moved  f  fixed  Moved late"),
                "{out:?}"
            );
            assert!(!out.stdout.contains("First"), "{out:?}");
            assert!(
                lines.last().unwrap().contains("body edit"),
                "the last line says that a body edit is invisible: {out:?}"
            );
            let after = std::fs::read(chg::seen_path(r.path(), "sess-c9").unwrap()).unwrap();
            assert_eq!(before, after, "nothing is stored");
            // `--since=DATE` is the same call.
            let eq = ask(&r, &s, &["--since=2026-11-20"], false);
            assert_eq!(eq.stdout, out.stdout);
            let v = parse(&ask(&r, &s, &["--since", "2026-11-20"], true));
            assert_eq!(v["since"], "2026-11-20", "{v}");
            assert_eq!(v["changed"][0]["changes"][0]["op"], "added", "{v}");
            // A date that is none is a refusal that names the form.
            let bad = ask(&r, &s, &["--since", "yesterday"], false);
            assert_eq!(bad.code, 2, "{bad:?}");
            assert!(bad.stdout.contains("YYYY-MM-DD"), "{bad:?}");
            let missing = ask(&r, &s, &["--since"], false);
            assert_eq!(missing.code, 2, "{missing:?}");
            assert!(missing.stdout.contains("YYYY-MM-DD"), "{missing:?}");
        }

        #[test]
        fn a_stray_argument_is_refused_with_the_usage_line() {
            let r = repo();
            let hints = tempfile::tempdir().unwrap();
            let s = session("sess-c10", hints.path());
            let out = ask(&r, &s, &["everything"], false);
            assert_eq!(out.code, 2, "{out:?}");
            assert!(
                out.stdout
                    .contains("codescout box changes [--since YYYY-MM-DD]"),
                "{out:?}"
            );
        }

        #[test]
        fn every_spelling_of_the_help_of_changes_prints_the_one_usage_block() {
            let r = repo();
            let hints = tempfile::tempdir().unwrap();
            let s = session("sess-c11", hints.path());
            first_call(&r, &s);
            let forms: [(Option<&str>, Option<&str>, &[&str]); 4] = [
                (Some("changes"), Some("--help"), &[]),
                (Some("changes"), Some("-h"), &[]),
                (Some("changes"), Some("--since"), &["2026-01-01", "--help"]),
                (Some("help"), Some("changes"), &[]),
            ];
            for (key, verb, rest) in forms {
                let out = call_in(&r, &s, key, verb, rest, false);
                assert_eq!(out.code, 0, "{key:?} {verb:?}: {out:?}");
                assert!(
                    out.stdout.ends_with(chg::USAGE),
                    "{key:?} {verb:?}: {out:?}"
                );
            }
            assert!(
                !r.path().join(chg::SEEN_DIR).join("sess-c11.json").exists()
                    || chg::load(r.path(), "sess-c11").is_some(),
                "help moves nothing"
            );
            let json = call_in(&r, &s, Some("changes"), Some("--help"), &["--json"], false);
            assert_eq!(parse(&json)["help"], chg::USAGE, "{json:?}");
            assert_eq!(
                core::help_text(r.path(), None, Some("changes")).unwrap(),
                chg::USAGE
            );
            assert!(core::ROOT_HELP.contains("codescout box changes"));
        }

        #[test]
        fn the_usage_row_of_changes_names_the_verb_and_not_the_json_flag() {
            let row = |verb: Option<&str>, rest: &[&str]| {
                usage_input(&args_of(Some("changes"), verb, rest, false)).unwrap()
            };
            assert_eq!(
                row(None, &[]),
                json!({"key": null, "verb": "changes", "args": []})
            );
            assert_eq!(
                row(Some("--since"), &["2026-12-01", "--json"]),
                json!({"key": null, "verb": "changes", "args": ["--since", "2026-12-01"]})
            );
            assert_eq!(
                row(Some("--help"), &[]),
                json!({"key": null, "verb": "help", "args": ["changes"]})
            );
        }

        #[test]
        fn ensure_baseline_leaves_an_unparsable_file_alone() {
            let r = repo();
            let hints = tempfile::tempdir().unwrap();
            let s = session("sess-c12", hints.path());
            let path = chg::seen_path(r.path(), "sess-c12").unwrap();
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(&path, "garbage").unwrap();
            first_call(&r, &s);
            assert_eq!(std::fs::read_to_string(&path).unwrap(), "garbage");
            // A valid file is left alone too: only `changes` moves it.
            let kept = chg::Stored::new("2026-01-01T00:00:00Z".into(), chg::Snapshot::new());
            chg::store(r.path(), "sess-c12", &kept).unwrap();
            first_call(&r, &s);
            assert_eq!(chg::load(r.path(), "sess-c12"), Some(kept));
        }

        #[test]
        fn ensure_baseline_writes_nothing_without_a_usable_session() {
            let r = repo();
            let hints = tempfile::tempdir().unwrap();
            first_call(&r, &Session::none());
            first_call(&r, &session("_codex-abc", hints.path()));
            first_call(&r, &session("../escape", hints.path()));
            assert!(!r.path().join(chg::SEEN_DIR).exists());
            assert!(!r.path().join(".codescout/escape.json").exists());
        }

        #[test]
        fn ensure_baseline_does_nothing_for_a_scratch_call() {
            let r = repo();
            let hints = tempfile::tempdir().unwrap();
            let s = session("sess-c13", hints.path());
            let scratch = args_of(Some("scratch"), Some("add"), &["--title", "t"], false);
            chg::ensure_baseline(&scratch, r.path(), &s);
            assert!(
                !r.path().join(chg::SEEN_DIR).exists(),
                "a scratch call leaves no file and no folder"
            );
            // The next call that is no scratch call takes the baseline.
            first_call(&r, &s);
            assert!(chg::load(r.path(), "sess-c13").is_some());
        }

        // The call in `run` is process-level; this pins that it is there and where.
        #[test]
        fn run_takes_the_baseline_before_any_verb_runs() {
            let source = include_str!("mod.rs");
            let run = &source[source.find("pub async fn run(").unwrap()..];
            let run = &run[..run.find("#[cfg(test)]").unwrap()];
            let baseline = run
                .find("changes::ensure_baseline(")
                .expect("run takes the baseline");
            let first_verb = run.find("let mut done = ").expect("run dispatches");
            assert!(baseline < first_verb);
        }
    }

    /// The verb slot end to end: a status word, a read word, a readme word or an entry key in the
    /// place of the verb, through `moved`, the dispatch and the note `run` adds.
    mod verb_slot_e2e {
        use super::*;
        use crate::cli::boxes::verb_slot::{README_WORDS, READ_WORDS};
        use crate::librarian::derived::testkit::{git, opted_in};

        /// A legacy ledger with a status of each class and an alias of each: `done` names the
        /// terminal `fixed`, `parked` the open `taken`.
        const L: &str = "---\ntitle: L\nlifetime: ledger\nentry_kinds: [f]\nstatuses: {open: open, taken: open, fixed: terminal, dropped: terminal}\ninitial_status: open\nstatus_aliases: {done: fixed, parked: taken}\n---\nThe readme body.\n";
        const ALPHA: &str = "2026-12-01-alpha";
        const BETA: &str = "2026-12-01-beta";
        const GONE: &str = "2026-11-01-gone";

        fn entry_text(status: &str, archived: bool) -> String {
            let archived = if archived {
                "archived: 2026-11-02\n"
            } else {
                ""
            };
            format!(
                "---\nentry_kind: f\ntitle: An entry\nstatus: {status}\nstatus_since: 2026-11-01\ncreated: 2026-11-01\n{archived}---\nIts body.\n"
            )
        }

        /// An opted-in checkout with the box `l`, whose one collection has the readme `readme`, two
        /// open entries and an archived one, all committed.
        fn checkout(readme: &str) -> (tempfile::TempDir, PathBuf) {
            let open = entry_text("open", false);
            let gone = entry_text("fixed", true);
            opted_in(&[
                ("docs/boxes/l/readme.md", "---\nkind: box\ntitle: l\n---\n"),
                ("docs/boxes/l/l/readme.md", readme),
                (&format!("docs/boxes/l/l/{ALPHA}.md"), &open),
                (&format!("docs/boxes/l/l/{BETA}.md"), &open),
                (&format!("docs/boxes/l/l/{GONE}.md"), &gone),
            ])
        }

        /// One call of `box l <verb> <rest>` as `run` dispatches it, with the note `run` adds for a
        /// rewrite, and the input of the usage row `run` writes for it. The binary does not exist:
        /// a verb the collection lacks is refused before any binary would run.
        async fn noted(root: &Path, verb: Option<&str>, rest: &[&str]) -> (Outcome, Value) {
            let mut args = args_of(Some("l"), verb, rest, false);
            args.project = Some(root.to_path_buf());
            // The parser takes a `--json` right after the key as the call's flag.
            if verb.is_none() && rest == ["--json"] {
                args.args.clear();
                args.json = true;
            }
            let session = Session::none();
            let (args, reading) = moved(args, root);
            let done = if is_write(&args) {
                write_run(&args, root, &session).await
            } else {
                let exe = root.join("no-such-codescout");
                evaluate_run(&args, root, today(), Ok(&exe), &session)
            };
            let row = usage_input(&args).expect("a usage row");
            (with_reading(done.outcome, reading, wants_json(&args)), row)
        }

        fn note_lines(stdout: &str) -> Vec<&str> {
            stdout.lines().filter(|l| l.starts_with("note: ")).collect()
        }

        /// What a write could change: git's view of the checkout and every file of the collection.
        fn state(root: &Path) -> String {
            let mut out = git(root, &["status", "--porcelain", "--untracked-files=all"]);
            let dir = root.join("docs/boxes/l/l");
            let mut files: Vec<PathBuf> = std::fs::read_dir(&dir)
                .unwrap()
                .flatten()
                .map(|e| e.path())
                .collect();
            files.sort();
            for f in files.iter().filter(|f| f.is_file()) {
                out.push_str(&format!(
                    "{}\n{}",
                    f.display(),
                    std::fs::read_to_string(f).unwrap()
                ));
            }
            out
        }

        fn status_of(root: &Path, key: &str) -> String {
            let text =
                std::fs::read_to_string(root.join(format!("docs/boxes/l/l/{key}.md"))).unwrap();
            text.lines()
                .find_map(|l| l.strip_prefix("status: "))
                .unwrap()
                .to_string()
        }

        /// The answer to a verb the collection does not have, for `verb`: the refusal a call
        /// that the verb slot leaves alone gets, built from a word that is nothing.
        async fn no_such_verb(root: &Path, verb: &str, rest: &[&str]) -> String {
            let (out, _) = noted(root, Some("zzzq"), rest).await;
            assert_eq!(out.code, 2, "{}", out.stdout);
            out.stdout.replace("zzzq", verb)
        }

        /// A call the verb slot leaves alone: refused as before, no note, nothing written, and its
        /// row names the verb as typed.
        async fn left_alone(root: &Path, verb: &str, rest: &[&str]) {
            let want = no_such_verb(root, verb, rest).await;
            let before = state(root);
            let (out, row) = noted(root, Some(verb), rest).await;
            assert_eq!(out.code, 2, "{verb}: {}", out.stdout);
            assert_eq!(out.stdout, want, "{verb}");
            assert!(out.stdout.contains(&format!("{verb:?}")), "{}", out.stdout);
            assert!(note_lines(&out.stdout).is_empty(), "{}", out.stdout);
            assert_eq!(state(root), before, "{verb}: nothing written");
            assert_eq!(row["verb"], verb, "{row}");
        }

        /// A status word with an entry closes it: one note, the `--json` notes, the row of `close`.
        async fn closes(root: &Path, verb: &str, status: &str) {
            let (out, row) = noted(root, Some(verb), &[ALPHA]).await;
            assert_eq!(out.code, 0, "{}", out.stdout);
            let said = format!("read `{verb}` as `close {ALPHA} {status}`");
            assert_eq!(note_lines(&out.stdout), [format!("note: {said}")]);
            assert_eq!(row["verb"], "close", "{row}");
            assert_eq!(row["args"], json!([ALPHA, status]), "{row}");
            assert_eq!(status_of(root, ALPHA), status);

            let (out, row) = noted(root, Some(verb), &[BETA, "--json"]).await;
            assert_eq!(out.code, 0, "{}", out.stdout);
            let v = parse(&out);
            assert_eq!(v["done"], true, "{v}");
            assert_eq!(v["key"], BETA, "{v}");
            let said = format!("read `{verb}` as `close {BETA} {status}`");
            assert_eq!(v["notes"], json!([said]), "{v}");
            assert_eq!(row["verb"], "close", "{row}");
            assert_eq!(status_of(root, BETA), status);

            // `close` still refuses a closed entry and a missing one, with its own refusal and the
            // note, and writes nothing.
            for (key, why) in [
                (
                    ALPHA,
                    format!("the entry {ALPHA} is closed already: its status is `{status}`"),
                ),
                ("2026-12-09-nowhere", "2026-12-09-nowhere".to_string()),
            ] {
                let before = state(root);
                let (refused, _) = noted(root, Some("close"), &[key, status]).await;
                assert_eq!(refused.code, 2, "{key}: {}", refused.stdout);
                assert!(refused.stdout.contains(&why), "{key}: {}", refused.stdout);
                let (out, _) = noted(root, Some(verb), &[key]).await;
                assert_eq!(out.code, 2, "{key}: {}", out.stdout);
                let said = format!("read `{verb}` as `close {key} {status}`");
                assert_eq!(out.stdout, format!("{}note: {said}\n", refused.stdout));
                assert_eq!(state(root), before, "{key}: nothing written");
            }
        }

        // mutation: the status is not put after the entry, or the row keeps the typed verb.
        #[tokio::test]
        async fn a_terminal_status_as_the_verb_becomes_close() {
            let (_tmp, root) = checkout(L);
            closes(&root, "fixed", "fixed").await;
        }

        // mutation: the alias is written as the status.
        #[tokio::test]
        async fn an_alias_as_the_verb_becomes_close_with_its_status() {
            let (_tmp, root) = checkout(L);
            closes(&root, "done", "fixed").await;
        }

        // The scratch tests drive `moved` and `scratch::entry_key_as_show` as `run` does; `run` is
        // process-level, so this pins that it reads the entry key after `moved` and before the
        // verb is read for the row. mutation: drop the call, or move it after the row's input.
        #[test]
        fn run_reads_a_scratch_entry_key_after_moved_and_before_the_row() {
            let source = include_str!("mod.rs");
            let run = &source[source.find("pub async fn run(").unwrap()..];
            let run = &run[..run.find("#[cfg(test)]").unwrap()];
            let at = |needle: &str| run.find(needle).unwrap_or_else(|| panic!("{needle}"));
            let moved = at("moved(args, &cwd)");
            let entry_key = at("scratch::entry_key_as_show(args, &cwd, &session)");
            assert!(moved < entry_key);
            assert!(entry_key < at("is_read_only_json(&args)"));
            assert!(entry_key < at("usage_input(&args)"));
        }

        // `alpha` names ALPHA in `close` (a key that holds it), and the words after it would be
        // the reason: two readings of what the words mean, so nothing is written.
        // mutation: rule 1 takes the first word after the status and keeps the rest.
        #[tokio::test]
        async fn a_status_verb_with_more_words_after_the_entry_is_left_alone() {
            let (_tmp, root) = checkout(L);
            for verb in ["fixed", "done"] {
                left_alone(&root, verb, &["alpha", "lexer", "bug"]).await;
                left_alone(&root, verb, &[ALPHA, "lexer", "bug"]).await;
                // `close` drops `--json` and reads the words left as the reason, and takes
                // `--encoded` and `--hidden` with no value: past the one form, nothing is read.
                for rest in [
                    &["alpha", "--json", "lexer", "bug"][..],
                    &["alpha", "--encoded"],
                    &["alpha", "--hidden"],
                    &["alpha", "--reason", "the", "parser"],
                    &["alpha", "--text", "reason", "-", "extra"],
                ] {
                    left_alone(&root, verb, rest).await;
                }
            }
            assert_eq!(status_of(&root, ALPHA), "open");
        }

        // A JSON object after the entry is a form `close <entry> <status>` reads: its reason
        // is written. One that names another status is not written as either status.
        #[tokio::test]
        async fn a_status_verb_with_a_json_object_after_the_entry_closes_with_its_reason() {
            let (_tmp, root) = checkout(L);
            let (out, row) = noted(&root, Some("fixed"), &[ALPHA, r#"{"text":"the why"}"#]).await;
            assert_eq!(out.code, 0, "{}", out.stdout);
            let said = format!("note: read `fixed` as `close {ALPHA} fixed`");
            assert_eq!(note_lines(&out.stdout), [said]);
            assert_eq!(row["verb"], "close", "{row}");
            assert_eq!(status_of(&root, ALPHA), "fixed");
            let text =
                std::fs::read_to_string(root.join(format!("docs/boxes/l/l/{ALPHA}.md"))).unwrap();
            assert!(text.contains("the why"), "{text}");

            let before = state(&root);
            let (out, _) = noted(&root, Some("fixed"), &[BETA, r#"{"status":"dropped"}"#]).await;
            assert_eq!(out.code, 2, "{}", out.stdout);
            assert_eq!(state(&root), before, "nothing written");
        }

        /// One call of `box l <verb> <rest>` whose `close` reads `stdin`: `moved`, then `close` as
        /// `write` runs it with `stdin` in the place of the process's stdin, and the note `run`
        /// adds. A call the verb slot leaves alone goes through [`noted`].
        async fn closed_with(root: &Path, verb: &str, rest: &[&str], stdin: &str) -> Outcome {
            let mut args = args_of(Some("l"), Some(verb), rest, false);
            args.project = Some(root.to_path_buf());
            let (args, reading) = moved(args, root);
            if args.verb.as_deref() != Some("close") {
                return noted(root, Some(verb), rest).await.0;
            }
            let json = wants_json(&args);
            let (words, _) = read::without_json(&args.args, json);
            let out = write::close(
                root,
                "l",
                &words,
                json,
                &mut stdin.as_bytes(),
                &mut String::new(),
                &record::Recorder::none(),
            )
            .await
            .unwrap_or_else(|e| not_done(json, &one_line(&e)));
            with_reading(out, reading, json)
        }

        // `close` reads `--text -` (stdin) and a lone text as its reason in one way, so a status
        // verb reads both: two notes, one of each repair.
        // mutation: `one_form` takes only `--text <field> <source>`.
        #[tokio::test]
        async fn a_status_verb_with_a_one_argument_text_closes_with_its_reason() {
            let (_tmp, root) = checkout(L);
            let closed = |key: &str| {
                std::fs::read_to_string(root.join(format!("docs/boxes/l/l/{key}.md"))).unwrap()
            };
            let out = closed_with(&root, "fixed", &["alpha", "--text", "-"], "the why\n").await;
            assert_eq!(out.code, 0, "{}", out.stdout);
            assert_eq!(
                note_lines(&out.stdout),
                [
                    "note: read `--text -` as `--text reason -`",
                    "note: read `fixed` as `close alpha fixed`",
                ],
                "{}",
                out.stdout
            );
            assert_eq!(status_of(&root, ALPHA), "fixed");
            assert!(
                closed(ALPHA).ends_with("## Closed\n\nthe why\n"),
                "{}",
                closed(ALPHA)
            );

            let out = closed_with(&root, "done", &[BETA, "--text", "the why", "--json"], "").await;
            assert_eq!(out.code, 0, "{}", out.stdout);
            let v = parse(&out);
            assert_eq!(v["done"], true, "{v}");
            assert_eq!(v["key"], BETA, "{v}");
            assert_eq!(
                v["notes"],
                json!([
                    "read `--text <text>` as the reason; next time `--text reason -`",
                    format!("read `done` as `close {BETA} fixed`"),
                ]),
                "{v}"
            );
            assert_eq!(status_of(&root, BETA), "fixed");
            assert!(
                closed(BETA).ends_with("## Closed\n\nthe why\n"),
                "{}",
                closed(BETA)
            );
        }

        // A lone field name after `--text` is a form `close` refuses itself (two readings): the
        // status verb is read as `close`, whose refusal stands, with the note; nothing is written.
        // mutation: the verb slot reads the field name as the reason, or `close` takes it.
        #[tokio::test]
        async fn a_status_verb_with_a_lone_field_name_after_text_is_refused_by_close() {
            let (_tmp, root) = checkout(L);
            for json in [false, true] {
                let flag: &[&str] = if json { &["--json"] } else { &[] };
                let typed: Vec<&str> = ["alpha", "--text", "body"]
                    .iter()
                    .chain(flag)
                    .copied()
                    .collect();
                let as_close: Vec<&str> = ["alpha", "fixed", "--text", "body"]
                    .iter()
                    .chain(flag)
                    .copied()
                    .collect();
                let before = state(&root);
                let (refused, _) = noted(&root, Some("close"), &as_close).await;
                assert_eq!(refused.code, 2, "{}", refused.stdout);
                let (out, row) = noted(&root, Some("fixed"), &typed).await;
                assert_eq!(out.code, 2, "{json}: {}", out.stdout);
                if json {
                    let v = parse(&out);
                    let mut want: Value = serde_json::from_str(&refused.stdout).unwrap();
                    assert_eq!(want["done"], false, "{want}");
                    want["notes"] = json!(["read `fixed` as `close alpha fixed`"]);
                    assert_eq!(v, want);
                } else {
                    assert_eq!(
                        refused.stdout,
                        "NOT DONE — `--text body` has no source; give `--text reason -` and the text on stdin\n"
                    );
                    assert_eq!(
                        out.stdout,
                        format!(
                            "{}note: read `fixed` as `close alpha fixed`\n",
                            refused.stdout
                        )
                    );
                }
                assert_eq!(row["verb"], "close", "{row}");
                assert_eq!(state(&root), before, "{json}: nothing written");
            }
            assert_eq!(status_of(&root, ALPHA), "open");
        }

        // mutation: any status or alias becomes `close`.
        #[tokio::test]
        async fn a_non_terminal_status_as_the_verb_is_left_alone() {
            let (_tmp, root) = checkout(L);
            for verb in ["open", "taken", "parked"] {
                left_alone(&root, verb, &[ALPHA]).await;
            }
            assert_eq!(status_of(&root, ALPHA), "open");
        }

        /// `box l <verb> <rest>` answers as `box l show <shown>` does, plus the note `said`, in
        /// text and under `--json`, and its row is the row of `show`.
        async fn shows(root: &Path, verb: &str, rest: &[&str], shown: &[&str], said: &str) {
            let (want, _) = noted(root, Some("show"), shown).await;
            assert_eq!(want.code, 0, "{}", want.stdout);
            let (out, row) = noted(root, Some(verb), rest).await;
            assert_eq!(out.code, 0, "{verb}: {}", out.stdout);
            assert_eq!(
                out.stdout,
                format!("{}note: {said}\n", want.stdout),
                "{verb}"
            );
            assert_eq!(row["verb"], "show", "{row}");
            assert_eq!(row["args"], json!(shown), "{row}");

            let with_json = |words: &[&str]| -> Vec<String> {
                words
                    .iter()
                    .map(|w| w.to_string())
                    .chain(["--json".to_string()])
                    .collect()
            };
            let shown_json = with_json(shown);
            let shown_json: Vec<&str> = shown_json.iter().map(String::as_str).collect();
            let (want, _) = noted(root, Some("show"), &shown_json).await;
            let rest_json = with_json(rest);
            let rest_json: Vec<&str> = rest_json.iter().map(String::as_str).collect();
            let (out, _) = noted(root, Some(verb), &rest_json).await;
            assert_eq!(out.code, 0, "{verb}: {}", out.stdout);
            let mut want = parse(&want);
            assert!(want.get("notes").is_none(), "{want}");
            want["notes"] = json!([said]);
            assert_eq!(parse(&out), want, "{verb}");
        }

        // mutation: a key is matched by a part of it or by its title; or the key is not shown.
        #[tokio::test]
        async fn an_entry_key_as_the_verb_becomes_show() {
            let (_tmp, root) = checkout(L);
            let said = format!("read `{ALPHA}` as `show {ALPHA}`");
            shows(&root, ALPHA, &[], &[ALPHA], &said).await;
            shows(&root, ALPHA, &["--full"], &[ALPHA, "--full"], &said).await;
            for word in ["alpha", "2026-12-01-alp", "entry"] {
                left_alone(&root, word, &[]).await;
            }
        }

        // mutation: the archived entries are left out of the lookup.
        #[tokio::test]
        async fn an_archived_entry_key_as_the_verb_becomes_show() {
            let (_tmp, root) = checkout(L);
            let said = format!("read `{GONE}` as `show {GONE}`");
            shows(&root, GONE, &[], &[GONE], &said).await;
        }

        // mutation: a read word with no entry becomes `show`, or a word is left out.
        #[tokio::test]
        async fn a_read_word_becomes_show() {
            let (_tmp, root) = checkout(L);
            for word in READ_WORDS {
                let said = format!("read `{word}` as `show`");
                shows(&root, word, &[ALPHA], &[ALPHA], &said).await;
                left_alone(&root, word, &[]).await;
            }
        }

        // mutation: a readme word shows the readme file, or the `--json` of the call is dropped.
        #[tokio::test]
        async fn readme_as_the_verb_prints_the_collection_view() {
            let (_tmp, root) = checkout(L);
            for word in README_WORDS {
                let said = format!("read `{word}` as `codescout box l`");
                for json in [false, true] {
                    let rest: &[&str] = if json { &["--json"] } else { &[] };
                    let (want, _) = noted(&root, None, rest).await;
                    assert_eq!(want.code, 0, "{}", want.stdout);
                    let (out, row) = noted(&root, Some(word), rest).await;
                    assert_eq!(out.code, 0, "{word}: {}", out.stdout);
                    if json {
                        let mut want = parse(&want);
                        want["notes"] = json!([said]);
                        assert_eq!(parse(&out), want, "{word}");
                    } else {
                        assert_eq!(out.stdout, format!("{}note: {said}\n", want.stdout));
                    }
                    assert_eq!(row["verb"], "open", "{row}");
                }
            }
        }

        // mutation: an alias named like a core verb takes the core verb over.
        #[tokio::test]
        async fn a_core_verb_is_never_rewritten() {
            let (_tmp, root) = checkout(&L.replace(
                "status_aliases: {done: fixed, parked: taken}",
                "status_aliases: {list: fixed, show: fixed}",
            ));
            let before = state(&root);
            for (verb, rest) in [("list", &[][..]), ("show", &[ALPHA])] {
                let (out, row) = noted(&root, Some(verb), rest).await;
                assert_eq!(out.code, 0, "{verb}: {}", out.stdout);
                assert!(out.stdout.contains(ALPHA), "{verb}: {}", out.stdout);
                assert!(note_lines(&out.stdout).is_empty(), "{}", out.stdout);
                assert_eq!(row["verb"], verb, "{row}");
            }
            assert_eq!(state(&root), before, "nothing written");
        }

        // mutation: the script check is dropped, so the script of the name never runs.
        #[test]
        fn a_collection_script_of_the_same_name_wins() {
            let (_tmp, root) = checkout(L);
            for (verb, script) in [("read", "read.py"), ("fixed", "fixed.py")] {
                std::fs::create_dir_all(root.join("docs/boxes/l/l/scripts")).unwrap();
                std::fs::write(
                    root.join("docs/boxes/l/l/scripts").join(script),
                    "\"\"\"Mine.\"\"\"\n",
                )
                .unwrap();
                let typed = args_of(Some("l"), Some(verb), &[ALPHA], false);
                assert_eq!(moved(typed.clone(), &root), (typed, None), "{verb}");
            }
        }

        // `done` is a natural verb of `task` and a terminal status of it: the call keeps the one
        // natural reading, with one note. mutation: `moved` drops the natural reading.
        #[tokio::test]
        async fn a_natural_verb_of_the_type_wins_over_the_verb_slot() {
            let task = "---\nentry_kind: task\ntitle: A task\nstatus: open\nstatus_since: 2026-11-01\ncreated: 2026-11-01\n---\nDo it.\n";
            let (_tmp, root) = opted_in(&[
                ("docs/boxes/l/readme.md", "---\nkind: box\ntitle: l\n---\n"),
                (
                    "docs/boxes/l/l/readme.md",
                    "---\ntitle: Tasks\nlifetime: ledger\ntype: task\n---\n",
                ),
                (&format!("docs/boxes/l/l/{ALPHA}.md"), task),
            ]);
            // `take` is a natural verb and no status: only the natural reading answers it (with no
            // natural reading the call is refused), so this leg tells which reading ran.
            let (out, row) = noted(&root, Some("take"), &[ALPHA]).await;
            assert_eq!(out.code, 0, "{}", out.stdout);
            let said = format!("note: read `take` as `edit {ALPHA} --status taken`");
            assert_eq!(note_lines(&out.stdout), [said]);
            assert_eq!(row["verb"], "edit", "{row}");
            assert_eq!(row["args"], json!([ALPHA, "--status", "taken"]), "{row}");
            assert_eq!(status_of(&root, ALPHA), "taken");

            let (out, row) = noted(&root, Some("done"), &[ALPHA, "--json"]).await;
            assert_eq!(out.code, 0, "{}", out.stdout);
            let v = parse(&out);
            assert_eq!(v["done"], true, "{v}");
            assert_eq!(
                v["notes"],
                json!([format!("read `done` as `close {ALPHA} done`")]),
                "{v}"
            );
            assert_eq!(row["verb"], "close", "{row}");
            assert_eq!(status_of(&root, ALPHA), "done");
        }
    }

    // mutation: drop `is_write`, `scratch::is_promote`, `mv::is_mv`, `written_paths`, or
    // `promoted_dead` from `should_sync_after_box_run`, or return true on read-only / failed runs.
    #[test]
    fn should_sync_after_box_run_covers_all_mutating_box_paths_only() {
        let mk = |key: Option<&str>, verb: Option<&str>, rest: &[&str]| BoxArgs {
            key: key.map(str::to_string),
            verb: verb.map(str::to_string),
            args: rest.iter().map(|s| (*s).to_string()).collect(),
            project: None,
            json: false,
            help: false,
            root_form: false,
        };

        // Core write verbs sync on exit 0 only.
        assert!(should_sync_after_box_run(
            &mk(Some("notes"), Some("add"), &["--title", "T"]),
            0,
            &[],
            false
        ));
        assert!(!should_sync_after_box_run(
            &mk(Some("notes"), Some("add"), &["--title", "T"]),
            2,
            &[],
            false
        ));

        // Read verbs do not sync unless dead-session scratch promotion or written_paths fired.
        assert!(!should_sync_after_box_run(
            &mk(Some("notes"), Some("list"), &[]),
            0,
            &[],
            false
        ));
        assert!(should_sync_after_box_run(
            &mk(Some("notes"), Some("list"), &[]),
            0,
            &[],
            true
        ));
        assert!(should_sync_after_box_run(
            &mk(Some("notes"), Some("custom-script"), &[]),
            0,
            &["docs/boxes/notes/notes/a.md".into()],
            false
        ));

        // Scratch add stays outside git; scratch promote (including with `--session`) writes in-repo.
        assert!(!should_sync_after_box_run(
            &mk(Some("scratch"), Some("add"), &["--title", "T"]),
            0,
            &[],
            false
        ));
        assert!(should_sync_after_box_run(
            &mk(Some("scratch"), Some("promote"), &["e1", "--to", "notes"]),
            0,
            &[],
            false
        ));
        assert!(should_sync_after_box_run(
            &mk(
                Some("scratch"),
                Some("--session"),
                &["s1", "promote", "e1", "--to", "notes"]
            ),
            0,
            &[],
            false
        ));

        // Structural box moves/migrations sync; `box new` delegates to `call::call_tool`.
        assert!(should_sync_after_box_run(
            &mk(Some("mv"), Some("a/b"), &["c/d"]),
            0,
            &[],
            false
        ));
        assert!(!should_sync_after_box_run(
            &mk(Some("new"), Some("ledger"), &["notes"]),
            0,
            &[],
            false
        ));
    }

    #[tokio::test]
    async fn reaffirm_and_add_anchor_cli_messages_for_iife_and_clean_vs_dirty_files() {
        let readme = "---\nkind: collection\ntitle: Decisions\nlifetime: ledger\n\
                      entry_kinds: [decision]\nanchored_kinds: [decision]\n\
                      statuses: {open: open, done: terminal, superseded: terminal}\n\
                      initial_status: open\n---\nDecisions.\n";
        let entry = "---\nentry_kind: decision\ntitle: Keep helper\nstatus: open\n\
                     status_since: 2026-11-01\ncreated: 2026-11-01\n\
                     log:\n  - \"2026-11-01 open created me\"\n---\nBody.\n";
        let iife_js = "(() => {\n    function helper() {\n        return 1;\n    }\n    function extraHelper() {\n        return 2;\n    }\n    function nextHelper() {\n        return 3;\n    }\n})();\n";
        let two_js = "(function a() {\n    function helper() {}\n})();\n(function b() {\n    function helper() {}\n})();\n";
        let (_tmp, root) = crate::librarian::derived::testkit::opted_in(&[
            ("docs/boxes/d/readme.md", "---\nkind: box\ntitle: d\n---\n"),
            ("docs/boxes/d/d/readme.md", readme),
            ("docs/boxes/d/d/2026-11-01-keep-helper.md", entry),
            ("path/file.js", iife_js),
            ("path/two.js", two_js),
        ]);

        let run_box = |verb: &str, rest: &[&str]| {
            let root = root.clone();
            let mut args = args_of(Some("d"), Some(verb), rest, false);
            args.project = Some(root.clone());
            async move {
                let session = Session::none();
                let (args, _) = moved(args, &root);
                write_run(&args, &root, &session).await.outcome
            }
        };

        // 1. Clean JS file-level IIFE anchored via `#helper` succeeds, stores the canonical
        //    `<function>/helper` name path in frontmatter, and emits an `understood:` line.
        let out = run_box(
            "reaffirm",
            &["2026-11-01-keep-helper", "--anchor", "path/file.js#helper"],
        )
        .await;
        assert_eq!(out.code, 0, "{out:?}");
        assert!(
            out.stdout.contains(
                "understood: anchor: path/file.js#helper read as path/file.js#<function>/helper\n"
            ),
            "{}",
            out.stdout
        );
        let stored =
            std::fs::read_to_string(root.join("docs/boxes/d/d/2026-11-01-keep-helper.md")).unwrap();
        assert!(
            stored.contains("path/file.js#<function>/helper sha256:"),
            "{stored}"
        );

        // 1b. Exact full path emits NO `understood:` line (in text or JSON).
        let out = run_box(
            "reaffirm",
            &[
                "2026-11-01-keep-helper",
                "--anchor",
                "path/file.js#<function>/helper",
            ],
        )
        .await;
        assert_eq!(out.code, 0, "{out:?}");
        assert!(!out.stdout.contains("understood:"), "{}", out.stdout);

        // 1c. `add --anchor` and `supersede --anchor` emit `understood:` in text and `"understood"`
        //     in JSON for bare IIFE targets.
        let out = run_box(
            "add",
            &[
                "--title",
                "Extra helper decision",
                "--text",
                "Body",
                "--anchor",
                "path/file.js#extraHelper",
            ],
        )
        .await;
        assert_eq!(out.code, 0, "{out:?}");
        assert!(
            out.stdout.contains(
                "understood: anchor: path/file.js#extraHelper read as path/file.js#<function>/extraHelper\n"
            ),
            "{}",
            out.stdout
        );
        let added_key = out.stdout.lines().next().unwrap().to_string();

        let body_file = root.join(".codescout/tmp-sup-body.txt");
        std::fs::write(&body_file, "Body.\n").unwrap();
        let body_path = body_file.to_str().unwrap();

        let out = run_box(
            "supersede",
            &[
                &added_key,
                "--title",
                "Next helper decision",
                "--text",
                "body",
                body_path,
                "--anchor",
                "path/file.js#nextHelper",
                "--json",
            ],
        )
        .await;
        assert_eq!(out.code, 0, "{out:?}");
        let sup_json: Value = serde_json::from_str(out.stdout.trim()).expect(&out.stdout);
        assert_eq!(
            sup_json["understood"],
            json!(["anchor: path/file.js#nextHelper read as path/file.js#<function>/nextHelper"]),
            "{sup_json}"
        );
        let sup_key = sup_json["key"].as_str().unwrap().to_string();

        // Also verify `supersede` text mode prints `understood:` for a bare IIFE target.
        let out = run_box(
            "supersede",
            &[
                &sup_key,
                "--title",
                "Text mode supersede decision",
                "--text",
                "body",
                body_path,
                "--anchor",
                "path/file.js#nextHelper",
            ],
        )
        .await;
        assert_eq!(out.code, 0, "{out:?}");
        assert!(
            out.stdout.contains(
                "understood: anchor: path/file.js#nextHelper read as path/file.js#<function>/nextHelper\n"
            ),
            "{}",
            out.stdout
        );

        // 2. Non-existent symbol on clean committed file omits `"commit the file first"`.
        let out = run_box(
            "reaffirm",
            &[
                "2026-11-01-keep-helper",
                "--anchor",
                "path/file.js#does_not_exist",
            ],
        )
        .await;
        assert_eq!(out.code, 2, "{out:?}");
        assert!(
            out.stdout.starts_with(
                "NOT DONE — anchor `path/file.js#does_not_exist`: symbol `does_not_exist` not found"
            ),
            "{}",
            out.stdout
        );
        assert!(
            !out.stdout.contains("commit the file first"),
            "clean file must not tell caller to commit: {}",
            out.stdout
        );

        // 3. Ambiguous bare name lists candidate name paths and omits `"commit the file first"`.
        let out = run_box(
            "reaffirm",
            &["2026-11-01-keep-helper", "--anchor", "path/two.js#helper"],
        )
        .await;
        assert_eq!(out.code, 2, "{out:?}");
        assert!(
            out.stdout.contains("a/helper") && out.stdout.contains("b/helper"),
            "{}",
            out.stdout
        );
        assert!(
            !out.stdout.contains("commit the file first"),
            "clean file must not tell caller to commit: {}",
            out.stdout
        );

        // 4. `add --anchor` with a missing symbol on a clean file also omits the commit hint.
        let out = run_box(
            "add",
            &[
                "--title",
                "Bad target",
                "--text",
                "Body",
                "--anchor",
                "path/file.js#does_not_exist",
            ],
        )
        .await;
        assert_eq!(out.code, 2, "{out:?}");
        assert!(out.stdout.contains("not found"), "{}", out.stdout);
        assert!(
            !out.stdout.contains("commit the file first"),
            "{}",
            out.stdout
        );

        // 5. Dirty file STILL includes the `"commit the file first"` hint.
        std::fs::write(
            root.join("path/file.js"),
            iife_js.replace("return 1;", "return 2;"),
        )
        .unwrap();
        let out = run_box(
            "reaffirm",
            &["2026-11-01-keep-helper", "--anchor", "path/file.js#helper"],
        )
        .await;
        assert_eq!(out.code, 2, "{out:?}");
        assert!(
            out.stdout.contains("differs from HEAD")
                && out.stdout.contains("commit the file first"),
            "{}",
            out.stdout
        );
    }
}
