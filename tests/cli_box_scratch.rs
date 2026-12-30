//! `codescout box scratch`, through the real binary: the box of one session lives under the
//! resident root, outside the checkout, so the checkout stays clean; the root view reports and
//! expires the boxes of other sessions.
//!
//! Every spawned process gets its whole environment from its `Command` (`env_clear`, then only what
//! the test names): `CODESCOUT_RESIDENT_ROOT` is a temp dir outside the checkout, `HOME` is an empty
//! temp dir (no session registry, so every other session is `Unknown` and counts as gone), and the
//! session id comes from the test, never from the developer's shell. The test process's own
//! environment is never changed (`docs/conventions/test-env-isolation.md`, rule A).
//!
//! Run with: `cargo test --test cli_box_scratch`

// Windows: not run, the runner is untested there by design.
#![cfg(unix)]

use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::time::{Duration, SystemTime};

struct Fx {
    _tmp: tempfile::TempDir,
    /// The checkout.
    root: PathBuf,
    /// `CODESCOUT_RESIDENT_ROOT`, outside the checkout.
    resident: PathBuf,
    home: PathBuf,
    state: PathBuf,
}

impl Fx {
    /// `<resident>/<repo>/boxes`: where the scratch boxes of the sessions are.
    fn boxes(&self) -> PathBuf {
        self.resident.join("proj").join("boxes")
    }

    /// The scratch folder of a session, and its collection folder.
    fn collection_of(&self, session: &str) -> PathBuf {
        self.boxes()
            .join(session)
            .join("docs/boxes/scratch/scratch")
    }
}

/// A real git checkout `proj` with one commit, a resident root beside it, and an empty `HOME`.
fn fx() -> Fx {
    let tmp = tempfile::tempdir().unwrap();
    let base = tmp.path().to_path_buf();
    let root = base.join("proj");
    let resident = base.join("resident");
    let home = base.join("home");
    let state = base.join("state");
    for d in [&root, &resident, &home, &state] {
        std::fs::create_dir_all(d).unwrap();
    }
    std::fs::create_dir_all(root.join(".codescout")).unwrap();
    std::fs::write(
        root.join(".codescout/project.toml"),
        "[project]\nname = \"t\"\n[security]\nwrite_lock_timeout_secs = 1\n",
    )
    .unwrap();
    // The opt-in line a `doc` write asks for (the batched ledger of `with_due_record` needs it).
    std::fs::write(
        root.join(".gitignore"),
        ".hidden/\n/.codescout/derived.db*\n",
    )
    .unwrap();
    std::fs::write(state.join("workspace.toml"), "").unwrap();
    std::fs::write(state.join("no-startup.env"), "").unwrap();
    let fx = Fx {
        _tmp: tmp,
        root,
        resident,
        home,
        state,
    };
    git(&fx.root, &["init", "-q", "-b", "trunk"]);
    git(&fx.root, &["config", "user.name", "t"]);
    git(&fx.root, &["config", "user.email", "t@example.com"]);
    git(&fx.root, &["config", "commit.gpgsign", "false"]);
    let hooks = fx.root.join(".git/no-hooks");
    std::fs::create_dir_all(&hooks).unwrap();
    git(
        &fx.root,
        &["config", "core.hooksPath", hooks.to_str().unwrap()],
    );
    commit_all(&fx);
    fx
}

/// `git` in `dir` with the variables that redirect git removed.
fn git_command(dir: &Path) -> Command {
    let mut cmd = Command::new("git");
    cmd.arg("-C").arg(dir);
    for v in [
        "GIT_DIR",
        "GIT_INDEX_FILE",
        "GIT_WORK_TREE",
        "GIT_PREFIX",
        "GIT_COMMON_DIR",
        "GIT_OBJECT_DIRECTORY",
        "GIT_ALTERNATE_OBJECT_DIRECTORIES",
        "GIT_NAMESPACE",
    ] {
        cmd.env_remove(v);
    }
    cmd
}

fn git(dir: &Path, args: &[&str]) -> String {
    let out = git_command(dir).args(args).output().unwrap();
    assert!(out.status.success(), "git {args:?}: {:?}", out.stderr);
    String::from_utf8_lossy(&out.stdout).trim().to_string()
}

fn commit_all(fx: &Fx) {
    git(&fx.root, &["add", "-A"]);
    git(&fx.root, &["commit", "-q", "-m", "state"]);
}

/// The ids a call runs as: the Claude Code one and the Codex one (each `None` is removed).
#[derive(Clone, Copy, Default)]
struct Ids<'a> {
    claude: Option<&'a str>,
    codex: Option<&'a str>,
}

fn claude(id: &str) -> Ids<'_> {
    Ids {
        claude: Some(id),
        codex: None,
    }
}

/// `codescout box <args>` in `dir`, with an environment made of nothing but what is named here.
fn run_in(fx: &Fx, dir: &Path, ids: Ids<'_>, args: &[&str]) -> Output {
    run_with(fx, dir, ids, args, None)
}

/// [`run_in`] with the file `stdin` (when given) as the standard input.
fn run_with(fx: &Fx, dir: &Path, ids: Ids<'_>, args: &[&str], stdin: Option<&Path>) -> Output {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_codescout"));
    cmd.arg("box")
        .args(args)
        .current_dir(dir)
        .env_clear()
        .env("PATH", std::env::var_os("PATH").unwrap_or_default())
        .env("HOME", &fx.home)
        .env("CODESCOUT_RESIDENT_ROOT", &fx.resident)
        .env("XDG_STATE_HOME", &fx.state)
        .env("XDG_CACHE_HOME", fx.state.join("cache"))
        .env("LIBRARIAN_WORKSPACE", fx.state.join("workspace.toml"))
        .env("LIBRARIAN_DB", fx.state.join("catalog.db"))
        .env("CODESCOUT_ENV_FILE", fx.state.join("no-startup.env"))
        .env("CODESCOUT_QDRANT_URL", "http://127.0.0.1:1");
    if let Some(id) = ids.claude {
        cmd.env("CLAUDE_CODE_SESSION_ID", id);
    }
    if let Some(id) = ids.codex {
        cmd.env("CODEX_SESSION_ID", id);
    }
    cmd.stdin(match stdin {
        Some(path) => std::process::Stdio::from(std::fs::File::open(path).unwrap()),
        None => std::process::Stdio::null(),
    });
    cmd.output().unwrap()
}

