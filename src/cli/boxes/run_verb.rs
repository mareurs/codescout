//! Run one verb of a collection: `<exe> py --project <root>
//! docs/boxes/<box>/<collection>/scripts/<verb>.py <args…>`, or of a whole box
//! (`docs/boxes/<box>/scripts/<verb>.py`).
//!
//! The verb runs through `codescout py`, never through a Python found here, so it gets the
//! project's environment and the `codescout` helper module. This function adds the variables of
//! the box on top of what the runner sets and passes nothing else: one interpreter variable,
//! `PYTHONUNBUFFERED=1`, because the verb's stdout is a pipe here; `PYTHONSAFEPATH`, `PYTHONPATH`
//! and the like stay the runner's business.
//!
//! | variable | value |
//! |---|---|
//! | `CODESCOUT_BOX_KEY` | the address `<box>/<collection>`; for a verb of a whole box, the box key `<box>` |
//! | `CODESCOUT_BOX_DIR` | the collection folder, repo-relative; for a verb of a whole box, `docs/boxes/<box>` |
//! | `CODESCOUT_BOX_STATE` | the absolute state folder `.codescout/box/state/<box>/<collection>` (a whole box: `.codescout/box/state/<box>/.box`), created with a self-ignoring `.gitignore`; a verb writes there with `codescout.box.save_state(name, text)` |
//! | `CODESCOUT_BOX_CREATED` | a temporary file outside the repository; `doc.create` in the helper appends the repo-relative path of each file it creates, one per line |
//!
//! Stdin is the caller's. Stdout and stderr go to the caller's streams through a [`Tee`], byte for
//! byte, and the last bytes of each are kept in the [`VerbRun`] for the usage row of the run. When
//! the caller's two streams are one file (`2>&1`), the verb's two streams share one pipe, so their
//! lines arrive in the order the verb wrote them, and the two tails are the same text. The verb's
//! exit code is the result.
//!
//! While the verb runs, SIGINT, SIGTERM and SIGHUP that reach this process go on to it, as they do
//! in `codescout py` ([`crate::cli::py::signals`]): this process does not end at the signal, so the verb's cleanup
//! output still reaches the caller, and the verb's own exit code is the result.

use std::collections::{BTreeMap, BTreeSet};
use std::ffi::OsStr;
use std::fmt;
use std::path::Path;
use std::process::{Command, Stdio};

use anyhow::{Context, Result};

use super::commit::{created_paths, refusal, CommitOutcome};
use super::guard::BranchGuard;
use super::names::{
    box_script, box_state_dir, box_verbs, natural_verbs, plain_name, script, state_dir,
    target_name, verbs,
};
use super::record::{
    record_or_commit, say_not_recorded, Landing, Lock, Recorder, Step, Writes, PENDING,
};
use super::{core, natural};
use crate::cli::hot_view::Outcome;
use crate::cli::py::signals::Watch;
use crate::cli::tee::{reason_of, stdout_and_stderr_are_one_file, Sink, Tee};
use crate::librarian::identity::key::Key;
use crate::librarian::lifecycle::box_folder::collection_addresses;
use crate::librarian::lifecycle::collection::load_collection;
use crate::librarian::lifecycle::layout::{entry_files_of, place, BOXES_DIR};
use crate::librarian::lifecycle::schema::CollectionSchema;

/// A refusal: the verb did not start. The text is the reason of a `NOT DONE` line.
#[derive(Debug, PartialEq, Eq)]
pub struct NotDone(pub String);

impl fmt::Display for NotDone {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for NotDone {}

/// What a verb run left behind.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VerbRun {
    /// The exit code of the verb; `128 + n` when signal `n` ended it.
    pub code: i32,
    /// The files `doc.create` made, repo-relative, as the helper wrote them.
    pub created: Vec<String>,
    /// The regular files directly in the box folder before the run, repo-relative.
    pub before: BTreeSet<String>,
    /// The last bytes the verb wrote to its stdout (at most 4,096), for the reason of a failed run.
    /// The tail of both streams, in the order written, when they shared one pipe.
    pub stdout_tail: String,
    /// The last bytes the verb wrote to its stderr (at most 4,096), for the reason of a failed run.
    /// The same text as `stdout_tail` when the two streams shared one pipe.
    pub stderr_tail: String,
}

/// The exit code of `status`: its own code, or `128 + signal` on Unix.
fn exit_code(status: std::process::ExitStatus) -> i32 {
    #[cfg(unix)]
    {
        use std::os::unix::process::ExitStatusExt;
        if let Some(signal) = status.signal() {
            return 128 + signal;
        }
    }
    status.code().unwrap_or(1)
}

/// Make `dir` and, once, a `.gitignore` of `*` in it, so git ignores the state of the box and the
/// `.gitignore` itself. Unlike the vector-index stores, a failure is an error: a verb that writes
/// its cursor into a folder git can see would dirty the tree the commit step reads.
pub(super) fn make_state_dir(dir: &Path) -> Result<()> {
    std::fs::create_dir_all(dir).with_context(|| format!("cannot create {}", dir.display()))?;
    let marker = dir.join(".gitignore");
    if !marker.exists() {
        std::fs::write(
            &marker,
            "# Generated by codescout. The state of a box is not part of the repository.\n*\n",
        )
        .with_context(|| format!("cannot write {}", marker.display()))?;
    }
    Ok(())
}

/// The regular files at any depth below `dir` (repo-relative, under `root`), as `dir/<path>` with
/// `/` separators: a file in a subfolder is no entry (`check` names it), but it is there before the
/// run, so a verb that names it did not create it. Symbolic links are not
/// followed. The collection was just loaded, so a folder that cannot be read is an error and not an
/// empty set: an empty set would silently turn off the check that a created file is new.
pub(super) fn files_in(root: &Path, dir: &str) -> Result<BTreeSet<String>> {
    fn walk(abs: &Path, rel: &str, out: &mut BTreeSet<String>) -> Result<()> {
        let read = std::fs::read_dir(abs)
            .with_context(|| format!("cannot read the box folder {}", abs.display()))?;
        for entry in read {
            let entry = entry.with_context(|| format!("cannot read {}", abs.display()))?;
            let name = format!("{rel}/{}", entry.file_name().to_string_lossy());
            let kind = entry
                .file_type()
                .with_context(|| format!("cannot stat {}", entry.path().display()))?;
            if kind.is_file() {
                out.insert(name);
            } else if kind.is_dir() {
                walk(&entry.path(), &name, out)?;
            }
        }
        Ok(())
    }
    let mut out = BTreeSet::new();
    walk(&root.join(dir), dir, &mut out)?;
    Ok(out)
}

/// Run `<verb>.py` of the box `key` with `args`, through `exe py`. `exe` is the `codescout` binary
/// (production passes `self_exe()`; inside a `--lib` test that is the test binary, so a test
/// passes its own).
///
/// `key` must be an address `<box>/<collection>` or a bare collection name that names one live
/// collection, `verb` a plain name and one of its verbs; otherwise the error is a [`NotDone`] that
/// names what exists. Any verb stem is accepted,
/// `check` included: reserving it is the dispatcher's business.
pub fn run_verb(
    exe: &Path,
    root: &Path,
    key: &str,
    verb: &str,
    args: &[String],
) -> Result<VerbRun> {
    run_verb_with(exe, root, key, verb, args, Sink::Stdout)
}