fn boxed(fx: &Fx, ids: Ids<'_>, args: &[&str]) -> Output {
    run_in(fx, &fx.root, ids, args)
}

fn out(o: &Output) -> String {
    String::from_utf8_lossy(&o.stdout).to_string()
}

/// The first line of stdout.
fn first_line(o: &Output) -> String {
    out(o).lines().next().unwrap_or_default().to_string()
}

/// The key of the entry a `scratch add --json` made.
fn key_of(o: &Output) -> String {
    let text = out(o);
    let line = text
        .lines()
        .find(|l| l.starts_with('{'))
        .unwrap_or_else(|| panic!("no JSON line: {text}"));
    let v: serde_json::Value = serde_json::from_str(line).unwrap();
    v["key"]
        .as_str()
        .unwrap_or_else(|| panic!("{v}"))
        .to_string()
}

fn err(o: &Output) -> String {
    String::from_utf8_lossy(&o.stderr).to_string()
}

fn all(o: &Output) -> String {
    format!("{}{}", out(o), err(o))
}

fn ok(o: &Output) -> &Output {
    assert_eq!(o.status.code(), Some(0), "{}", all(o));
    o
}

/// Everything git sees of the checkout, ignored and untracked files included (the fixture ignores
/// nothing, so a scratch call that writes any file inside the checkout shows here).
fn status(fx: &Fx) -> String {
    git(
        &fx.root,
        &[
            "status",
            "--porcelain",
            "--ignored",
            "--untracked-files=all",
        ],
    )
}

/// Every file of the checkout outside `.git`, with its size, sorted: a second line of defence next to
/// [`status`] (it does not depend on any ignore rule).
fn listing(fx: &Fx) -> Vec<(PathBuf, u64)> {
    files_under(&fx.root)
        .into_iter()
        .filter(|f| !f.starts_with(fx.root.join(".git")))
        .map(|f| {
            let len = std::fs::metadata(&f).unwrap().len();
            (f, len)
        })
        .collect()
}

/// Every file below `dir` (not folders), sorted.
fn files_under(dir: &Path) -> Vec<PathBuf> {
    let mut found = Vec::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        for e in std::fs::read_dir(&d).unwrap() {
            let e = e.unwrap();
            if e.file_type().unwrap().is_dir() {
                stack.push(e.path());
            } else {
                found.push(e.path());
            }
        }
    }
    found.sort();
    found
}

/// Set the modification time of EVERY file below `dir` to `age` ago. Nothing may be written below
/// `dir` afterwards: a write refreshes the time.
fn age_files(dir: &Path, age: Duration) {
    let then = SystemTime::now() - age;
    for f in files_under(dir) {
        std::fs::File::options()
            .write(true)
            .open(&f)
            .unwrap()
            .set_modified(then)
            .unwrap();
    }
}

const DAY: Duration = Duration::from_secs(86_400);

// mutation: write the scratch box under the checkout instead of the resident root; the status is
// then dirty and the file is not under the resident root.
#[test]
fn a_scratch_add_leaves_the_checkout_clean_and_lands_under_the_resident_root() {
    let fx = fx();
    assert_eq!(status(&fx), "", "the fixture starts clean");
    let before = listing(&fx);
    let head = git(&fx.root, &["rev-parse", "HEAD"]);

    let o = boxed(
        &fx,
        claude("s-1"),
        &["scratch", "add", "--kind", "note", "--title", "x"],
    );
    ok(&o);
    assert!(
        !out(&o).trim().is_empty(),
        "the key is printed: {}",
        all(&o)
    );

    assert_eq!(status(&fx), "", "git status --ignored is empty");
    assert_eq!(listing(&fx), before, "no file of the checkout changed");
    assert_eq!(git(&fx.root, &["rev-parse", "HEAD"]), head, "no commit");
    let files = files_under(&fx.collection_of("s-1"));
    let names: Vec<String> = files
        .iter()
        .map(|f| f.file_name().unwrap().to_string_lossy().to_string())
        .collect();
    assert!(names.iter().any(|n| n == "readme.md"), "{names:?}");
    assert!(
        names.iter().any(|n| n.ends_with("-x.md")),
        "the entry file is there: {names:?}"
    );
    assert!(
        files.iter().all(|f| f.starts_with(&fx.resident)),
        "{files:?}"
    );
    assert!(
        !fx.root.join("docs").exists(),
        "nothing was written under the checkout's docs"
    );
}

// mutation: drop `plan`, `friction` or `residual` from the template's `entry_kinds`; the add is
// then refused and the list shows fewer than three entries.
#[test]
fn scratch_add_takes_plan_friction_and_residual() {
    let fx = fx();
    for kind in ["plan", "friction", "residual"] {
        let o = boxed(
            &fx,
            claude("s-1"),
            &[
                "scratch",
                "add",
                "--kind",
                kind,
                "--title",
                &format!("t{kind}"),
            ],
        );
        ok(&o);
    }
    let list = out(ok(&boxed(&fx, claude("s-1"), &["scratch", "list"])));
    for kind in ["plan", "friction", "residual"] {
        assert!(list.contains(&format!("t{kind}")), "{kind}: {list}");
    }
    assert_eq!(
        list.matches("open").count(),
        3,
        "three open entries: {list}"
    );
}

// mutation: key the box by the process id or a fresh id per call instead of the session id; the
// second call then makes another box.
#[test]
fn a_second_process_with_the_same_id_adds_into_the_same_box() {
    let fx = fx();
    let before = listing(&fx);
    let first = key_of(ok(&boxed(
        &fx,
        claude("s-1"),
        &["scratch", "add", "--json", "--title", "one"],
    )));
    let second = key_of(ok(&boxed(
        &fx,
        claude("s-1"),
        &["scratch", "add", "--json", "--title", "two"],
    )));
    assert_ne!(first, second);

    let boxes: Vec<_> = std::fs::read_dir(fx.boxes())
        .unwrap()
        .map(|e| e.unwrap().file_name())
        .collect();
    assert_eq!(boxes, ["s-1"], "one box folder");
    let entries = files_under(&fx.collection_of("s-1"))
        .into_iter()
        .filter(|f| f.file_name().unwrap() != "readme.md")
        .count();
    assert_eq!(entries, 2, "both entries are in the one box");
    let list = out(ok(&boxed(&fx, claude("s-1"), &["scratch", "list"])));
    assert!(list.contains(&first) && list.contains(&second), "{list}");
    assert_eq!(status(&fx), "");
    assert_eq!(listing(&fx), before, "no file of the checkout changed");
}

// mutation: read only CLAUDE_CODE_SESSION_ID; the call then refuses for want of a session id.
#[test]
fn a_codex_session_id_alone_creates_that_sessions_box() {
    let fx = fx();
    let before = listing(&fx);
    let ids = Ids {
        claude: None,
        codex: Some("codex-7"),
    };
    ok(&boxed(
        &fx,
        ids,
        &["scratch", "add", "--title", "from codex"],
    ));
    // A Codex id names its folder with the prefix `_codex-`.
    assert!(
        fx.collection_of("_codex-codex-7")
            .join("readme.md")
            .is_file(),
        "{:?}",
        files_under(&fx.resident)
    );
    assert_eq!(status(&fx), "");
    assert_eq!(listing(&fx), before, "no file of the checkout changed");
}

// mutation: leave the `Promoted from` line out of the body `promote` files, or file the title only.
#[test]
fn promote_files_the_whole_entry_in_the_target_with_a_promoted_from_line() {
    let fx = fx();
    // A ledger of the checkout to promote into.
    let coll = fx.root.join("docs/boxes/runtime/runtime");
    std::fs::create_dir_all(&coll).unwrap();
    std::fs::write(
        fx.root.join("docs/boxes/runtime/readme.md"),
        "---\nkind: box\ntitle: runtime\n---\n",
    )
    .unwrap();
    std::fs::write(
        coll.join("readme.md"),
        "---\ntitle: runtime\nlifetime: ledger\nentry_kinds: [note, todo]\nstatuses: {open: open, done: terminal}\ninitial_status: open\n---\nBody.\n",
    )
    .unwrap();
    commit_all(&fx);

    let body_file = fx.state.join("body.txt");
    std::fs::write(&body_file, "the full body of the note\nsecond line\n").unwrap();
    let o = run_with(
        &fx,
        &fx.root,
        claude("s-1"),
        &[
            "scratch",
            "add",
            "--json",
            "--kind",
            "note",
            "--title",
            "Keep this",
            "--text",
            "body",
            "-",
        ],
        Some(&body_file),
    );
    let key = key_of(ok(&o));
    assert!(!key.is_empty(), "{}", all(&o));
    let head = git(&fx.root, &["rev-parse", "HEAD"]);

    let o = boxed(
        &fx,
        claude("s-1"),
        &["scratch", "promote", &key, "--to", "runtime/runtime"],
    );
    ok(&o);
    assert!(out(&o).contains("promoted"), "{}", all(&o));

    let targets: Vec<PathBuf> = files_under(&coll)
        .into_iter()
        .filter(|f| f.file_name().unwrap() != "readme.md")
        .collect();
    assert_eq!(targets.len(), 1, "{targets:?}");
    let text = std::fs::read_to_string(&targets[0]).unwrap();
    assert!(
        text.contains("the full body of the note\nsecond line"),
        "{text}"
    );
    assert!(
        text.contains("Promoted from") && text.contains("session s-1") && text.contains(&key),
        "{text}"
    );
    assert!(text.contains("Keep this"), "{text}");
    // The scratch entry is closed as promoted, and no longer listed as open.
    let list = out(ok(&boxed(&fx, claude("s-1"), &["scratch", "list"])));
    assert!(!list.contains(&key), "{list}");
    let all_list = out(ok(&boxed(
        &fx,
        claude("s-1"),
        &["scratch", "list", "--all"],
    )));
    assert!(
        all_list.contains(&key) && all_list.contains("promoted"),
        "{all_list}"
    );
    // The target is in the working tree; whether it is committed is the target box's own policy.
    let _ = head;
}

/// A session `id` with one open entry titled `title`, its whole folder `age` old.
fn dead_box(fx: &Fx, id: &str, title: &str, age: Duration) {
    ok(&boxed(
        fx,
        claude(id),
        &["scratch", "add", "--title", title],
    ));
    age_files(&fx.boxes().join(id), age);
}

// mutation: TTL 14 -> 13 days (the 13-day box is then removed), or 14 -> 15 (the 14-day box stays).
#[test]
fn a_box_13_days_old_is_listed_and_a_box_14_days_old_is_removed_and_named_in_the_log() {
    let fx = fx();
    dead_box(&fx, "s-0", "thirteen", DAY * 13);
    let root = out(ok(&boxed(&fx, claude("s-1"), &[])));
    let line = root
        .lines()
        .find(|l| l.starts_with("scratch:"))
        .unwrap_or_else(|| panic!("a scratch line is in the root view: {root}"));
    assert!(line.contains("s-0"), "{line}");
    assert!(line.contains("1 open"), "{line}");
    assert!(fx.boxes().join("s-0").is_dir(), "the box stays");
    assert!(!fx.boxes().join("expired.log").exists(), "no log yet");

    // The same box, a day older: every file is set again, and nothing is written afterwards.
    age_files(&fx.boxes().join("s-0"), DAY * 14 + Duration::from_secs(60));
    let root = out(ok(&boxed(&fx, claude("s-1"), &[])));
    let line = root
        .lines()
        .find(|l| l.starts_with("scratch:"))
        .unwrap_or_else(|| panic!("a scratch line is in the root view: {root}"));
    assert!(
        line.contains("removed s-0") && line.contains("dropped 1"),
        "{line}"
    );
    assert!(line.contains("expired.log"), "{line}");
    assert!(!fx.boxes().join("s-0").exists(), "the box is gone");
    let log = std::fs::read_to_string(fx.boxes().join("expired.log")).unwrap();
    assert_eq!(log.lines().count(), 1, "{log}");
    let fields: Vec<&str> = log.lines().next().unwrap().split('\t').collect();
    assert_eq!(fields.len(), 5, "{log:?}");
    assert_eq!(fields[1], "s-0");
    assert!(fields[2].contains("thirteen"), "the entry key: {log:?}");
    assert_eq!(fields[3], "note");
    assert_eq!(fields[4], "thirteen");
}