/// [`run_verb`] with the verb's stdout sent to `stdout`: a caller whose own stdout is one JSON
/// document passes [`Sink::Stderr`], so the verb's text does not break it. The verb's stderr goes
/// to this process's stderr, and its stdin is inherited. Both streams pass through a [`Tee`]
/// unchanged, and the last bytes of each are in the returned [`VerbRun`]. When the two sinks are
/// one file (`stdout` is [`Sink::Stderr`], or this process runs under `2>&1`), the verb's streams
/// share one pipe and arrive in the order written, and both tails hold the merged stream.
/// Because the verb's streams
/// are pipes and not the caller's own, a verb that tests `isatty` on them sees a pipe, and a process
/// the verb leaves running loses them when this process exits. The verb gets `PYTHONUNBUFFERED=1`, so
/// a Python verb's text is not held back by the block buffering of a pipe.
pub fn run_verb_with(
    exe: &Path,
    root: &Path,
    key: &str,
    verb: &str,
    args: &[String],
    stdout: Sink,
) -> Result<VerbRun> {
    let refuse = |reason: String| anyhow::Error::new(NotDone(reason));
    target_name(key).map_err(refuse)?;
    plain_name(verb).map_err(refuse)?;
    let loaded = load_collection(root, key).map_err(|e| refuse(format!("{e}")))?;
    let address = &loaded.address;
    // `check.py` runs here too, so the script is looked up among the scripts that can run: `script`
    // leaves out `find`, `help`, `list` and `show`, and finds `check.py`. A refusal names the own verbs.
    let Some(found) = script(root, Some(address), verb) else {
        let mut typed = natural_verbs(root, address);
        // `natural::apply` rewrites a natural verb that names its entry, so this one names none.
        if let Some((status, class)) = typed.remove(verb) {
            return Err(refuse(format!(
                "`{verb}` takes the entry first: {}",
                natural::usage(&address.to_string(), verb, &status, class)
            )));
        }
        let own: Vec<String> = verbs(root, Some(address))
            .into_iter()
            .map(|v| v.name)
            .collect();
        let typed: Vec<String> = typed.into_keys().collect();
        return Err(refuse(format!(
            "box {address} has no verb {verb:?}; {}",
            core::verb_lists(&own, &typed)
        )));
    };

    let state = state_dir(root, address);
    let address_text = address.to_string();
    run_in_box(
        exe,
        root,
        &found.path,
        args,
        BoxVars {
            key: &address_text,
            dir: &loaded.dir,
            state: &state,
        },
        stdout,
    )
}

/// The `CODESCOUT_BOX_*` values of one verb run: the key, the folder (repo-relative) and the
/// absolute state folder.
struct BoxVars<'a> {
    key: &'a str,
    dir: &'a str,
    state: &'a Path,
}

/// Run `script` with `args` as a verb of the folder `vars.dir`: make its state folder, read the
/// files below the folder, give it the four `CODESCOUT_BOX_*` variables, and read back the files
/// it says it created.
fn run_in_box(
    exe: &Path,
    root: &Path,
    script: &Path,
    args: &[String],
    vars: BoxVars<'_>,
    stdout: Sink,
) -> Result<VerbRun> {
    make_state_dir(vars.state)?;
    let before = files_in(root, vars.dir)?;
    let created = tempfile::Builder::new()
        .prefix("codescout-box-created-")
        .tempfile()
        .context("cannot create the file the verb reports its created files in")?;

    let (code, stdout_tail, stderr_tail) = launch(
        exe,
        root,
        script,
        args,
        &[
            ("CODESCOUT_BOX_KEY", OsStr::new(vars.key)),
            ("CODESCOUT_BOX_DIR", OsStr::new(vars.dir)),
            ("CODESCOUT_BOX_STATE", vars.state.as_os_str()),
            ("CODESCOUT_BOX_CREATED", created.path().as_os_str()),
        ],
        stdout,
    )?;

    let text = std::fs::read_to_string(created.path()).unwrap_or_default();
    Ok(VerbRun {
        code,
        created: text
            .lines()
            .filter(|l| !l.is_empty())
            .map(str::to_string)
            .collect(),
        before,
        stdout_tail,
        stderr_tail,
    })
}

/// Run the verb `verb` of the whole box `box_key` (`docs/boxes/<box>/scripts/<verb>.py`) with
/// `args`, through `exe py`, as [`run_verb_with`] runs a collection's verb. The verb gets
/// `CODESCOUT_BOX_KEY=<box>`, `CODESCOUT_BOX_DIR=docs/boxes/<box>`, the state folder
/// [`box_state_dir`] and the created-files channel; the files before the run are those below the box
/// folder. A name that is no box verb (a core name, `check` included) is a [`NotDone`] that names
/// the box verbs.
pub fn run_box_verb_with(
    exe: &Path,
    root: &Path,
    box_key: &Key,
    verb: &str,
    args: &[String],
    stdout: Sink,
) -> Result<VerbRun> {
    let refuse = |reason: String| anyhow::Error::new(NotDone(reason));
    plain_name(verb).map_err(refuse)?;
    let Some(found) = box_script(root, box_key, verb) else {
        let list = box_verbs(root, box_key);
        let have = if list.is_empty() {
            "none".to_string()
        } else {
            list.iter()
                .map(|v| v.name.as_str())
                .collect::<Vec<_>>()
                .join(", ")
        };
        return Err(refuse(format!(
            "box {box_key} has no box verb {verb:?}; its box verbs: {have}"
        )));
    };
    let dir = format!("{BOXES_DIR}/{box_key}");
    run_in_box(
        exe,
        root,
        &found.path,
        args,
        BoxVars {
            key: box_key.as_str(),
            dir: &dir,
            state: &box_state_dir(root, box_key),
        },
        stdout,
    )
}

/// Run the root verb `verb` (`docs/boxes/scripts/<verb>.py`, which belongs to no box) with `args`,
/// through `exe py`, as [`run_verb`] runs a box's verb. A root verb gets no box variable, no state
/// folder and no created-files channel: it is not a box, so nothing it writes is committed here.
/// A name that is not a root verb, or that is a core name, is a [`NotDone`] that names the root verbs.
pub fn run_root_verb(exe: &Path, root: &Path, verb: &str, args: &[String]) -> Result<VerbRun> {
    run_root_verb_with(exe, root, verb, args, Sink::Stdout)
}

/// [`run_root_verb`] with the verb's stdout sent to `stdout`, as [`run_verb_with`] does.
pub fn run_root_verb_with(
    exe: &Path,
    root: &Path,
    verb: &str,
    args: &[String],
    stdout: Sink,
) -> Result<VerbRun> {
    let refuse = |reason: String| anyhow::Error::new(NotDone(reason));
    plain_name(verb).map_err(refuse)?;
    let Some(found) = script(root, None, verb) else {
        let list = verbs(root, None);
        let have = if list.is_empty() {
            "none".to_string()
        } else {
            list.iter()
                .map(|v| v.name.as_str())
                .collect::<Vec<_>>()
                .join(", ")
        };
        return Err(refuse(format!(
            "no root verb {verb:?}; the root verbs: {have}"
        )));
    };
    let (code, stdout_tail, stderr_tail) = launch(exe, root, &found.path, args, &[], stdout)?;
    Ok(VerbRun {
        code,
        created: Vec::new(),
        before: BTreeSet::new(),
        stdout_tail,
        stderr_tail,
    })
}

/// Run a root verb as [`run_root_verb`] does and return its exit code. When the verb exits non-zero,
/// `reason` is set to the one line [`reason_of`] makes of the end of its output.
pub fn run_root_and_report(
    exe: &Path,
    root: &Path,
    verb: &str,
    args: &[String],
    reason: &mut String,
) -> Result<i32> {
    let ran = run_root_verb(exe, root, verb, args)?;
    if ran.code != 0 {
        *reason = reason_of(ran.code, &ran.stdout_tail, &ran.stderr_tail);
    }
    Ok(ran.code)
}

/// Start `<exe> py --project <root> <script> <args…>` with `env` added, wait for it, and return its
/// exit code and the last bytes of its two streams. Both streams pass through a [`Tee`] (stdout to
/// `stdout`, stderr to this process's stderr), `PYTHONUNBUFFERED=1` is set because the streams are
/// pipes, and the signals that reach this process go on to the child.
///
/// When the two sinks are one file (`stdout` is [`Sink::Stderr`], or this process's own stdout and
/// stderr are one open file, as under `2>&1`), the child gets one pipe for both streams and one
/// [`Tee`] copies it, so the lines reach the caller in the order the child wrote them. The two
/// returned tails are then the same text, the tail of the merged stream.
fn launch(
    exe: &Path,
    root: &Path,
    script: &Path,
    args: &[String],
    env: &[(&str, &OsStr)],
    stdout: Sink,
) -> Result<(i32, String, String)> {
    let watch = Watch::start();
    let mut command = Command::new(exe);
    command
        .arg("py")
        .arg("--project")
        .arg(root)
        .arg(script)
        .args(args);
    for (name, value) in env {
        command.env(name, value);
    }
    if let Some(client) = crate::usage::door::process_client_override() {
        command.env(crate::usage::door::CLIENT_ENV, client);
    }
    // The verb's stdout is a pipe (the tee needs it), and Python block-buffers a pipe: a line
    // printed without a flush would reach the caller only when the verb ends.
    command.env("PYTHONUNBUFFERED", "1");
    let one_pipe = match stdout {
        Sink::Stderr => true,
        Sink::Stdout => stdout_and_stderr_are_one_file(),
        Sink::Null => false,
    };
    let shared = if one_pipe {
        let (reader, writer) = std::io::pipe().context("cannot make the pipe of the verb")?;
        command.stdout(writer.try_clone()?).stderr(writer);
        Some(reader)
    } else {
        command.stdout(Stdio::piped()).stderr(Stdio::piped());
        None
    };
    let mut child = watch
        .spawn(|| spawn_when_not_busy(&mut command))
        .with_context(|| format!("cannot run {}", exe.display()))?;
    // The command still holds the write end of a shared pipe: while it does, the tee never sees the
    // end of the stream.
    drop(command);
    let (out_tee, err_tee) = match shared {
        Some(reader) => (Some(Tee::start(reader, stdout)), None),
        None => (
            child.stdout.take().map(|s| Tee::start(s, stdout)),
            child.stderr.take().map(|s| Tee::start(s, Sink::Stderr)),
        ),
    };
    let (status, _received) = watch
        .wait(&mut child)
        .with_context(|| format!("cannot wait for {}", exe.display()))?;
    // Only after the child ended: its streams are closed then, and `finish` does not wait long.
    let stdout_tail = out_tee.map(Tee::finish).unwrap_or_default();
    let stderr_tail = if one_pipe {
        stdout_tail.clone()
    } else {
        err_tee.map(Tee::finish).unwrap_or_default()
    };
    Ok((exit_code(status), stdout_tail, stderr_tail))
}

/// How many times [`spawn_when_not_busy`] tries, and how long it waits between tries.
const SPAWN_TRIES: u32 = 50;
const SPAWN_PAUSE: std::time::Duration = std::time::Duration::from_millis(20);

/// `command.spawn()`, tried again while the file to run is busy (`ETXTBSY`): a script written a
/// moment ago can still be open for writing in a forked child that has not yet exec'd. Any other
/// error, and the busy error after the last try, is returned as it is.
fn spawn_when_not_busy(command: &mut Command) -> std::io::Result<std::process::Child> {
    let mut tries = 1;
    loop {
        match command.spawn() {
            Err(e) if e.kind() == std::io::ErrorKind::ExecutableFileBusy && tries < SPAWN_TRIES => {
                tries += 1;
                std::thread::sleep(SPAWN_PAUSE);
            }
            other => return other,
        }
    }
}
/// Run the verb as [`run_verb`] does and, when it exits 0, commit the entries it created if the
/// box's readme says `commit: new-entries` and every condition of spec § 6 holds. Returns the
/// exit code: the verb's own, or 1 when a commit was attempted and failed, when the commit stands
/// but a later step failed, or when the step could not run. What the commit step did is printed on
/// stderr, so the verb's stdout stays its own.
///
/// `reason` is set to the one line [`reason_of`] makes of the end of the verb's output when the verb
/// exited non-zero, and to the words of the commit step when the verb exited 0 and the step failed;
/// otherwise it is left as it was.
pub(super) fn run_and_commit(
    exe: &Path,
    root: &Path,
    key: &str,
    verb: &str,
    args: &[String],
    rec: &Recorder,
    reason: &mut String,
) -> Result<i32> {
    let mut said = Vec::new();
    let code = run_and_commit_to(exe, root, key, verb, args, rec, &mut said, reason);
    // The commit step of a repository other than the cwd's names the flush to run: no hook of
    // this turn commits it ([`super::with_foreign_pending`]).
    let cwd = std::env::current_dir().unwrap_or_default();
    let foreign = super::foreign_project(Some(root), &cwd, root);
    let said = super::with_foreign_pending(
        Outcome {
            code: 0,
            stdout: String::from_utf8_lossy(&said).into_owned(),
        },
        foreign.as_deref(),
        false,
    );
    let _ = std::io::Write::write_all(&mut std::io::stderr(), said.stdout.as_bytes());
    code
}

/// [`run_and_commit`] printing what the commit step did to `out`.
#[allow(clippy::too_many_arguments)]
pub(super) fn run_and_commit_to(
    exe: &Path,
    root: &Path,
    key: &str,
    verb: &str,
    args: &[String],
    rec: &Recorder,
    out: &mut dyn std::io::Write,
    reason: &mut String,
) -> Result<i32> {
    // Read before the verb runs: a verb cannot switch its own commit on. A box that cannot be
    // loaded is `run_verb`'s refusal to word.
    let schema = load_collection(root, key).ok().and_then(|loaded| {
        let node = loaded
            .tree
            .collections
            .iter()
            .find(|c| c.dir == loaded.dir)?;
        Some((loaded.dir.clone(), node.schema.clone()))
    });
    let ran = run_verb(exe, root, key, verb, args)?;
    if ran.code != 0 {
        *reason = reason_of(ran.code, &ran.stdout_tail, &ran.stderr_tail);
        say_failed_verb(&ran, out);
        return Ok(ran.code);
    }
    let Some((dir, schema)) = schema else {
        return Ok(ran.code);
    };
    // From here the verb has run and may have created files: whatever goes wrong is reported with
    // those paths and is never a `NOT DONE`, which would invite a second run and duplicates. A
    // failed commit step hands its reason to the row: the text on `out` is for the person.
    let guard = BranchGuard::new(root);
    let landing = Landing {
        root,
        dir: &dir,
        schema: &schema,
        key,
        verb,
        rec,
        // The verb ran unlocked (its own door calls take the lock); the records are written under it.
        lock: Lock::Take,
        guard: &guard,
    };
    guard.wrote(&ran.created);
    let code = land(&landing, &ran, out, reason);
    if !ran.created.is_empty() {
        guard.say(out);
    }
    Ok(code)
}

/// Land the files `ran` created in the collection of `landing` ([`record_or_commit`]), say what
/// was done on `out`, and give the exit code: the verb's own, or 1 when a commit failed. A failed
/// commit step hands its reason to `reason`: the text on `out` is for the person.
fn land(
    landing: &Landing<'_>,
    ran: &VerbRun,
    out: &mut dyn std::io::Write,
    reason: &mut String,
) -> i32 {
    match record_or_commit(landing, Writes::Created(ran)) {
        Step::Commit(result) => {
            *reason = commit_reason(&result);
            conclude(result, ran, out)
        }
        Step::Pending => {
            let _ = writeln!(out, "{PENDING}");
            ran.code
        }
        // The files are written: a record that failed is said with the lines that commit them,
        // never a `NOT DONE`.
        Step::NotRecorded(why) => {
            say_not_recorded(
                out,
                landing.guard,
                landing.key,
                landing.verb,
                &why,
                &ran.created,
            );
            ran.code
        }
        Step::Line => ran.code,
    }
}

/// Run the verb `verb` of the whole box `box_key` as [`run_box_verb_with`] does and, when it exits
/// 0, land each file it created in its collection, by that collection's commit mode, as
/// [`run_and_commit_to`] lands the files of a collection verb: one commit step per collection. The
/// rule has two levels. First, all or none: before any step runs, every created file is checked
/// as the step of one collection checks its files ([`refusal`] against the folder of its own
/// collection). A file that is refused there (it existed before the verb ran, it is a link, it is no
/// regular file), or that is in no collection of the box (outside the box folder, directly in it,
/// in a collection that did not load before the run), refuses the whole run: nothing is committed
/// or recorded in any collection, every file is named as left in the working tree, and the code is
/// one. Second, once every file passed: when the step of one collection fails (a git step after the
/// check, a hook that refuses), the steps of the others still run, and the code is 1.
#[allow(clippy::too_many_arguments)]
pub(super) fn run_box_and_commit_to(
    exe: &Path,
    root: &Path,
    box_key: &Key,
    verb: &str,
    args: &[String],
    rec: &Recorder,
    out: &mut dyn std::io::Write,
    reason: &mut String,
) -> Result<i32> {
    // Read before the verb runs, as for a collection verb: a verb cannot switch its own commit on.
    let homes: Vec<(String, String, CollectionSchema)> = collection_addresses(root)
        .into_iter()
        .filter(|a| a.box_key == *box_key)
        .filter_map(|a| {
            let loaded = load_collection(root, &a.to_string()).ok()?;
            let node = loaded
                .tree
                .collections
                .iter()
                .find(|c| c.dir == loaded.dir)?;
            Some((a.to_string(), loaded.dir.clone(), node.schema.clone()))
        })
        .collect();
    let ran = run_box_verb_with(exe, root, box_key, verb, args, Sink::Stdout)?;
    if ran.code != 0 {
        *reason = reason_of(ran.code, &ran.stdout_tail, &ran.stderr_tail);
        say_failed_verb(&ran, out);
        return Ok(ran.code);
    }
    let box_dir = format!("{BOXES_DIR}/{box_key}");
    let mut groups: BTreeMap<&str, Vec<String>> = BTreeMap::new();
    // Level one, all or none: every created path is checked as `new_entry_paths` checks the paths
    // of one collection, against the folder of its own collection. One refusal commits nothing.
    for path in created_paths(&ran) {
        let home = collection_dir_of(&path).and_then(|dir| homes.iter().find(|h| h.1 == dir));
        let refused = match home {
            Some((_, dir, _)) => refusal(root, dir, &path, &ran.before),
            None => Some(
                refusal(root, &box_dir, &path, &ran.before)
                    .unwrap_or_else(|| format!("{path} is in no collection of box {box_key}")),
            ),
        };
        if let Some(why) = refused {
            let result = Ok(CommitOutcome::Failed {
                reason: why,
                paths: created_paths(&ran),
            });
            *reason = commit_reason(&result);
            return Ok(conclude(result, &ran, out));
        }
        if let Some((_, dir, _)) = home {
            groups.entry(dir.as_str()).or_default().push(path);
        }
    }
    // Level two: each collection's own step. One that fails leaves the others to run; the code
    // is the highest, so a failed step is never hidden by a later one that succeeds.
    let mut code = ran.code;
    let guard = BranchGuard::new(root);
    guard.wrote(&ran.created);
    for (key, dir, schema) in &homes {
        let Some(paths) = groups.remove(dir.as_str()) else {
            continue;
        };
        let part = VerbRun {
            created: paths,
            ..ran.clone()
        };
        let landing = Landing {
            root,
            dir,
            schema,
            key,
            verb,
            rec,
            lock: Lock::Take,
            guard: &guard,
        };
        let mut said = String::new();
        code = code.max(land(&landing, &part, out, &mut said));
        if reason.is_empty() {
            *reason = said;
        }
    }
    if !ran.created.is_empty() {
        guard.say(out);
    }
    Ok(code)
}