// mutation: drop the `Some(id) != own` filter of `report_and_expire`; the 20-day-old box of the
// calling session is then removed by its own root view.
#[test]
fn the_root_view_skips_the_callers_own_box_however_old() {
    let fx = fx();
    dead_box(&fx, "s-1", "mine", DAY * 20);
    let root = out(ok(&boxed(&fx, claude("s-1"), &[])));
    assert!(
        !root.lines().any(|l| l.starts_with("scratch:")),
        "own box is not reported: {root}"
    );
    assert!(
        fx.collection_of("s-1").join("readme.md").is_file(),
        "own box stays"
    );
    assert!(!fx.boxes().join("expired.log").exists());
    // Another session's root view does remove it.
    let root = out(ok(&boxed(&fx, claude("s-2"), &[])));
    assert!(root.contains("removed s-1"), "{root}");
    assert!(!fx.boxes().join("s-1").exists());
}

// mutation: `--json` of the root view drops the `scratch` array.
#[test]
fn the_root_json_lists_a_dead_sessions_box_under_scratch() {
    let fx = fx();
    dead_box(&fx, "s-0", "listed", DAY * 2);
    let v: serde_json::Value =
        serde_json::from_str(&out(ok(&boxed(&fx, claude("s-1"), &["--json"])))).unwrap();
    let arr = v["scratch"].as_array().unwrap_or_else(|| panic!("{v}"));
    assert_eq!(arr.len(), 1, "{v}");
    assert_eq!(arr[0]["session"], "s-0", "{v}");
    assert_eq!(arr[0]["open"], 1, "{v}");
}

// mutation: count a plan as open: the root view then lists the box. A `--json` call is read-only, so
// it lists a dead plan-only box nowhere and removes nothing; the next call without `--json` removes it.
#[test]
fn a_dead_sessions_plan_only_box_is_removed_with_no_line() {
    let fx = fx();
    ok(&boxed(
        &fx,
        claude("s-0"),
        &[
            "scratch",
            "add",
            "--kind",
            "plan",
            "--title",
            "Plan of this session",
        ],
    ));
    age_files(&fx.boxes().join("s-0"), DAY * 15);
    let json: serde_json::Value =
        serde_json::from_str(&out(ok(&boxed(&fx, claude("s-1"), &["--json"])))).unwrap();
    let arr = json["scratch"]
        .as_array()
        .unwrap_or_else(|| panic!("{json}"));
    assert!(arr.is_empty(), "a plan-only box has no entry: {json}");
    assert!(
        fx.boxes().join("s-0").exists(),
        "--json is read-only: the box stays"
    );
    let bare = out(ok(&boxed(&fx, claude("s-1"), &[])));
    assert!(
        !bare.lines().any(|l| l.starts_with("scratch:")),
        "a plan-only box has no line: {bare}"
    );
    assert!(!fx.boxes().join("s-0").exists(), "the box is gone");

    ok(&boxed(
        &fx,
        claude("s-2"),
        &[
            "scratch",
            "add",
            "--kind",
            "plan",
            "--title",
            "Plan of this session",
        ],
    ));
    age_files(&fx.boxes().join("s-2"), DAY * 15);
    let root = out(ok(&boxed(&fx, claude("s-1"), &[])));
    assert!(
        !root.lines().any(|l| l.starts_with("scratch:")),
        "a plan-only box has no line: {root}"
    );
    assert!(!fx.boxes().join("s-2").exists(), "the box is gone");
    assert!(!fx.boxes().join("expired.log").exists());
}

/// A checkout with one batched ledger `l/l` and an entry filed by the session `dead-1` whose record
/// file is two hours old: the record is due for the sweep of any other call.
fn with_due_record() -> Fx {
    let fx = fx();
    // The checkout write lock's files and the batched records are the tool's own state.
    std::fs::write(
        fx.root.join(".git/info/exclude"),
        "/.codescout/checkout.lock*\n/.codescout/box/state/\n",
    )
    .unwrap();
    let coll = fx.root.join("docs/boxes/l/l");
    std::fs::create_dir_all(&coll).unwrap();
    std::fs::write(
        fx.root.join("docs/boxes/l/readme.md"),
        "---\nkind: box\ntitle: l\n---\n",
    )
    .unwrap();
    std::fs::write(
        coll.join("readme.md"),
        "---\ntitle: l\nlifetime: ledger\nentry_kinds: [f]\nstatuses: {open: open, fixed: terminal}\ninitial_status: open\ncommit: batched\n---\nBody.\n",
    )
    .unwrap();
    commit_all(&fx);
    let body = fx.state.join("pending-body.txt");
    std::fs::write(&body, "body\n").unwrap();
    let o = run_with(
        &fx,
        &fx.root,
        claude("dead-1"),
        &[
            "l", "add", "--kind", "f", "--title", "pending", "--text", "body", "-",
        ],
        Some(&body),
    );
    ok(&o);
    let record = fx.root.join(".codescout/box/state/batched/dead-1.jsonl");
    assert!(record.is_file(), "a record was made: {}", all(&o));
    age_files(record.parent().unwrap(), Duration::from_secs(2 * 3600));
    fx
}

// mutation: drop `scratch::is_scratch` from the early return of `pending::sweep`; the scratch call
// then commits the dead session's entry.
#[test]
fn a_scratch_call_does_not_sweep_a_dead_sessions_due_record_and_moves_no_head() {
    // The control: the same due record is swept by a call on a box of the checkout.
    let control = with_due_record();
    let before = git(&control.root, &["rev-parse", "HEAD"]);
    ok(&boxed(&control, claude("s-1"), &["l", "list"]));
    assert_ne!(
        git(&control.root, &["rev-parse", "HEAD"]),
        before,
        "the record is due: a call on a box commits it"
    );

    let fx = with_due_record();
    let head = git(&fx.root, &["rev-parse", "HEAD"]);
    let o = boxed(&fx, claude("s-1"), &["scratch", "add", "--title", "x"]);
    ok(&o);
    assert!(!all(&o).contains("sweep:"), "{}", all(&o));
    assert_eq!(
        git(&fx.root, &["rev-parse", "HEAD"]),
        head,
        "HEAD is unmoved"
    );
    assert!(
        fx.root
            .join(".codescout/box/state/batched/dead-1.jsonl")
            .is_file(),
        "the record stays"
    );
}