/// The collection folder `path` (repo-relative) is a file of: an entry or a file below its
/// `files/` or `.hidden/` folder. `None` for any other path.
fn collection_dir_of(path: &str) -> Option<String> {
    match place(path) {
        Some(Ok(placement)) => Some(placement.collection_dir),
        Some(Err(_)) => None,
        None => entry_files_of(path).map(|e| e.collection_dir),
    }
}

/// A verb that exited non-zero is never committed. When it created files first, say so: they stay
/// untracked and nothing else would tell the session. Silent when it created none.
fn say_failed_verb(ran: &VerbRun, out: &mut dyn std::io::Write) {
    if ran.created.is_empty() {
        return;
    }
    let _ = writeln!(out, "not committed: the verb exited {}", ran.code);
    for p in &ran.created {
        let _ = writeln!(out, "  {p} (left in the working tree)");
    }
}

/// The reason a run's row keeps when the verb exited 0 and its commit step failed, worded as
/// [`conclude`] prints it, and empty when the step did not fail (the paths are on `out`, the reason
/// is for the row).
pub(super) fn commit_reason(result: &Result<CommitOutcome>) -> String {
    match result {
        // One line: the remedy under a refusal of the drift guard is for the person.
        Ok(CommitOutcome::Failed { reason, .. }) if super::guard::is_refusal(reason) => {
            let first = reason.lines().next().unwrap_or_default();
            format!("not committed: {first}")
        }
        Ok(CommitOutcome::Failed { reason, .. }) => format!("not committed: {reason}"),
        Ok(CommitOutcome::CommitStands { reason, .. }) => {
            format!("commit step failed after the commit succeeded: {reason}")
        }
        Err(e) => format!("not committed: the commit step could not run after the verb ran: {e:#}"),
        Ok(CommitOutcome::Committed { .. } | CommitOutcome::NotCommitted { .. }) => String::new(),
    }
}