// mutation: a verb outside the list falls through to `end`; an absent id is read as an empty one;
// the first call of a session carries the core card after its refusal.
#[test]
fn an_unknown_verb_and_a_call_with_no_session_id_each_refuse_in_one_line() {
    let fx = fx();
    // The first call of a session is the refusal alone: a scratch call prints no core card.
    let o = boxed(&fx, claude("s-1"), &["scratch", "frobnicate"]);
    assert_eq!(o.status.code(), Some(2), "{}", all(&o));
    let text = all(&o);
    assert_eq!(text.trim().lines().count(), 1, "{text}");
    assert!(first_line(&o).starts_with("NOT DONE"), "{text}");
    assert!(first_line(&o).contains("frobnicate"), "{text}");
    let o = boxed(&fx, claude("s-1"), &["scratch", "frobnicate"]);
    assert_eq!(o.status.code(), Some(2), "{}", all(&o));
    let text = all(&o);
    assert_eq!(text.trim().lines().count(), 1, "{text}");
    assert!(text.trim().starts_with("NOT DONE"), "{text}");

    let o = boxed(&fx, Ids::default(), &["scratch"]);
    assert_eq!(o.status.code(), Some(2), "{}", all(&o));
    let text = all(&o);
    assert_eq!(text.trim().lines().count(), 1, "{text}");
    assert!(text.trim().starts_with("NOT DONE"), "{text}");
    assert!(text.contains("session id"), "{text}");
    assert!(
        !fx.boxes().exists(),
        "a refused call makes no box: {:?}",
        files_under(&fx.resident)
    );
}

// mutation: let the first scratch call of a session print the core card, or record it as shown (the
// next box call of the session then prints no card).
#[test]
fn the_first_scratch_add_of_a_session_prints_no_core_card_and_leaves_it_for_the_next_box_call() {
    let fx = fx();
    let o = ok(&boxed(
        &fx,
        claude("s-card"),
        &["scratch", "add", "--title", "First note"],
    ))
    .clone();
    let text = out(&o);
    assert!(!text.contains("box core:"), "{text}");
    assert!(
        first_line(&o).ends_with("-first-note"),
        "the key comes first: {text}"
    );
    // The card is still owed: the next box call of the session prints it, once.
    let o = ok(&boxed(&fx, claude("s-card"), &["new"])).clone();
    assert!(out(&o).starts_with("box core: "), "{}", all(&o));
    let o = ok(&boxed(&fx, claude("s-card"), &["new"])).clone();
    assert!(!out(&o).contains("box core:"), "{}", all(&o));
}

/// A ledger collection of the checkout at `docs/boxes/<address>` that takes the entry kinds `kinds`.
fn collection(fx: &Fx, address: &str, kinds: &str) {
    let dir = fx.root.join("docs/boxes").join(address);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("readme.md"),
        format!("---\ntitle: c\nlifetime: ledger\nentry_kinds: [{kinds}]\nstatuses: {{open: open, done: terminal}}\ninitial_status: open\n---\nBody.\n"),
    )
    .unwrap();
}

/// Builds the derived index of the checkout, as its first box write does, and commits what that write
/// made: the promote step never builds a cold index, and a read never does.
fn warm_index(fx: &Fx) {
    ok(&boxed(
        fx,
        claude("s-warm"),
        &["new", "runtime", "--title", "Runtime"],
    ));
    commit_all(fx);
}

/// An entry of `kind` titled `title` in the box of the session `id`, the whole box then `age` old;
/// its key.
fn dead_entry(fx: &Fx, id: &str, kind: &str, title: &str, age: Duration) -> String {
    let key = key_of(ok(&boxed(
        fx,
        claude(id),
        &["scratch", "add", "--json", "--kind", kind, "--title", title],
    )));
    age_files(&fx.boxes().join(id), age);
    key
}

/// The entry files of the collection folder `dir` (its readme left out).
fn entries_in(dir: &Path) -> Vec<PathBuf> {
    if !dir.is_dir() {
        return Vec::new();
    }
    files_under(dir)
        .into_iter()
        .filter(|f| f.file_name().unwrap() != "readme.md")
        .collect()
}

// mutation: let a refusal of the promote step fail the root view, or remove the box from that
// step; the view then exits non-zero or lists no box.
#[test]
fn a_dead_friction_with_no_frictions_collection_stays_open_and_the_view_answers() {
    let fx = fx();
    let key = dead_entry(&fx, "s-0", "friction", "No home", DAY * 2);
    let o = boxed(&fx, claude("s-1"), &[]);
    let text = out(ok(&o));
    let line = text
        .lines()
        .find(|l| l.starts_with("scratch: s-0: "))
        .unwrap_or_else(|| panic!("a promote line is in the root view: {}", all(&o)));
    assert_eq!(
        line, "scratch: s-0: promoted 0, left open 1 (no target for kind friction)",
        "{text}"
    );
    // The sweep lists the box with its expiry, as it lists any box with an open entry.
    assert!(
        text.lines()
            .any(|l| l.starts_with("scratch: s-0 1 open, expires ")),
        "{text}"
    );
    assert!(fx.boxes().join("s-0").is_dir());
    assert!(!fx.boxes().join("expired.log").exists());
    let list = out(ok(&boxed(
        &fx,
        claude("s-1"),
        &["scratch", "--session", "s-0", "list"],
    )));
    assert!(list.contains(&key), "the entry stays open: {list}");
}

// The root view makes no root ledger: the entries wait and the view names the command that makes it.
// Then nobody has committed the new ledger yet: an entry filed there would stay outside git, where no
// clone finds it.
// mutation: file the entries in the ledger this call made, or print a command that does not work.
#[test]
fn the_open_entries_of_a_gone_session_wait_until_the_new_root_ledger_is_committed() {
    let fx = fx();
    dead_entry(&fx, "s-0", "question", "Keep X?", DAY * 2);
    dead_entry(&fx, "s-0", "ruling", "Use one lock", DAY * 2);
    let ledger = fx.root.join("docs/boxes/runtime/runtime");
    // The lines of the promote step: the one of the box, then the command, if any.
    let lines_of = |o: &Output| {
        let text = out(o);
        text.lines()
            .filter(|l| {
                l.starts_with("scratch: s-0: ") || l.starts_with("scratch: target not in git")
            })
            .map(str::to_string)
            .collect::<Vec<_>>()
    };
    let view = boxed(&fx, claude("s-1"), &[]);
    let make = "codescout box new runtime --title Runtime";
    assert!(out(ok(&view)).contains(make), "{}", all(&view));
    assert!(!fx.root.join("docs").exists(), "{}", all(&view));
    ok(&boxed(
        &fx,
        claude("s-1"),
        &["new", "runtime", "--title", "Runtime"],
    ));
    let first = lines_of(ok(&boxed(&fx, claude("s-1"), &[])));
    assert!(ledger.join("readme.md").is_file(), "{first:?}");
    // The make wrote the readme of the box too; one command commits both.
    let files = "docs/boxes/runtime/readme.md docs/boxes/runtime/runtime/readme.md";
    let command = format!("git add {files} && git commit -m \"docs: box files\" -- {files}");
    assert_eq!(
        first,
        [
            "scratch: s-0: promoted 0, left open 2 (target not in git)".to_string(),
            format!("scratch: target not in git; run: {command}")
        ]
    );
    assert_eq!(lines_of(ok(&boxed(&fx, claude("s-1"), &[]))), first);
    assert!(entries_in(&ledger).is_empty());
    // From a folder below the root the command names the root.
    let below = run_in(&fx, &fx.root.join("docs"), claude("s-1"), &[]);
    let root = fx.root.canonicalize().unwrap();
    assert!(
        lines_of(ok(&below))[1]
            .contains(&format!("run: git -C {} add {files} && ", root.display())),
        "{}",
        all(&below)
    );

    let mut sh = Command::new("sh");
    sh.arg("-c").arg(&command).current_dir(&fx.root);
    for (var, _) in std::env::vars_os() {
        if var.to_string_lossy().starts_with("GIT_") {
            sh.env_remove(var);
        }
    }
    let ran = sh.output().unwrap();
    assert!(ran.status.success(), "{}", all(&ran));
    let o = boxed(&fx, claude("s-1"), &[]);
    assert_eq!(
        lines_of(ok(&o)),
        ["scratch: s-0: promoted 2, left open 0"],
        "{}",
        all(&o)
    );
    let held = git(
        &fx.root,
        &[
            "ls-tree",
            "-r",
            "--name-only",
            "HEAD",
            "--",
            "docs/boxes/runtime/runtime",
        ],
    );
    assert_eq!(held.lines().count(), 3, "the readme and both: {held}");
}

// A pre-commit hook refuses the automatic promotion's commit: the scratch source stays open, the
// root view names the refusal instead of claiming `promoted 1, left open 0`, a second view files
// no duplicate, and once the hook is removed and the file is committed the next view closes the
// source with no second entry.
// mutation: mark the scratch source promoted before checking whether git holds the entry.
#[test]
fn a_refusing_pre_commit_hook_leaves_the_scratch_entry_open_until_committed() {
    use std::os::unix::fs::PermissionsExt;

    let fx = fx();
    let residuals = fx.root.join("docs/boxes/runtime/residuals");
    std::fs::create_dir_all(&residuals).unwrap();
    std::fs::write(
        fx.root.join("docs/boxes/runtime/readme.md"),
        "---\nkind: box\ntitle: runtime\n---\n",
    )
    .unwrap();
    std::fs::write(
        residuals.join("readme.md"),
        "---\ntitle: residuals\nlifetime: ledger\nentry_kinds: [residual]\nstatuses: {open: open, done: terminal}\ninitial_status: open\ncommit: new-entries\n---\nBody.\n",
    )
    .unwrap();
    commit_all(&fx);
    warm_index(&fx);

    let key = dead_entry(&fx, "s-0", "residual", "Left over", DAY * 2);
    let hook = fx.root.join(".git/no-hooks/pre-commit");
    std::fs::write(&hook, "#!/bin/sh\necho 'blocked by hook' >&2\nexit 1\n").unwrap();
    std::fs::set_permissions(&hook, std::fs::Permissions::from_mode(0o755)).unwrap();

    // First root view: files the entry, pre-commit hook refuses, source stays open.
    let o = boxed(&fx, claude("s-1"), &[]);
    ok(&o);
    assert!(
        err(&o).contains("not committed: git commit refused: pre-commit hook")
            && err(&o).contains("blocked by hook"),
        "{}",
        all(&o)
    );
    let line = out(&o)
        .lines()
        .find(|l| l.starts_with("scratch: s-0: "))
        .unwrap_or_else(|| panic!("no promote line: {}", all(&o)))
        .to_string();
    assert_eq!(
        line,
        "scratch: s-0: promoted 0, left open 1 (not committed: git commit refused: pre-commit hook)",
        "{}",
        all(&o)
    );
    let list = out(ok(&boxed(
        &fx,
        claude("s-1"),
        &["scratch", "--session", "s-0", "list"],
    )));
    assert!(list.contains(&key), "source must remain open: {list}");
    let filed_files = entries_in(&residuals);
    assert_eq!(filed_files.len(), 1, "{filed_files:?}");
    let held = git(
        &fx.root,
        &[
            "ls-tree",
            "-r",
            "--name-only",
            "HEAD",
            "--",
            "docs/boxes/runtime/residuals",
        ],
    );
    assert_eq!(
        held.lines().collect::<Vec<_>>(),
        ["docs/boxes/runtime/residuals/readme.md"],
        "HEAD must not hold the refused entry: {held}"
    );

    // Second root view while the hook still refuses: no duplicate entry is filed, source stays open.
    let o2 = boxed(&fx, claude("s-1"), &[]);
    ok(&o2);
    assert_eq!(entries_in(&residuals), filed_files, "no second entry filed");
    let out2 = out(&o2);
    let promote_lines: Vec<&str> = out2
        .lines()
        .filter(|l| l.starts_with("scratch: s-0: ") || l.starts_with("scratch: target not in git"))
        .collect();
    assert_eq!(promote_lines.len(), 2, "{}", all(&o2));
    assert_eq!(
        promote_lines[0],
        "scratch: s-0: promoted 0, left open 1 (target not in git)"
    );
    let command = promote_lines[1]
        .split_once("; run: ")
        .unwrap_or_else(|| panic!("no commit command: {promote_lines:?}"))
        .1;

    // Remove the hook, commit the filed entry, and run a third root view: closes source, no second entry.
    std::fs::remove_file(&hook).unwrap();
    let mut sh = Command::new("sh");
    sh.arg("-c").arg(command).current_dir(&fx.root);
    for (var, _) in std::env::vars_os() {
        if var.to_string_lossy().starts_with("GIT_") {
            sh.env_remove(var);
        }
    }
    let ran = sh.output().unwrap();
    assert!(ran.status.success(), "{}", all(&ran));

    let o3 = boxed(&fx, claude("s-1"), &[]);
    ok(&o3);
    assert!(
        out(&o3)
            .lines()
            .any(|l| l == "scratch: s-0: promoted 1, left open 0"),
        "{}",
        all(&o3)
    );
    assert_eq!(
        entries_in(&residuals),
        filed_files,
        "no second entry filed after commit"
    );
    let list_after = out(ok(&boxed(
        &fx,
        claude("s-1"),
        &["scratch", "--session", "s-0", "list"],
    )));
    assert!(
        !list_after.contains(&key),
        "source must now be promoted: {list_after}"
    );
    let held_after = git(
        &fx.root,
        &[
            "ls-tree",
            "-r",
            "--name-only",
            "HEAD",
            "--",
            "docs/boxes/runtime/residuals",
        ],
    );
    assert_eq!(
        held_after.lines().count(),
        2,
        "readme + entry in HEAD: {held_after}"
    );
}