/// Say what the commit step did and give the exit code: the verb's own, or 1 when a commit was
/// attempted and failed, or when the commit stands but a later step failed, or when the step
/// could not run.
pub(super) fn conclude(
    result: Result<CommitOutcome>,
    ran: &VerbRun,
    out: &mut dyn std::io::Write,
) -> i32 {
    let mut say = |text: String| {
        let _ = writeln!(out, "{text}");
    };
    match result {
        Ok(CommitOutcome::Committed { sha, paths }) => {
            say(format!(
                "committed {}: {} new file(s)",
                &sha[..sha.len().min(12)],
                paths.len()
            ));
            ran.code
        }
        Ok(CommitOutcome::NotCommitted { reason, paths }) => {
            if !paths.is_empty() {
                say(format!("not committed: {reason}"));
                for p in &paths {
                    say(format!("  {p}"));
                }
            }
            ran.code
        }
        Ok(CommitOutcome::CommitStands { reason, paths }) => {
            say(format!(
                "commit step failed after the commit succeeded: {reason}"
            ));
            if paths.is_empty() {
                say("the commit holds none of the files the verb created".to_string());
            } else {
                say("the commit holds:".to_string());
            }
            for p in &paths {
                say(format!("  {p}"));
            }
            1
        }
        Ok(CommitOutcome::Failed { reason, paths }) => {
            say(format!("not committed: {reason}"));
            for p in &paths {
                say(format!("  {p} (left in the working tree)"));
            }
            1
        }
        Err(e) => {
            say(format!(
                "not committed: the commit step could not run after the verb ran: {e:#}"
            ));
            for p in &ran.created {
                say(format!("  {p} (left in the working tree)"));
            }
            1
        }
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    /// A repository with the ledger `l` and one verb file `file.py`.
    fn repo() -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        for (rel, text) in [
            (
                "docs/boxes/l/l/readme.md",
                "---\ntitle: L\nlifetime: ledger\nentry_kinds: [f]\nstatuses: {open: open, fixed: terminal}\ninitial_status: open\n---\n",
            ),
            (
                "docs/boxes/l/l/2026-11-10-one.md",
                "---\nentry_kind: f\ntitle: t\nstatus: open\nstatus_since: 2026-11-10\ncreated: 2026-11-10\n---\n",
            ),
            ("docs/boxes/l/l/scripts/file.py", "\"\"\"File.\"\"\"\n"),
            ("docs/boxes/l/l/scripts/check.py", "\"\"\"Check.\"\"\"\n"),
        ] {
            let p = dir.path().join(rel);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, text).unwrap();
        }
        dir
    }

    /// A stand-in for the `codescout` binary: a shell script that records its argv and the
    /// variables of the box, appends a created path to the channel and exits with `code`.
    fn stub(dir: &Path, code: i32) -> std::path::PathBuf {
        let path = dir.join("stub.sh");
        std::fs::write(
            &path,
            format!(
                "#!/bin/sh\n\
                 {{ for a in \"$@\"; do printf '%s\\n' \"$a\"; done; \
                 echo KEY=$CODESCOUT_BOX_KEY; echo DIR=$CODESCOUT_BOX_DIR; \
                 echo STATE=$CODESCOUT_BOX_STATE; echo PYTHONPATH=${{PYTHONPATH-unset}}; \
                 echo SAFE=${{PYTHONSAFEPATH-unset}}; }} > \"$0.record\"\n\
                 echo docs/boxes/l/l/new-a.md >> \"$CODESCOUT_BOX_CREATED\"\n\
                 echo docs/boxes/l/l/new-b.md >> \"$CODESCOUT_BOX_CREATED\"\n\
                 exit {code}\n"
            ),
        )
        .unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
        path
    }

    fn not_done(r: Result<VerbRun>) -> String {
        r.unwrap_err().downcast::<NotDone>().unwrap().0
    }

    #[test]
    fn a_missing_verb_is_not_done_and_lists_the_verbs_that_exist() {
        let r = repo();
        let exe = stub(r.path(), 0);
        let reason = not_done(run_verb(&exe, r.path(), "l", "nope", &[]));
        assert!(reason.contains("\"nope\""), "{reason}");
        // The own verbs: `check.py` runs under the core `check`, so it is no verb of its own.
        assert!(
            reason.contains("its verbs: file; core verbs: add"),
            "{reason}"
        );
        // A collection that names no type has no verbs of a type to list.
        assert!(!reason.contains("verbs of its type"), "{reason}");
        assert!(
            !r.path().join(".codescout/box/state").exists(),
            "nothing ran"
        );
        assert!(!r.path().join("stub.sh.record").exists(), "nothing ran");
    }

    /// A repository with the typed bug ledger `bugs/bugs` and one script per name of `scripts`.
    fn typed_repo(readme: &str, scripts: &[&str]) -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        let mut files = vec![(
            "docs/boxes/bugs/bugs/readme.md".to_string(),
            format!("---\n{readme}---\n"),
        )];
        for name in scripts {
            files.push((
                format!("docs/boxes/bugs/bugs/scripts/{name}.py"),
                "\"\"\"Do.\"\"\"\n".to_string(),
            ));
        }
        for (rel, text) in files {
            let p = dir.path().join(rel);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, text).unwrap();
        }
        dir
    }

    fn typed_bugs_repo() -> tempfile::TempDir {
        typed_repo("title: Bugs\nlifetime: ledger\ntype: bug\n", &[])
    }

    #[test]
    fn an_unknown_verb_is_refused_with_type_and_core_verbs() {
        let r = typed_bugs_repo();
        let exe = stub(r.path(), 0);
        let reason = not_done(run_verb(&exe, r.path(), "bugs/bugs", "lessons", &[]));
        assert_eq!(
            reason,
            "box bugs/bugs has no verb \"lessons\"; its verbs: none; verbs of its type: fix, \
             mitigate, take, wontfix; core verbs: add, check, close, decisions, edit, end, find, \
             graph, help, list, now, promote, reaffirm, show, supersede, timeline"
        );
    }

    // mutation: the refusal and the help build their lists apart, so one of them drops a part.
    #[test]
    fn the_refusal_and_the_help_of_an_unknown_verb_end_with_the_same_lists() {
        let r = typed_bugs_repo();
        let exe = stub(r.path(), 0);
        let reason = not_done(run_verb(&exe, r.path(), "bugs/bugs", "lessons", &[]));
        let help = super::core::help_text(r.path(), Some("bugs/bugs"), Some("lessons")).unwrap();
        let lists = |text: &str| text.split_once("; ").unwrap().1.trim_end().to_string();
        assert_eq!(lists(&reason), lists(&help), "{reason} / {help}");
    }

    // mutation: a natural verb with no entry falls to the unknown-verb refusal, or its script runs.
    #[test]
    fn a_natural_verb_with_no_entry_is_refused_with_its_usage() {
        let r = typed_repo("title: Bugs\nlifetime: ledger\ntype: bug\n", &["fix"]);
        let exe = stub(r.path(), 0);
        let reason = not_done(run_verb(&exe, r.path(), "bugs", "fix", &[]));
        assert_eq!(
            reason,
            "`fix` takes the entry first: codescout box bugs/bugs fix <entry> … (read as \
             `close <entry> fixed`)"
        );
        assert!(!r.path().join("stub.sh.record").exists(), "nothing ran");
    }

    // mutation: the usage of a verb that sets a blocked status leaves out the event or the date.
    #[test]
    fn the_usage_of_a_verb_that_needs_a_date_shows_how_to_give_it() {
        let r = typed_repo("title: T\nlifetime: ledger\ntype: task\n", &[]);
        let exe = stub(r.path(), 0);
        let reason = not_done(run_verb(&exe, r.path(), "bugs/bugs", "block", &[]));
        assert_eq!(
            reason,
            "`block` takes the entry first: codescout box bugs/bugs block <entry> \
             '{\"fields\":{\"revisit_when\":\"<the event>\"}}' or \
             '{\"fields\":{\"revisit_by\":\"YYYY-MM-DD\"}}' (read as `edit <entry> --status blocked`)"
        );
    }

    #[test]
    fn names_that_are_not_plain_are_refused_before_a_path_is_built() {
        let r = repo();
        let exe = stub(r.path(), 0);
        for (key, verb) in [
            ("../l", "file"),
            ("l/../l", "file"),
            ("l/l/", "file"),
            ("l", "../file"),
            ("l", "a:b"),
            ("a:b", "file"),
        ] {
            let reason = not_done(run_verb(&exe, r.path(), key, verb, &[]));
            assert!(reason.contains("plain name"), "{key} {verb}: {reason}");
        }
        assert!(!r.path().join("stub.sh.record").exists());
    }

    #[test]
    fn a_key_that_is_no_collection_is_not_done() {
        let r = repo();
        let exe = stub(r.path(), 0);
        let reason = not_done(run_verb(&exe, r.path(), "ghost", "file", &[]));
        assert!(reason.contains("ghost"), "{reason}");
    }

    #[test]
    fn the_verb_runs_through_py_with_the_box_variables_and_nothing_else() {
        let r = repo();
        let exe = stub(r.path(), 7);
        let args = vec!["--flag".to_string(), "two words".to_string()];
        let run = run_verb(&exe, r.path(), "l", "file", &args).unwrap();
        assert_eq!(run.code, 7);
        assert_eq!(
            run.created,
            ["docs/boxes/l/l/new-a.md", "docs/boxes/l/l/new-b.md"]
        );
        // The verbs in the collection's `scripts/` folder are there before the run too: a verb that
        // names one did not create it.
        assert_eq!(
            run.before,
            BTreeSet::from([
                "docs/boxes/l/l/2026-11-10-one.md".to_string(),
                "docs/boxes/l/l/readme.md".to_string(),
                "docs/boxes/l/l/scripts/check.py".to_string(),
                "docs/boxes/l/l/scripts/file.py".to_string()
            ]),
            "before is the files in the folder, taken before the run"
        );
        let record = std::fs::read_to_string(r.path().join("stub.sh.record")).unwrap();
        let lines: Vec<&str> = record.lines().collect();
        let root = r.path().display().to_string();
        let verb_path = r.path().join("docs/boxes/l/l/scripts/file.py");
        assert_eq!(lines[0], "py");
        assert_eq!(lines[1], "--project");
        assert_eq!(lines[2], root);
        assert_eq!(lines[3], verb_path.display().to_string());
        assert_eq!(&lines[4..6], ["--flag", "two words"]);
        assert_eq!(lines[6], "KEY=l/l");
        assert_eq!(lines[7], "DIR=docs/boxes/l/l");
        assert_eq!(
            lines[8],
            format!(
                "STATE={}",
                r.path().join(".codescout/box/state/l/l").display()
            )
        );
        for (line, name) in [(lines[9], "PYTHONPATH"), (lines[10], "PYTHONSAFEPATH")] {
            let own = std::env::var(name).unwrap_or_else(|_| "unset".to_string());
            assert_eq!(
                line.split_once('=').unwrap().1,
                own,
                "{name} is inherited, not set"
            );
        }
    }

    #[test]
    fn the_state_folder_exists_and_ignores_itself_before_the_verb_starts() {
        let r = repo();
        let exe = stub(r.path(), 0);
        run_verb(&exe, r.path(), "l", "file", &[]).unwrap();
        let state = r.path().join(".codescout/box/state/l/l");
        assert_eq!(
            std::fs::read_to_string(state.join(".gitignore"))
                .unwrap()
                .lines()
                .last(),
            Some("*")
        );
        // A second run keeps the file and a verb's own state.
        std::fs::write(state.join("cursor"), "5").unwrap();
        run_verb(&exe, r.path(), "l", "file", &[]).unwrap();
        assert_eq!(std::fs::read_to_string(state.join("cursor")).unwrap(), "5");
    }

    #[test]
    fn the_channel_file_is_outside_the_repository_and_gone_after_the_run() {
        let r = repo();
        let exe = r.path().join("chan.sh");
        std::fs::write(
            &exe,
            "#!/bin/sh\necho \"$CODESCOUT_BOX_CREATED\" > \"$0.path\"\n",
        )
        .unwrap();
        std::fs::set_permissions(&exe, std::fs::Permissions::from_mode(0o755)).unwrap();
        run_verb(&exe, r.path(), "l", "file", &[]).unwrap();
        let path = std::fs::read_to_string(r.path().join("chan.sh.path")).unwrap();
        let path = Path::new(path.trim());
        assert!(
            !path.starts_with(r.path()),
            "{path:?} is inside the repository"
        );
        assert!(!path.exists(), "the channel file is removed");
    }

    #[test]
    fn before_holds_the_files_in_subfolders_too() {
        let r = repo();
        let old = "docs/boxes/l/l/notes/old.md";
        std::fs::create_dir_all(r.path().join("docs/boxes/l/l/notes")).unwrap();
        std::fs::write(r.path().join(old), "x").unwrap();
        let exe = stub(r.path(), 0);
        let run = run_verb(&exe, r.path(), "l", "file", &[]).unwrap();
        assert!(run.before.contains(old), "{:?}", run.before);
        // A verb can write any line into the channel; a line naming a file that already existed
        // is in `before`, which is how the commit step tells it from a new file.
        let forged = "docs/boxes/l/l/notes/old.md";
        let exe = r.path().join("forge.sh");
        std::fs::write(
            &exe,
            format!("#!/bin/sh\necho {forged} >> \"$CODESCOUT_BOX_CREATED\"\n"),
        )
        .unwrap();
        std::fs::set_permissions(&exe, std::fs::Permissions::from_mode(0o755)).unwrap();
        let run = run_verb(&exe, r.path(), "l", "file", &[]).unwrap();
        assert_eq!(run.created, [forged]);
        assert!(run.before.contains(forged));
    }

    #[test]
    fn a_box_folder_that_cannot_be_read_is_an_error_and_not_an_empty_before() {
        let r = repo();
        let sub = r.path().join("docs/boxes/l/l/locked");
        std::fs::create_dir_all(&sub).unwrap();
        std::fs::set_permissions(&sub, std::fs::Permissions::from_mode(0o000)).unwrap();
        let readable = std::fs::read_dir(&sub).is_ok();
        let exe = stub(r.path(), 0);
        let result = run_verb(&exe, r.path(), "l", "file", &[]);
        std::fs::set_permissions(&sub, std::fs::Permissions::from_mode(0o755)).unwrap();
        if readable {
            return; // running as root: the permission does not stop the read
        }
        let err = result.unwrap_err();
        // The collection load reads the same folders first and refuses; either way the verb does
        // not start and `before` is never an empty guard.
        assert!(format!("{err:#}").contains("locked"), "{err:#}");
        assert!(
            !r.path().join("stub.sh.record").exists(),
            "the verb did not start"
        );
    }

    #[test]
    fn a_binary_that_cannot_be_spawned_is_an_error_naming_it() {
        let r = repo();
        let err = run_verb(
            Path::new("/nonexistent/codescout"),
            r.path(),
            "l",
            "file",
            &[],
        )
        .unwrap_err();
        assert!(
            format!("{err:#}").contains("/nonexistent/codescout"),
            "{err:#}"
        );
    }

    #[test]
    fn check_is_accepted_here_because_the_dispatcher_reserves_it() {
        let r = repo();
        let exe = stub(r.path(), 0);
        let run = run_verb(&exe, r.path(), "l", "check", &[]).unwrap();
        assert_eq!(run.code, 0);
    }
    #[test]
    fn files_in_is_an_error_for_a_folder_that_does_not_exist() {
        let r = repo();
        let err = files_in(r.path(), "docs/boxes/ghost/ghost").unwrap_err();
        assert!(
            format!("{err:#}").contains("cannot read the box folder"),
            "{err:#}"
        );
    }
    #[test]
    fn the_print_names_the_reason_and_every_path_when_nothing_was_committed() {
        let ran = VerbRun {
            code: 0,
            created: vec!["d/a.md".into(), "d/b.md".into()],
            before: BTreeSet::new(),
            stdout_tail: String::new(),
            stderr_tail: String::new(),
        };
        let mut out = Vec::new();
        let code = conclude(
            Ok(CommitOutcome::NotCommitted {
                reason: "the verb created no clean file".into(),
                paths: ran.created.clone(),
            }),
            &ran,
            &mut out,
        );
        assert_eq!(code, 0);
        assert_eq!(
            String::from_utf8(out).unwrap(),
            "not committed: the verb created no clean file\n  d/a.md\n  d/b.md\n"
        );
        // No file, no line: a verb that files nothing prints nothing.
        let mut out = Vec::new();
        let none = VerbRun {
            created: vec![],
            ..ran
        };
        let reason = "x".to_string();
        conclude(
            Ok(CommitOutcome::NotCommitted {
                reason,
                paths: vec![],
            }),
            &none,
            &mut out,
        );
        assert!(out.is_empty());
    }

    #[test]
    fn a_refused_commit_and_a_step_that_could_not_run_exit_1_and_name_the_files() {
        let ran = VerbRun {
            code: 0,
            created: vec!["d/a.md".into()],
            before: BTreeSet::new(),
            stdout_tail: String::new(),
            stderr_tail: String::new(),
        };
        let mut out = Vec::new();
        let failed = Ok(CommitOutcome::Failed {
            reason: "git commit refused: nope".into(),
            paths: ran.created.clone(),
        });
        assert_eq!(conclude(failed, &ran, &mut out), 1);
        let text = String::from_utf8(out).unwrap();
        assert_eq!(
            text,
            "not committed: git commit refused: nope\n  d/a.md (left in the working tree)\n"
        );

        // A commit that stands is never "not committed", and its files are not "left" anywhere.
        let mut out = Vec::new();
        let stands = Ok(CommitOutcome::CommitStands {
            reason: "git commit succeeded; then git log could not run".into(),
            paths: ran.created.clone(),
        });
        assert_eq!(conclude(stands, &ran, &mut out), 1);
        let text = String::from_utf8(out).unwrap();
        assert!(
            text.contains("commit step failed after the commit succeeded: git commit succeeded"),
            "{text}"
        );
        assert!(text.contains("\nthe commit holds:\n  d/a.md\n"), "{text}");
        assert!(text.contains("d/a.md"), "{text}");
        assert!(!text.contains("not committed"), "{text}");
        assert!(!text.contains("left in the working tree"), "{text}");
        // The other variant keeps its wording.
        assert!(!text.contains("(left"), "{text}");

        // A stand whose commit holds none of the files lists none and does not say it holds them.
        let mut out = Vec::new();
        let gone = Ok(CommitOutcome::CommitStands {
            reason: "r".into(),
            paths: vec![],
        });
        assert_eq!(conclude(gone, &ran, &mut out), 1);
        let text = String::from_utf8(out).unwrap();
        assert_eq!(
            text,
            "commit step failed after the commit succeeded: r\nthe commit holds none of the files the verb created\n"
        );

        // `Err` after the verb ran is no `NOT DONE`: exit 1, and the created paths are printed.
        let mut out = Vec::new();
        let err = Err(anyhow::anyhow!("cannot run git"));
        assert_eq!(conclude(err, &ran, &mut out), 1);
        let text = String::from_utf8(out).unwrap();
        assert!(
            text.contains("cannot run git") && text.contains("d/a.md"),
            "{text}"
        );
    }

    #[test]
    fn a_failing_verb_is_not_committed_and_its_code_passes_through() {
        let r = repo();
        let exe = stub(r.path(), 3);
        assert_eq!(
            run_and_commit(
                &exe,
                r.path(),
                "l",
                "file",
                &[],
                &Recorder::none(),
                &mut String::new()
            )
            .unwrap(),
            3
        );
    }

    #[test]
    fn a_failed_verb_that_created_files_says_so() {
        let ran = VerbRun {
            code: 3,
            created: vec!["d/a.md".into()],
            before: Default::default(),
            stdout_tail: String::new(),
            stderr_tail: String::new(),
        };
        let mut out = Vec::new();
        say_failed_verb(&ran, &mut out);
        let text = String::from_utf8(out).unwrap();
        assert!(text.contains("not committed: the verb exited 3"), "{text}");
        assert!(text.contains("d/a.md"), "{text}");
        let none = VerbRun {
            created: vec![],
            ..ran
        };
        let mut out = Vec::new();
        say_failed_verb(&none, &mut out);
        assert!(out.is_empty());
    }

    #[test]
    fn a_failing_verb_that_created_files_prints_through_run_and_commit() {
        // The stub exits 3 after reporting two created paths: the print reaches the writer given
        // to `run_and_commit_to`, and the verb's code passes through.
        let r = repo();
        let exe = stub(r.path(), 3);
        let mut out = Vec::new();
        let code = run_and_commit_to(
            &exe,
            r.path(),
            "l",
            "file",
            &[],
            &Recorder::none(),
            &mut out,
            &mut String::new(),
        )
        .unwrap();
        assert_eq!(code, 3);
        let text = String::from_utf8(out).unwrap();
        assert!(text.contains("not committed: the verb exited 3"), "{text}");
        assert!(
            text.contains("  docs/boxes/l/l/new-a.md (left in the working tree)"),
            "{text}"
        );
    }

    #[test]
    fn a_verb_that_exits_0_with_nothing_to_commit_exits_0() {
        // The stub reports two paths it never wrote, in a folder that is no git repository: nothing
        // is committed and that is no failure.
        let r = repo();
        let exe = stub(r.path(), 0);
        assert_eq!(
            run_and_commit(
                &exe,
                r.path(),
                "l",
                "file",
                &[],
                &Recorder::none(),
                &mut String::new()
            )
            .unwrap(),
            0
        );
    }

    #[test]
    fn run_and_commit_keeps_the_refusal_of_a_missing_verb() {
        let r = repo();
        let exe = stub(r.path(), 0);
        let reason = not_done_code(run_and_commit(
            &exe,
            r.path(),
            "l",
            "nope",
            &[],
            &Recorder::none(),
            &mut String::new(),
        ));
        assert!(reason.contains("\"nope\""), "{reason}");
    }

    // mutation: set the box variables for a root verb; create the state folder; look the script up in
    // a box folder instead of the root; accept a script with a core name.
    #[test]
    fn a_root_verb_runs_through_py_with_the_project_and_no_box_variables() {
        let r = repo();
        std::fs::create_dir_all(r.path().join("docs/boxes/scripts")).unwrap();
        std::fs::write(
            r.path().join("docs/boxes/scripts/top.py"),
            "\"\"\"Top.\"\"\"\n",
        )
        .unwrap();
        let exe = stub(r.path(), 0);
        let ran = run_root_verb(&exe, r.path(), "top", &["{}".to_string()]).unwrap();
        assert_eq!(ran.code, 0);
        let record = std::fs::read_to_string(format!("{}.record", exe.display())).unwrap();
        let lines: Vec<&str> = record.lines().collect();
        assert_eq!(lines[0], "py");
        assert_eq!(lines[1], "--project");
        assert_eq!(lines[2], r.path().to_str().unwrap());
        assert!(lines[3].ends_with("docs/boxes/scripts/top.py"), "{lines:?}");
        assert_eq!(lines[4], "{}");
        for unset in ["KEY=", "DIR=", "STATE="] {
            assert!(lines.contains(&unset), "{unset} must be empty: {lines:?}");
        }
        assert!(
            !r.path().join(".codescout/box/state").exists(),
            "no box state"
        );
    }

    #[test]
    fn a_missing_root_verb_is_refused_and_the_root_verbs_are_named() {
        let r = repo();
        std::fs::create_dir_all(r.path().join("docs/boxes/scripts")).unwrap();
        std::fs::write(
            r.path().join("docs/boxes/scripts/top.py"),
            "\"\"\"Top.\"\"\"\n",
        )
        .unwrap();
        std::fs::write(
            r.path().join("docs/boxes/scripts/list.py"),
            "\"\"\"L.\"\"\"\n",
        )
        .unwrap();
        let exe = stub(r.path(), 0);
        let why = not_done(run_root_verb(&exe, r.path(), "nope", &[]));
        assert!(why.contains("\"nope\"") && why.contains("top"), "{why}");
        // A core name never runs a script, so `list.py` is not a root verb either.
        let why = not_done(run_root_verb(&exe, r.path(), "list", &[]));
        assert!(why.contains("\"list\""), "{why}");
    }

    /// A root verb `top` and a stub, with the stub still open for writing: an exec of it fails with
    /// `ETXTBSY` until the returned handle is dropped.
    fn busy_stub(r: &Path) -> (std::path::PathBuf, std::fs::File) {
        let scripts = r.join("docs/boxes/scripts");
        std::fs::create_dir_all(&scripts).unwrap();
        std::fs::write(scripts.join("top.py"), "\"\"\"Top.\"\"\"\n").unwrap();
        let exe = stub(r, 0);
        let held = std::fs::OpenOptions::new().append(true).open(&exe).unwrap();
        (exe, held)
    }

    #[test]
    fn a_script_still_open_for_writing_is_run_once_it_is_closed() {
        let r = repo();
        let (exe, held) = busy_stub(r.path());
        let closer = std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(150));
            drop(held);
        });
        let ran = run_root_verb(&exe, r.path(), "top", &[]).unwrap();
        closer.join().unwrap();
        assert_eq!(ran.code, 0);
    }

    #[test]
    fn a_script_that_stays_busy_is_reported_as_not_runnable() {
        let r = repo();
        let (exe, _held) = busy_stub(r.path());
        let err = run_root_verb(&exe, r.path(), "top", &[]).unwrap_err();
        let text = format!("{err:#}");
        assert!(text.contains("cannot run"), "{text}");
        assert!(text.contains("Text file busy"), "{text}");
    }

    fn not_done_code(r: Result<i32>) -> String {
        r.unwrap_err().downcast::<NotDone>().unwrap().0
    }
    // ---- a batched box records the files a script verb created ---------------------------------

    use super::super::batch::{self, Blob};
    use super::super::commit::tests::{readme_line, repo_with_readme, T};

    const NEW_A: &str = "docs/boxes/l/l/new-a.md";
    const NEW_B: &str = "docs/boxes/l/l/new-b.md";

    /// A stand-in for the `codescout` binary that really writes `files` (repo-relative) in the
    /// project it is given, reports each as created and exits with `code`. It lives in `dir`.
    fn stub_writing(dir: &Path, files: &[&str], code: i32) -> std::path::PathBuf {
        let path = dir.join("stub-writing.sh");
        let mut text = String::from("#!/bin/sh\n");
        for f in files {
            // `$3` is the project: the argv is `py --project <root> <script>`.
            text.push_str(&format!(
                "printf 'made\\n' > \"$3/{f}\"\necho {f} >> \"$CODESCOUT_BOX_CREATED\"\n"
            ));
        }
        text.push_str(&format!("exit {code}\n"));
        std::fs::write(&path, text).unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
        path
    }

    /// A git repository with the box `l` (`commit: batched`) and its verb `file`.
    fn batched_repo() -> T {
        let t = repo_with_readme(&readme_line("commit: batched\n"));
        t.write("docs/boxes/l/l/scripts/file.py", "\"\"\"File.\"\"\"\n");
        t
    }

    fn session(sid: &str) -> Recorder {
        Recorder::new(Some(sid.to_string()), None)
    }

    /// `run_and_commit_to` in `t` as the session `rec`; the exit code and what went to `out`.
    fn run_in(
        exe: &Path,
        root: &Path,
        rec: &Recorder,
        reason: &mut String,
    ) -> Result<(i32, String)> {
        let mut out = Vec::new();
        let code = run_and_commit_to(exe, root, "l", "file", &[], rec, &mut out, reason)?;
        Ok((code, String::from_utf8(out).unwrap()))
    }

    // mutation: `run_and_commit_to` commits a batched box's files, or records none.
    #[test]
    fn run_and_commit_records_the_files_a_script_verb_created_in_a_batched_box() {
        let t = batched_repo();
        let tools = tempfile::tempdir().unwrap();
        let exe = stub_writing(tools.path(), &[NEW_A, NEW_B], 0);
        let head = t.g(&["rev-parse", "HEAD"]);
        let (code, out) = run_in(&exe, t.repo.path(), &session("s1"), &mut String::new()).unwrap();
        assert_eq!(code, 0, "{out}");
        assert_eq!(
            out,
            "pending: committed at the end of the turn (codescout box flush)\n"
        );
        assert_eq!(t.g(&["rev-parse", "HEAD"]), head, "no commit");
        let set = batch::read_records(t.repo.path()).unwrap();
        let recs: Vec<_> = set.by_session.get("s1").cloned().unwrap_or_default();
        let paths: Vec<&str> = recs.iter().map(|r| r.path.as_str()).collect();
        assert_eq!(paths, [NEW_A, NEW_B]);
        for r in &recs {
            assert_eq!((r.verb.as_str(), r.box_key.as_str()), ("file", "l"));
            assert_eq!(r.pre, Blob::Absent);
            assert_eq!(r.post, Blob::Id(t.g(&["hash-object", &r.path])), "{r:?}");
        }
    }

    // mutation: a script verb of a batched box with no session id records instead of committing.
    #[test]
    fn a_script_verb_of_a_batched_box_without_a_session_id_commits_at_once() {
        let t = batched_repo();
        let tools = tempfile::tempdir().unwrap();
        let exe = stub_writing(tools.path(), &[NEW_A], 0);
        let head = t.g(&["rev-parse", "HEAD"]);
        let (code, out) =
            run_in(&exe, t.repo.path(), &Recorder::none(), &mut String::new()).unwrap();
        assert_eq!(code, 0, "{out}");
        assert!(out.starts_with("committed "), "{out}");
        assert!(!out.contains("batched"), "{out}");
        assert_eq!(t.g(&["rev-parse", "HEAD~1"]), head);
        assert!(!t.repo.path().join(batch::BATCH_DIR).exists(), "no record");
    }

    // mutation: a script verb lands its files with no guard, or a refused write exits 0, or the
    // reason does not reach the row of the run.
    #[test]
    fn the_files_of_a_script_verb_are_not_committed_on_a_spent_branch() {
        let t = batched_repo();
        crate::cli::boxes::guard::tests::spend(t.repo.path());
        let tools = tempfile::tempdir().unwrap();
        let head = t.g(&["rev-parse", "HEAD"]);
        for (rec, file) in [(session("s1"), NEW_A), (Recorder::none(), NEW_B)] {
            let exe = stub_writing(tools.path(), &[file], 0);
            let mut reason = String::new();
            let (code, out) = run_in(&exe, t.repo.path(), &rec, &mut reason).unwrap();
            assert_eq!(code, 1, "{out}");
            assert!(
                reason.starts_with("not committed: work is spent: "),
                "{reason}"
            );
            assert_eq!(reason.lines().count(), 1, "a row is one line: {reason}");
            assert!(
                reason.ends_with(&format!("left in the working tree: {file}")),
                "{reason}"
            );
            let remedy = out.strip_prefix(&format!("{reason}\n")).expect(&out);
            // Add a worktree on the target, take the files there and commit, remove it.
            let lines: Vec<&str> = remedy.lines().collect();
            assert_eq!(lines.len(), 4, "{out}");
            assert!(lines[0].contains(" worktree add "), "{out}");
            assert!(lines[1].starts_with("# if a line fails, "), "{out}");
            assert!(lines[2].contains(" commit -m "), "{out}");
            assert!(lines[3].contains(" worktree remove "), "{out}");
            assert!(!remedy.contains(" switch "), "{out}");
        }
        assert_eq!(t.g(&["rev-parse", "HEAD"]), head);
        assert!(!t.repo.path().join(batch::BATCH_DIR).exists(), "no record");
        // A verb that wrote nothing has nothing to refuse and nothing to say.
        let exe = stub_writing(tools.path(), &[], 0);
        let (code, out) = run_in(&exe, t.repo.path(), &session("s1"), &mut String::new()).unwrap();
        assert_eq!((code, out.as_str()), (0, ""));
    }

    // mutation: the verb of a whole box prints the notes once for each collection it wrote into.
    #[test]
    fn a_box_verb_that_writes_into_two_collections_says_the_notes_once() {
        let t = batched_repo();
        t.write(
            "docs/boxes/l/m/readme.md",
            &readme_line("commit: batched\n"),
        );
        t.write("docs/boxes/l/scripts/both.py", "\"\"\"Both.\"\"\"\n");
        t.g(&["checkout", "-q", "-b", "work"]);
        t.g(&["branch", "dev"]);
        t.g(&[
            "symbolic-ref",
            "refs/remotes/origin/HEAD",
            "refs/remotes/origin/dev",
        ]);
        let tools = tempfile::tempdir().unwrap();
        let exe = stub_writing(tools.path(), &[NEW_A, "docs/boxes/l/m/new-c.md"], 0);
        let mut out = Vec::new();
        let code = run_box_and_commit_to(
            &exe,
            t.repo.path(),
            &Key::parse("l").unwrap(),
            "both",
            &[],
            &session("s1"),
            &mut out,
            &mut String::new(),
        )
        .unwrap();
        let out = String::from_utf8(out).unwrap();
        assert_eq!(code, 0, "{out}");
        assert_eq!(
            out,
            format!(
                "{PENDING}\n{PENDING}\n\
                 box: this checkout is on work, not dev; the entry travels with work\n"
            )
        );
    }

    // mutation: the filter of `commit::refusal` is skipped for a recorded file.
    #[test]
    fn a_file_the_commit_step_would_refuse_is_not_recorded() {
        let t = batched_repo();
        let tools = tempfile::tempdir().unwrap();
        // The verb reports a file that was there before it ran.
        t.write(NEW_A, "mine\n");
        let exe = stub_writing(tools.path(), &[NEW_A], 0);
        let (code, out) = run_in(&exe, t.repo.path(), &session("s1"), &mut String::new()).unwrap();
        assert_eq!(code, 0, "{out}");
        assert!(
            out.starts_with(&format!(
                "not committed: {NEW_A} existed before the verb ran\n  {NEW_A}\n"
            )),
            "{out}"
        );
        assert!(!t.repo.path().join(batch::BATCH_DIR).exists(), "no record");
    }

    #[test]
    fn a_script_verb_that_creates_nothing_records_nothing() {
        let t = batched_repo();
        let tools = tempfile::tempdir().unwrap();
        let exe = stub_writing(tools.path(), &[], 0);
        let (code, out) = run_in(&exe, t.repo.path(), &session("s1"), &mut String::new()).unwrap();
        assert_eq!((code, out.as_str()), (0, ""));
        assert!(!t.repo.path().join(batch::BATCH_DIR).exists(), "no record");
    }

    #[test]
    fn a_failing_script_verb_records_nothing() {
        let t = batched_repo();
        let tools = tempfile::tempdir().unwrap();
        let exe = stub_writing(tools.path(), &[NEW_A], 3);
        let (code, out) = run_in(&exe, t.repo.path(), &session("s1"), &mut String::new()).unwrap();
        assert_eq!(code, 3);
        assert!(out.contains("not committed: the verb exited 3"), "{out}");
        assert!(!t.repo.path().join(batch::BATCH_DIR).exists(), "no record");
    }

    /// A batched box's script verb run from a linked worktree, with the checkout opted in to the
    /// derived index (the line in `.gitignore`) or not: the run and the record around the verb ask no
    /// opt-in and no worktree check, so the verb runs and its file is recorded in the worktree,
    /// and the main checkout is as it was. The stub verb writes its file directly; a real verb's
    /// own `doc` writes are guarded by themselves. No derived index is made in either checkout.
    fn a_batched_script_verb_runs_in_a_worktree_and_records_there(opted_in: bool) {
        let t = batched_repo();
        if opted_in {
            t.write(".gitignore", "/.codescout/derived.db*\n");
            t.g(&["add", ".gitignore"]);
            t.g(&["commit", "-q", "-m", "opt in"]);
        }
        let wt = t.repo.path().join("wt");
        t.g(&["worktree", "add", "-q", wt.to_str().unwrap()]);
        let wt = std::fs::canonicalize(&wt).unwrap();
        // The worktree holds the committed readme but not the untracked verb: copy it.
        std::fs::create_dir_all(wt.join("docs/boxes/l/l/scripts")).unwrap();
        std::fs::write(
            wt.join("docs/boxes/l/l/scripts/file.py"),
            "\"\"\"File.\"\"\"\n",
        )
        .unwrap();
        let tools = tempfile::tempdir().unwrap();
        let exe = stub_writing(tools.path(), &[NEW_A], 0);
        let head_of = |p: &Path| {
            git2::Repository::open(p)
                .unwrap()
                .head()
                .unwrap()
                .target()
                .unwrap()
        };
        let (main_head, wt_head) = (head_of(t.repo.path()), head_of(&wt));

        let (code, out) = run_in(&exe, &wt, &session("sess-w"), &mut String::new()).unwrap();

        assert_eq!(code, 0, "{out}");
        assert_eq!(
            out,
            "pending: committed at the end of the turn (codescout box flush)\n"
        );
        assert!(wt.join(NEW_A).is_file(), "the verb ran in the worktree");
        let set = batch::read_records(&wt).unwrap();
        let recs = set.by_session.get("sess-w").cloned().unwrap_or_default();
        assert_eq!(
            recs.iter().map(|r| r.path.as_str()).collect::<Vec<_>>(),
            [NEW_A],
            "the worktree's own state folder holds the record"
        );
        assert!(
            !t.repo.path().join(batch::BATCH_DIR).exists(),
            "the main checkout holds no record"
        );
        assert_eq!(head_of(t.repo.path()), main_head, "main did not move");
        assert_eq!(
            head_of(&wt),
            wt_head,
            "nothing is committed in the worktree"
        );
        for root in [t.repo.path(), wt.as_path()] {
            assert!(
                !root.join(".codescout/derived.db").exists(),
                "no derived index is made in {root:?}"
            );
        }
    }

    // mutation: refuse a batched box's script verb in every linked worktree, or record in the main
    // checkout's state folder.
    #[test]
    fn a_script_verb_of_a_batched_box_runs_in_an_opted_in_worktree_and_records_there() {
        a_batched_script_verb_runs_in_a_worktree_and_records_there(true);
    }

    // The same run in a worktree of a checkout that has not opted in: the run and the record ask no
    // opt-in.
    // mutation: refuse a batched box's script verb in a worktree of a checkout without the opt-in.
    #[test]
    fn a_script_verb_of_a_batched_box_runs_in_a_worktree_without_the_opt_in_and_records_there() {
        a_batched_script_verb_runs_in_a_worktree_and_records_there(false);
    }
}