// mutation: leave `**Promoted from:**` in the last split child or check only the index path in
// `entry_unsettled` when an automatic scratch promotion splits under `entry_cap`.
#[test]
fn a_refused_split_promotion_into_a_capped_target_settles_only_after_all_split_files_commit() {
    use std::os::unix::fs::PermissionsExt;

    let fx = fx();
    let residuals = fx.root.join("docs/boxes/runtime/residuals");
    std::fs::create_dir_all(&residuals).unwrap();
    std::fs::write(
        fx.root.join("docs/boxes/runtime/readme.md"),
        "---\nkind: box\ntitle: runtime\n---\n",
    )
    .unwrap();
    std::fs::write(
        residuals.join("readme.md"),
        "---\ntitle: residuals\nlifetime: ledger\nentry_kinds: [residual]\nstatuses: {open: open, done: terminal}\ninitial_status: open\ncommit: new-entries\nentry_cap: 350\n---\nBody.\n",
    )
    .unwrap();
    commit_all(&fx);
    warm_index(&fx);

    let body_file = fx._tmp.path().join("split-body.md");
    std::fs::write(
        &body_file,
        format!(
            "Intro.\n\n## Alpha section\n\n{}\n\n## Beta section\n\n{}\n",
            "alpha ".repeat(35),
            "beta ".repeat(35)
        ),
    )
    .unwrap();
    let key = key_of(ok(&run_with(
        &fx,
        &fx.root,
        claude("s-0"),
        &[
            "scratch",
            "add",
            "--json",
            "--kind",
            "residual",
            "--title",
            "Capped split residual",
            "--text",
            "body",
            "-",
        ],
        Some(&body_file),
    )));
    age_files(&fx.boxes().join("s-0"), DAY * 2);

    let hook = fx.root.join(".git/no-hooks/pre-commit");
    std::fs::write(&hook, "#!/bin/sh\necho 'blocked by hook' >&2\nexit 1\n").unwrap();
    std::fs::set_permissions(&hook, std::fs::Permissions::from_mode(0o755)).unwrap();

    // First root view: splits into index + 2 children, pre-commit hook refuses, source stays open.
    let o1 = boxed(&fx, claude("s-1"), &[]);
    ok(&o1);
    assert!(
        out(&o1).lines().any(|l| {
            l == "scratch: s-0: promoted 0, left open 1 (not committed: git commit refused: pre-commit hook)"
        }),
        "{}",
        all(&o1)
    );
    let filed_files = entries_in(&residuals);
    assert_eq!(filed_files.len(), 3, "index + 2 children: {filed_files:?}");
    let index_path = filed_files
        .iter()
        .find(|p| {
            p.file_name()
                .unwrap()
                .to_string_lossy()
                .contains("capped-split-residual")
        })
        .unwrap()
        .clone();
    let index_text = std::fs::read_to_string(&index_path).unwrap();
    assert!(
        index_text.contains(&format!(
            "**Promoted from:** scratch box of session s-0, entry {key}"
        )),
        "index entry must carry Promoted from: {index_text}"
    );
    for child_path in filed_files.iter().filter(|p| *p != &index_path) {
        let child_text = std::fs::read_to_string(child_path).unwrap();
        assert!(
            !child_text.contains("**Promoted from:**"),
            "child entry must not carry Promoted from: {child_text}"
        );
        assert!(child_text.contains("**Part of:**"), "{child_text}");
    }

    // Second root view while hook still refuses: `filed_before` finds index, files no duplicates,
    // and reports all 3 files as needing commit.
    let o2 = boxed(&fx, claude("s-1"), &[]);
    ok(&o2);
    assert_eq!(entries_in(&residuals), filed_files, "no duplicates filed");
    let cmd2 = out(&o2)
        .lines()
        .find(|l| l.starts_with("scratch: target not in git; run: "))
        .unwrap_or_else(|| panic!("no commit command: {}", all(&o2)))
        .to_string();
    for path in &filed_files {
        let name = path.file_name().unwrap().to_str().unwrap();
        assert!(cmd2.contains(name), "{name} missing from {cmd2}");
    }

    // Remove hook and commit ONLY the index entry: children remain untracked, so root view MUST
    // keep the scratch source open and print a commit command for the 2 children.
    std::fs::remove_file(&hook).unwrap();
    let index_rel = format!(
        "docs/boxes/runtime/residuals/{}",
        index_path.file_name().unwrap().to_str().unwrap()
    );
    git(&fx.root, &["add", "--", &index_rel]);
    git(
        &fx.root,
        &["commit", "-q", "-m", "index only", "--", &index_rel],
    );
    let o3 = boxed(&fx, claude("s-1"), &[]);
    ok(&o3);
    assert!(
        out(&o3)
            .lines()
            .any(|l| l == "scratch: s-0: promoted 0, left open 1 (target not in git)"),
        "{}",
        all(&o3)
    );
    let cmd3 = out(&o3)
        .lines()
        .find_map(|l| l.split_once("; run: "))
        .unwrap_or_else(|| panic!("no commit command for children: {}", all(&o3)))
        .1
        .to_string();
    assert!(
        !cmd3.contains(&index_rel),
        "index already committed: {cmd3}"
    );

    // Run the printed commit command (commits the 2 children), then fourth root view settles!
    let mut sh = Command::new("sh");
    sh.arg("-c").arg(&cmd3).current_dir(&fx.root);
    for (var, _) in std::env::vars_os() {
        if var.to_string_lossy().starts_with("GIT_") {
            sh.env_remove(var);
        }
    }
    let ran = sh.output().unwrap();
    assert!(ran.status.success(), "{}", all(&ran));

    let o4 = boxed(&fx, claude("s-1"), &[]);
    ok(&o4);
    assert!(
        out(&o4)
            .lines()
            .any(|l| l == "scratch: s-0: promoted 1, left open 0"),
        "{}",
        all(&o4)
    );
    assert_eq!(entries_in(&residuals), filed_files, "no duplicates filed");
    let list_after = out(ok(&boxed(
        &fx,
        claude("s-1"),
        &["scratch", "--session", "s-0", "list"],
    )));
    assert!(
        !list_after.contains(&key),
        "source must now be promoted: {list_after}"
    );
    let held_after = git(
        &fx.root,
        &[
            "ls-tree",
            "-r",
            "--name-only",
            "HEAD",
            "--",
            "docs/boxes/runtime/residuals",
        ],
    );
    assert_eq!(
        held_after.lines().count(),
        4,
        "readme + index + 2 children in HEAD: {held_after}"
    );
}

/// Every file below `dir` with its bytes, sorted.
fn snapshot(dir: &Path) -> Vec<(PathBuf, Vec<u8>)> {
    files_under(dir)
        .into_iter()
        .map(|f| {
            let bytes = std::fs::read(&f).unwrap();
            (f, bytes)
        })
        .collect()
}

// mutation: run the promote step in a linked worktree; the dead session's entry then lands on the
// worktree's branch and its source is marked promoted.
#[test]
fn a_linked_worktree_promotes_nothing() {
    let fx = fx();
    collection(&fx, "work/residuals", "residual");
    commit_all(&fx);
    warm_index(&fx);
    let wt = fx.root.parent().unwrap().join("wt");
    git(
        &fx.root,
        &["worktree", "add", "-q", wt.to_str().unwrap(), "-b", "wt"],
    );
    dead_entry(&fx, "s-0", "residual", "Left over", DAY * 2);
    let box_before = snapshot(&fx.boxes().join("s-0"));
    assert_eq!(git(&fx.root, &["status", "--porcelain"]), "");
    assert_eq!(git(&wt, &["status", "--porcelain"]), "");
    let o = boxed(&fx, claude("s-1"), &["--project", wt.to_str().unwrap()]);
    let text = out(ok(&o));
    assert!(!all(&o).contains("scratch: s-0: promoted"), "{}", all(&o));
    assert_eq!(snapshot(&fx.boxes().join("s-0")), box_before, "{text}");
    assert!(entries_in(&wt.join("docs/boxes/work/residuals")).is_empty());
    assert!(entries_in(&fx.root.join("docs/boxes/work/residuals")).is_empty());
    assert_eq!(git(&fx.root, &["status", "--porcelain"]), "", "{text}");
    assert_eq!(git(&wt, &["status", "--porcelain"]), "", "{text}");
    // The root view of the main checkout promotes it.
    let o = boxed(&fx, claude("s-1"), &[]);
    assert!(
        out(ok(&o))
            .lines()
            .any(|l| l == "scratch: s-0: promoted 1, left open 0"),
        "{}",
        all(&o)
    );
    assert_eq!(
        entries_in(&fx.root.join("docs/boxes/work/residuals")).len(),
        1
    );
}

// A `--json` read call is side-effect-free (the contract of `42e127958`, the same as for the
// skeleton in `cli_box.rs`): the root view lists a dead session's scratch box and moves nothing.
// mutation: drop `!wants_json` from `skeleton::is_bare_view`; the `--json` view then promotes.
#[test]
fn the_json_root_view_lists_a_dead_scratch_box_and_promotes_nothing() {
    let fx = fx();
    collection(&fx, "work/residuals", "residual");
    commit_all(&fx);
    warm_index(&fx);
    dead_entry(&fx, "s-0", "residual", "Left over", DAY * 2);
    let o = boxed(&fx, claude("s-1"), &["--json"]);
    let v: serde_json::Value =
        serde_json::from_str(&out(ok(&o))).unwrap_or_else(|e| panic!("{e}: {}", all(&o)));
    assert!(v["scratch_promoted"].is_null(), "{v}");
    assert_eq!(v["scratch"][0]["session"], "s-0", "{v}");
    assert_eq!(v["scratch"][0]["open"], 1, "{v}");
    assert_eq!(v["scratch"][0]["action"], "listed", "{v}");
    let residuals = fx.root.join("docs/boxes/work/residuals");
    assert!(entries_in(&residuals).is_empty(), "{v}");
    assert_eq!(git(&fx.root, &["status", "--porcelain"]), "", "{v}");
    // The call that is not `--json` is the one that promotes it.
    let o = boxed(&fx, claude("s-1"), &[]);
    assert!(
        out(ok(&o))
            .lines()
            .any(|l| l == "scratch: s-0: promoted 1, left open 0"),
        "{}",
        all(&o)
    );
    assert_eq!(entries_in(&residuals).len(), 1);
}

// mutation: run the promote step for a call that is not the root view.
#[test]
fn a_call_that_is_not_the_root_view_promotes_nothing() {
    let fx = fx();
    collection(&fx, "work/residuals", "residual");
    commit_all(&fx);
    dead_entry(&fx, "s-0", "residual", "Left over", DAY * 2);
    for args in [
        &["work/residuals", "list"][..],
        &["--help"][..],
        &["scratch", "list"][..],
    ] {
        let o = boxed(&fx, claude("s-1"), args);
        assert!(
            !all(&o).contains("scratch: s-0: promoted"),
            "{args:?}: {}",
            all(&o)
        );
    }
    assert!(entries_in(&fx.root.join("docs/boxes/work/residuals")).is_empty());
}
