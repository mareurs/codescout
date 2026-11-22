# Box Templates and `codescout box new` Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** one command, `codescout box new <template> <key> --title "<title>"`, makes a box from a named template; the binary ships the template `worklog`, and a repository adds its own in `.codescout/templates/`.

**Architecture:** a template is one Markdown file: a small header (`lifetime`, `singleton`, `summary`) plus the schema keys and the body of the readme it produces. `new` is a reserved word at the key position, as `help` is. It builds the argument object of `doc(action="create", kind="collection")` and sends it through the in-process door (`cli::call::call_tool`), so the readme is rendered, checked and written by the code that does it today. Nothing in this plan writes a readme itself.

**Tech Stack:** Rust (`clap`, `serde_json`, `include_str!`), the lifecycle modules under `src/librarian/lifecycle/`, integration tests on the real binary in `tests/cli_box.rs`.

**Spec:** `docs/superpowers/specs/2026-11-21-box-lifetimes-templates-promotion-design.md` (decisions D5 and D6, build step 2). It rests on `docs/superpowers/specs/2026-11-21-box-core-verbs-design.md`.

**Order against the spec.** The spec proposes `promote` and `end` first. They need the write verbs of box core part 2, which has no plan and waits for `feat/door-text-20261121`. This plan needs only box core part 1, so it can run first. It is build step 2 of the spec, taken out of order for that reason only.

**Starts when:** box core part 1 (`docs/superpowers/plans/2026-11-21-box-core-part-1-reads-and-card.md`) is on `experiments`. Every name below under "Consumes: part 1" was read on `feat/box-core-part-1-20261121` at `4437e6ec8` (tasks 1 and 2 of 7). Before Task 3, read the same names again on `experiments`; if one differs, the code is right and this plan is stale: follow the code and note the difference in `## Outcome`.

## Global Constraints

- A box owns its readme from its creation. No code in this plan reads `template:` to change an existing box.
- `new` writes through the door only: `call_tool(ctx, "doc", <json>)`. No `std::fs::write` of a readme.
- A template enters the binary only with two or more existing instances and the measurement that counted them. This plan ships `worklog` only. `scratch` comes with build step 3; until then `new scratch` refuses.
- No template copies code. A template names no script.
- Every refusal is one line: `NOT DONE — <reason>; <what to do>`, exit 2. Under `--json` it is `{"done": false, "not_done": "<reason>"}`.
- `--json` gives exactly one JSON object on stdout in every branch.
- The core card (`core::CARD`) stays at most 800 bytes and does not change in this plan.
- Agent-facing text states the current situation only, with no history (`src/prompts/README.md`).
- Tests never mutate the environment of the test process (`docs/conventions/test-env-isolation.md`); an integration test passes its environment through `Command::env`, as `boxed()` in `tests/cli_box.rs` does.
- Work in a worktree under `.worktrees/`, commit by pathspec, run `./scripts/gate.sh` before the plan is called done. Do not push.

## Review Focus

1. **A title that looks like template text.** `--title 'A {title} of "quotes" and $HOME'` gives a readme whose title and H1 hold that exact text, expanded once and never again. Test in Task 4.
2. **A broken repository template.** A file in `.codescout/templates/` with no `lifetime`, or with frontmatter that does not parse, is listed under `broken` with its reason; the other templates are still listed and still usable; the list exits 0. Test in Task 2 and Task 3.
3. **A key that is taken in another lifecycle folder.** `new worklog x` when `docs/trackers/ledgers/x/` exists is refused by the door's key check; `new` prints that reason on one line and writes nothing. Test in Task 4.
4. **A call from a subdirectory or with `--project`.** The box lands in the git root at or above the start directory, not in the current directory. Test in Task 4.
5. **`--help` after `new`.** `codescout box new --help` and `codescout box new worklog --help` print the usage of `new` and create nothing. Test in Task 3.

---

### Task 1: The schema key `template`

**Files:**
- Modify: `src/librarian/lifecycle/schema.rs` (the key, the field, the parser, the tests in the same file)
- Modify: every test that builds a `CollectionSchema { .. }` literal (the compiler names them)

**Interfaces:**
- Consumes: `SCHEMA_KEYS`, `CollectionSchema`, `parse_schema`, `present`, `malformed`, `parse_commit` (the model to copy), `crate::librarian::identity::key::Key::parse`.
- Produces:
  - `pub const KEY_TEMPLATE: &str = "template";`, the last element of `SCHEMA_KEYS` (13 keys).
  - `pub template: Option<String>` on `CollectionSchema`: the name of the template the box was made from; `None` when the key is absent.

- [ ] **Step 1: Write the failing tests** in the `tests` module of `schema.rs`:

```rust
#[test]
fn schema_keys_has_thirteen_keys_and_template_is_last() {
    assert_eq!(SCHEMA_KEYS.len(), 13);
    assert_eq!(SCHEMA_KEYS[12], "template");
    assert_eq!(SCHEMA_KEYS[11], "commit");
}

#[test]
fn template_is_read_as_a_name_and_absent_is_none() {
    // Build the frontmatter the way the neighbouring commit tests do.
    assert_eq!(schema_with(&[("template", "worklog")]).template.as_deref(), Some("worklog"));
    assert_eq!(schema_with(&[]).template, None);
}

#[test]
fn a_template_value_that_is_no_name_is_malformed() {
    for bad in ["Work Log", "a/b", ""] {
        let errs = schema_errors_with(&[("template", bad)]);
        assert!(
            errs.iter().any(|e| matches!(e, SchemaError::Malformed { key: "template", .. })),
            "{bad:?}: {errs:?}"
        );
    }
}
```

`schema_with` and `schema_errors_with` stand for the helpers the `commit` tests in this file already use; use those, and do not add a second fixture builder. Replace the test `schema_keys_has_twelve_keys_and_commit_is_last` with the first test above.

- [ ] **Step 2: Run them to see them fail** — `scripts/with-slot.sh cargo test --lib -- librarian::lifecycle::schema`. Expected: compile error, `template` is not a field.

- [ ] **Step 3: Implement.** Add the constant and the field; add `fn parse_template_key(fm: &Frontmatter, errs: &mut Vec<SchemaError>) -> Option<String>` beside `parse_commit`: a string that `Key::parse` accepts, else `malformed(KEY_TEMPLATE, "must be the name of a template: lowercase letters and digits with single hyphens between runs")`. Call it from `parse_schema`. Fix each `CollectionSchema` literal the compiler names with `template: None`.

- [ ] **Step 4: Run them to see them pass** — the same command, then `scripts/with-slot.sh cargo test --lib -- librarian::` for the literals. Expected: PASS. `src/librarian/tools/readme_extra_key_tests.rs` must still pass unchanged (its example key is `box_note`).

- [ ] **Step 5: Commit** — `feat(lifecycle): a collection readme may name the template it was made from (schema key template)`.

---

### Task 2: The template file, the built-in `worklog`, repository templates

**Files:**
- Create: `src/cli/boxes/templates.rs`
- Create: `src/cli/boxes/templates/worklog.md`
- Modify: `src/cli/boxes/mod.rs` (`pub mod templates;`)

**Interfaces:**
- Consumes: `crate::librarian::frontmatter` (the parser the readme code uses; do not write another), `crate::librarian::lifecycle::collection::collection_readme(lifecycle, title, &extra, body) -> Result<String, Vec<SchemaError>>`, `SCHEMA_KEYS`, `KEY_TEMPLATE`, `Lifecycle`.
- Produces:

```rust
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lifetime { Scratch, Stream, Ledger }
impl Lifetime {
    pub fn name(self) -> &'static str;            // "scratch" | "stream" | "ledger"
    /// The lifecycle folder of a box in git; `None` for `Scratch` (it is not in git).
    pub fn lifecycle(self) -> Option<Lifecycle>;  // Stream -> Stream, Ledger -> Ledger
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Origin { Builtin, Repo }
#[derive(Clone, Debug, PartialEq)]
pub struct Template {
    pub name: String,
    pub lifetime: Lifetime,
    pub singleton: bool,
    pub summary: String,
    pub extra: BTreeMap<String, serde_json::Value>, // the schema keys, as `doc(create)` takes them
    pub body: String,                               // the readme body; may hold `{title}`
    pub origin: Origin,
}
pub struct Loaded { pub templates: Vec<Template>, pub broken: Vec<(String, String)> } // (file name, reason)
pub const TEMPLATES_DIR: &str = ".codescout/templates";
pub fn parse(name: &str, text: &str, origin: Origin) -> Result<Template, String>;
pub fn builtin() -> Vec<Template>;
pub fn load(root: &Path) -> Loaded; // builtin + `<root>/.codescout/templates/*.md`, sorted by name
```

Rules of `parse`, each with its own reason text:
- the frontmatter must parse; `lifetime` is required and is `scratch`, `stream` or `ledger`; `summary` is required, one line, at most 100 characters; `singleton` is a boolean and defaults to `false`;
- `title` and `template` are refused in a template (the caller gives the title; `new` sets `template`);
- every other key must be in `SCHEMA_KEYS`, and becomes `extra`;
- the name is the file stem and must be a key (`Key::parse`);
- the result must be a readme that parses: call `collection_readme` with the lifecycle of the lifetime (`Lifecycle::Temp` for `Scratch`), the title `"x"`, `extra` and `body`; its problems, joined with ` | `, are the reason.

Rules of `load`: a repository template replaces a built-in one of the same name; a file that `parse` refuses goes to `broken` and stops nothing; a `templates` folder that does not exist gives the built-in set; only `*.md` directly in the folder is read.

`src/cli/boxes/templates/worklog.md`, exact text:

````markdown
---
lifetime: stream
singleton: false
summary: frictions, wins and residuals of one work stream; ends when every entry is terminal
entry_kinds:
- friction
- win
- residual
statuses:
  open: open
  done: terminal
  promoted: terminal
  dropped: terminal
initial_status: open
key_style: dated
exit_when: every entry is terminal
commit: new-entries
hot_cap: 12
stale_after: 30d
---

# {title}

The log of one work stream. It ends: when every entry is terminal, the stream is archived whole.

## What goes here

- `friction`: something that cost a failed call, a retry or a wrong turn. Say what happened and what you did.
- `win`: a way of working that prevented a worse outcome. Say what would have happened without it.
- `residual`: work that this stream leaves undone.

## How an entry ends

- `done`: finished, and nothing is worth keeping.
- `promoted`: the lesson went to a box that lasts, or to a file. The entry names it in a `**Promoted to:**` line.
- `dropped`: nobody will act on it. The entry says why in one line.

A confirmed win stays `open` until it is promoted or dropped.

## Entry template

**What happened:** <one or two lines>

**What I did:** <the recovery, or the way of working>

**Worth keeping:** <the lesson in one line, or "nothing">
````

The entry template holds no `## ` line: `entry_template` (`src/librarian/lifecycle/write.rs`) ends the section at the next one.

- [ ] **Step 1: Write the failing tests** in `templates.rs`:

```rust
#[test]
fn the_builtin_set_is_worklog_and_it_parses() {
    let all = builtin();
    assert_eq!(all.iter().map(|t| t.name.as_str()).collect::<Vec<_>>(), ["worklog"]);
    let w = &all[0];
    assert_eq!((w.lifetime, w.singleton, w.origin), (Lifetime::Stream, false, Origin::Builtin));
    assert!(w.extra.contains_key("statuses") && w.extra.contains_key("exit_when"));
    assert!(!w.extra.contains_key("lifetime") && !w.extra.contains_key("summary"));
    assert!(w.body.starts_with("# {title}"));
}

#[test]
fn the_worklog_statuses_are_one_open_and_three_terminal() {
    let w = &builtin()[0];
    assert_eq!(
        w.extra["statuses"],
        serde_json::json!({"open": "open", "done": "terminal", "promoted": "terminal", "dropped": "terminal"})
    );
}

#[test]
fn the_worklog_entry_template_is_read_by_the_lifecycle_reader() {
    let w = &builtin()[0];
    let t = crate::librarian::lifecycle::write::entry_template(&w.body).unwrap();
    assert!(t.starts_with("**What happened:**") && t.contains("**Worth keeping:**"), "{t}");
}

#[test]
fn parse_refuses_each_broken_header_with_its_reason() {
    let ok = "---\nlifetime: ledger\nsummary: s\nentry_kinds: [note]\nstatuses: {open: open, done: terminal}\ninitial_status: open\nkey_style: dated\n---\n\n# {title}\n";
    assert!(parse("notes", ok, Origin::Repo).is_ok());
    for (text, needle) in [
        (ok.replace("lifetime: ledger\n", ""), "lifetime"),
        (ok.replace("lifetime: ledger", "lifetime: forever"), "scratch, stream or ledger"),
        (ok.replace("summary: s\n", ""), "summary"),
        (ok.replace("summary: s", "title: T\nsummary: s"), "title"),
        (ok.replace("summary: s", "template: x\nsummary: s"), "template"),
        (ok.replace("summary: s", "colour: red\nsummary: s"), "colour"),
        (ok.replace("initial_status: open", "initial_status: nope"), "initial_status"),
        ("no frontmatter here\n".to_string(), "frontmatter"),
    ] {
        let err = parse("notes", &text, Origin::Repo).unwrap_err();
        assert!(err.contains(needle), "{needle:?} not in {err:?}");
    }
    assert!(parse("Bad Name", ok, Origin::Repo).unwrap_err().contains("name"));
}

#[test]
fn a_stream_template_without_exit_when_is_refused() {
    let text = "---\nlifetime: stream\nsummary: s\nentry_kinds: [note]\nstatuses: {open: open, done: terminal}\ninitial_status: open\nkey_style: dated\n---\n";
    assert!(parse("s", text, Origin::Repo).unwrap_err().contains("exit_when"));
}

#[test]
fn load_merges_the_repository_templates_and_keeps_going_past_a_broken_one() {
    let dir = tempfile::tempdir().unwrap();
    let t = dir.path().join(TEMPLATES_DIR);
    std::fs::create_dir_all(&t).unwrap();
    let ledger = "---\nlifetime: ledger\nsingleton: true\nsummary: repo notes\nentry_kinds: [note]\nstatuses: {open: open, done: terminal}\ninitial_status: open\nkey_style: dated\n---\n\n# {title}\n";
    std::fs::write(t.join("notes.md"), ledger).unwrap();
    std::fs::write(t.join("worklog.md"), ledger.replace("repo notes", "the repo's worklog")).unwrap();
    std::fs::write(t.join("broken.md"), "---\nsummary: no lifetime\n---\n").unwrap();
    std::fs::write(t.join("readme.txt"), "not a template").unwrap();
    let loaded = load(dir.path());
    assert_eq!(loaded.templates.iter().map(|t| t.name.as_str()).collect::<Vec<_>>(), ["notes", "worklog"]);
    let w = loaded.templates.iter().find(|t| t.name == "worklog").unwrap();
    assert_eq!((w.origin, w.summary.as_str()), (Origin::Repo, "the repo's worklog"));
    assert_eq!(loaded.broken.len(), 1);
    assert_eq!(loaded.broken[0].0, "broken.md");
    assert!(loaded.broken[0].1.contains("lifetime"));
}

#[test]
fn load_without_a_templates_folder_is_the_builtin_set() {
    let dir = tempfile::tempdir().unwrap();
    let loaded = load(dir.path());
    assert_eq!(loaded.templates, builtin());
    assert!(loaded.broken.is_empty());
}
```

- [ ] **Step 2: Run them to see them fail** — `scripts/with-slot.sh cargo test --lib -- cli::boxes::templates`. Expected: compile error, the module does not exist.
- [ ] **Step 3: Implement** `templates.rs` and `worklog.md` (`include_str!("templates/worklog.md")`).
- [ ] **Step 4: Run them to see them pass.** If the built-in `worklog` does not parse, the template text above is wrong for the schema reader: correct the template to what `parse_schema` accepts, keep the four statuses and the three kinds, and record the change in `## Outcome`.
- [ ] **Step 5: Commit** — `feat(box): a template is one Markdown file; the binary ships worklog and a repository adds its own in .codescout/templates`.

---

### Task 3: `codescout box new` lists the templates, and `help` names `new`

**Files:**
- Create: `src/cli/boxes/new.rs`
- Modify: `src/cli/boxes/mod.rs` (the `show` match), `src/cli/boxes/core.rs` (`RESERVED_KEYS`, `ROOT_HELP`, `help_text`)

**Interfaces:**
- Consumes: part 1: `show`'s match with the arm `(Some("help"), verb)`, `help`, `help_stdout`, `not_done(json, reason)`, `crate::cli::hot_view::Outcome { code, stdout }`, `core::help_text(root, key, verb)`, `core::CARD`. Task 2: `templates::load`.
- Produces:
  - `pub const RESERVED_KEYS: &[&str] = &["help", "new", "scratch"];` in `core.rs`: words that are not box keys at the key position.
  - `pub const NEW_USAGE: &str` in `new.rs`, exact text:

```text
codescout box new                                       the templates
codescout box new <template> <key> --title "<title>"    make a box from a template
  [--owner "<who>"]        the owner line of the readme
  [--exit-when "<text>"]   a stream's end condition, in place of the template's
  [--json]                 one JSON object
A template is built in, or a file .codescout/templates/<name>.md of the repository.
```

  - `pub const ROOT_HELP: &str` in `core.rs`: the two lines `Without a key:` and `  codescout box new    make a box from a template (codescout box help new)`. `help_text(root, None, None)` returns `CARD` followed by `ROOT_HELP`; `help_text(root, Some(key), None)` returns `CARD` alone; `help_text(root, _, Some("new"))` returns `NEW_USAGE`.
  - `pub fn list(root: &Path, json: bool) -> Outcome` in `new.rs`. Text form, with the names padded to one column:

```text
templates   (codescout box new <template> <key> --title "<title>")
  worklog   stream   frictions, wins and residuals of one work stream; ends when every entry is terminal
broken: broken.md: <reason>
```

  A repository template shows `(repo)` after its lifetime; a singleton shows `one per repository` after its lifetime. A `broken:` line appears once per broken file, after the list. JSON form: `{"shown": true, "templates": [{"name", "lifetime", "singleton", "summary", "origin"}], "broken": [{"file", "reason"}]}` with `origin` `"builtin"` or `"repo"`.
  - `show` gains, before the arm `(Some(key), None)`: `(Some("new"), None) => Ok(new::list(&root, args.json))` when `args.help` is false, and `help(args.json, &root, None, Some("new"))` when it is true. `(Some("new"), Some(_))` with `args.help` or with `--help`/`-h` among `args.args` is the same help. `(Some("new"), Some(_))` without help is Task 4's; in this task it returns `not_done(json, "not built")`.

- [ ] **Step 1: Write the failing tests** in the `tests` module of `mod.rs`, with its `Repo` fixture and `call` helper:

```rust
#[test]
fn box_new_lists_the_builtin_template() {
    let r = Repo::new();
    let out = call(&r, Some("new"), None, &[], false, false);
    assert_eq!(out.code, 0);
    assert!(out.stdout.starts_with("templates"), "{}", out.stdout);
    let line = out.stdout.lines().find(|l| l.trim_start().starts_with("worklog")).unwrap();
    assert!(line.contains("stream") && line.contains("frictions, wins and residuals"), "{line}");
    assert!(!out.stdout.contains("broken:"));
}

#[test]
fn box_new_lists_a_repository_template_and_a_broken_one_and_still_exits_0() {
    let r = Repo::new();
    r.write(".codescout/templates/notes.md", "---\nlifetime: ledger\nsingleton: true\nsummary: repo notes\nentry_kinds: [note]\nstatuses: {open: open, done: terminal}\ninitial_status: open\nkey_style: dated\n---\n\n# {title}\n");
    r.write(".codescout/templates/broken.md", "---\nsummary: no lifetime\n---\n");
    let out = call(&r, Some("new"), None, &[], false, false);
    assert_eq!(out.code, 0);
    let notes = out.stdout.lines().find(|l| l.trim_start().starts_with("notes")).unwrap();
    assert!(notes.contains("ledger") && notes.contains("(repo)") && notes.contains("one per repository"), "{notes}");
    assert!(out.stdout.contains("broken: broken.md: "), "{}", out.stdout);
    assert!(out.stdout.contains("worklog"));
}

#[test]
fn box_new_under_json_is_one_object() {
    let r = Repo::new();
    let v = parse(&call(&r, Some("new"), None, &[], false, true));
    assert_eq!(v["shown"], true);
    assert_eq!(v["templates"][0]["name"], "worklog");
    assert_eq!(v["templates"][0]["origin"], "builtin");
    assert_eq!(v["broken"], serde_json::json!([]));
}

#[test]
fn help_names_new_at_the_root_only_and_the_card_is_unchanged() {
    let r = Repo::new();
    r.ledger("k");
    let root = call(&r, Some("help"), None, &[], false, false);
    assert_eq!(root.stdout, format!("{}{}", core::CARD, core::ROOT_HELP));
    let boxed = call(&r, Some("k"), Some("help"), &[], false, false);
    assert_eq!(boxed.stdout, core::CARD);
    assert!(core::CARD.len() <= 800);
}

#[test]
fn every_way_to_ask_for_the_help_of_new_prints_its_usage_and_makes_nothing() {
    let r = Repo::new();
    for (key, verb, args, help) in [
        (Some("help"), Some("new"), vec![], false),
        (Some("new"), None, vec![], true),
        (Some("new"), Some("worklog"), vec!["--help"], false),
        (Some("new"), Some("worklog"), vec!["x", "--title", "T", "-h"], false),
    ] {
        let out = call(&r, key, verb, &args, help, false);
        assert_eq!(out.code, 0, "{key:?} {verb:?} {args:?}");
        assert_eq!(out.stdout, new::NEW_USAGE, "{key:?} {verb:?} {args:?}");
    }
    assert!(!r.path().join("docs/trackers/streams/x").exists());
}
```

The parameter order of `call` is the one in `mod.rs` on `experiments` (`repo, key, verb, args, help, json` at `4437e6ec8`); follow the code.

- [ ] **Step 2: Run them to see them fail** — `scripts/with-slot.sh cargo test --lib -- cli::boxes`.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run them to see them pass.** The part 1 test `box_help_prints_the_card` asserts `out.stdout == core::CARD` for `codescout box help`: change it to the new root text in the same commit, and say so in the commit message.
- [ ] **Step 5: Commit** — `feat(box): codescout box new lists the templates, and box help names new at the root`.

---

### Task 4: `codescout box new <template> <key> --title` makes the box through the door

**Files:**
- Modify: `src/cli/boxes/new.rs`, `src/cli/boxes/mod.rs` (`run`, and the `show` arm of Task 3)
- Test: `tests/cli_box.rs`

**Interfaces:**
- Consumes: `crate::cli::open_ctx(&CommonOpts) -> Result<ToolContext>` (`src/cli/mod.rs`; `CommonOpts { project, json, no_color }`), `crate::cli::call::call_tool(&ctx, "doc", &raw_json) -> call::Outcome { code, stdout }` (`src/cli/call.rs`; read `failure` and `outcome_of_result` there for the shape of its JSON answer), `lookup_git_root`, `Template`, `RESERVED_KEYS`, `KEY_TEMPLATE`, `Lifecycle::dir_name`, `TRACKERS_DIR`. The door's own checks do the rest: `collection_args`, `place_readme`, `check_folder_is_free`, `collection_readme`, `check_key` (`src/librarian/tools/create_lifecycle.rs`).
- Produces, in `new.rs`:

```rust
#[derive(Debug, PartialEq)]
pub struct NewArgs { pub key: Option<String>, pub title: String, pub owner: Option<String>, pub exit_when: Option<String> }
/// The first argument that is not a flag is the key. `--title` is required. An unknown flag, a
/// flag with no value, a second positional argument: each is an `Err` that names the flags.
pub fn parse_args(args: &[String]) -> Result<NewArgs, String>;
/// The argument object of `doc(action="create", kind="collection")` for this template and these
/// arguments, with the key of the new box.
pub fn door_input(t: &Template, a: &NewArgs) -> Result<(String, serde_json::Value), String>;
pub async fn create(args: &BoxArgs, cwd: &Path) -> Outcome;   // hot_view::Outcome
```

Rules of `door_input`:
- `Lifetime::Scratch`: `Err("a scratch box is not made with new")`.
- a singleton: the key is the template name; a different key given is an `Err` that names the one key.
- not a singleton: the key is required.
- a key in `RESERVED_KEYS` is an `Err`. Every other key rule belongs to the door (`place_readme`), and `new` passes its refusal on.
- `--exit-when` on a ledger template is an `Err` ("a ledger has no end condition").
- the object: `{"action": "create", "kind": "collection", "rel_path": "docs/trackers/<lifecycle dir>/<key>/readme.md", "title": <title>, "extra": <template.extra, plus "template": <name>, plus "owner" and "exit_when" when given>, "body": <template.body with each "{title}" replaced by the title, in one pass>}`.

`create`: resolve the root as `show` does; `templates::load`; an unknown template is `NOT DONE` naming the templates that exist, and a broken one of that name is `NOT DONE` with its reason; `parse_args`; `door_input`; `open_ctx` with `project: Some(root)`; `call_tool`. On success, text form:

```text
created docs/trackers/streams/<key>/readme.md from template <template>
open it:    codescout box <key>
commit it:  git add docs/trackers/streams/<key>/readme.md
            git commit -m "docs(trackers): the box <key>, made from the template <template>" -- docs/trackers/streams/<key>/readme.md
```

JSON form: `{"done": true, "key", "rel_path", "template"}`. On a door failure: `NOT DONE — <the door's error text on one line>`, exit 2, and no file. `run` (async) sends `key == "new"` with a verb and without a help request to `create`, before `evaluate`; `show`'s arm for that case stays as a refusal that says so, because `evaluate` is not async.

A usage row: record one `call:box` row for the run, with the verb `new` and the template and key as arguments, through the recorder that part 1 Task 6 added for core verbs (its Interfaces block names it). The door call inside writes its own `call:doc` row; both rows are intended.

- [ ] **Step 1: Write the failing unit tests** in `new.rs`:

```rust
fn a(args: &[&str]) -> Vec<String> { args.iter().map(|s| s.to_string()).collect() }
fn worklog() -> Template { templates::builtin().remove(0) }

#[test]
fn parse_args_takes_a_key_and_the_flags_and_refuses_the_rest() {
    assert_eq!(
        parse_args(&a(&["my-stream", "--title", "My stream", "--owner", "me"])).unwrap(),
        NewArgs { key: Some("my-stream".into()), title: "My stream".into(), owner: Some("me".into()), exit_when: None }
    );
    assert_eq!(parse_args(&a(&["--title", "T"])).unwrap().key, None);
    for bad in [&["k"][..], &["k", "--title"][..], &["k", "--title", "T", "--colour", "red"][..], &["k", "second", "--title", "T"][..]] {
        let err = parse_args(&a(bad)).unwrap_err();
        assert!(err.contains("--title"), "{bad:?}: {err}");
    }
}

#[test]
fn door_input_builds_the_create_call_of_a_stream() {
    let args = NewArgs { key: Some("my-stream".into()), title: "My stream".into(), owner: Some("me".into()), exit_when: None };
    let (key, v) = door_input(&worklog(), &args).unwrap();
    assert_eq!(key, "my-stream");
    assert_eq!(v["action"], "create");
    assert_eq!(v["kind"], "collection");
    assert_eq!(v["rel_path"], "docs/trackers/streams/my-stream/readme.md");
    assert_eq!(v["title"], "My stream");
    assert_eq!(v["extra"]["template"], "worklog");
    assert_eq!(v["extra"]["owner"], "me");
    assert_eq!(v["extra"]["exit_when"], "every entry is terminal");
    assert!(v["extra"].get("lifetime").is_none() && v["extra"].get("summary").is_none());
    assert!(v["body"].as_str().unwrap().starts_with("# My stream\n"));
}

#[test]
fn the_title_is_put_in_once_and_never_expanded_again() {
    let title = "A {title} of \"quotes\" and $HOME";
    let args = NewArgs { key: Some("k".into()), title: title.into(), owner: None, exit_when: None };
    let (_, v) = door_input(&worklog(), &args).unwrap();
    assert!(v["body"].as_str().unwrap().starts_with(&format!("# {title}\n")));
    assert_eq!(v["title"], title);
}

#[test]
fn door_input_refuses_what_only_new_can_know() {
    let stream = worklog();
    let no_key = NewArgs { key: None, title: "T".into(), owner: None, exit_when: None };
    assert!(door_input(&stream, &no_key).unwrap_err().contains("key"));
    for reserved in ["new", "help", "scratch"] {
        let args = NewArgs { key: Some(reserved.into()), title: "T".into(), owner: None, exit_when: None };
        assert!(door_input(&stream, &args).unwrap_err().contains(reserved));
    }
    let mut ledger = worklog();
    ledger.name = "notes".into(); ledger.lifetime = Lifetime::Ledger; ledger.singleton = true;
    ledger.extra.remove("exit_when");
    assert_eq!(door_input(&ledger, &no_key).unwrap().0, "notes");
    let other = NewArgs { key: Some("other".into()), title: "T".into(), owner: None, exit_when: None };
    assert!(door_input(&ledger, &other).unwrap_err().contains("notes"));
    let with_exit = NewArgs { key: None, title: "T".into(), owner: None, exit_when: Some("x".into()) };
    assert!(door_input(&ledger, &with_exit).unwrap_err().contains("ledger"));
    let mut scratch = worklog();
    scratch.lifetime = Lifetime::Scratch;
    assert!(door_input(&scratch, &other).unwrap_err().contains("scratch"));
}
```

- [ ] **Step 2: Write the failing integration tests** in `tests/cli_box.rs`, with its `fixture()` and `boxed()`:

```rust
fn text(out: &Output) -> String { String::from_utf8_lossy(&out.stdout).into_owned() }

#[test]
fn new_worklog_makes_a_stream_that_opens_and_checks_clean() {
    let fx = fixture();
    let out = boxed(&fx, &["new", "worklog", "my-stream", "--title", "My stream"]);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out));
    let rel = "docs/trackers/streams/my-stream/readme.md";
    assert!(text(&out).starts_with(&format!("created {rel} from template worklog")), "{}", text(&out));
    let readme = std::fs::read_to_string(fx.root.join(rel)).unwrap();
    for needle in ["title: My stream", "template: worklog", "promoted: terminal", "exit_when: every entry is terminal", "# My stream", "## Entry template"] {
        assert!(readme.contains(needle), "{needle:?} missing in\n{readme}");
    }
    assert!(!readme.contains("lifetime:") && !readme.contains("{title}"));
    assert_eq!(boxed(&fx, &["my-stream"]).status.code(), Some(0));
    let check = boxed(&fx, &["my-stream", "check"]);
    assert_eq!(check.status.code(), Some(0), "{}", text(&check));
}

#[test]
fn a_second_new_with_the_same_key_is_refused_and_changes_nothing() {
    let fx = fixture();
    assert_eq!(boxed(&fx, &["new", "worklog", "s", "--title", "One"]).status.code(), Some(0));
    let path = fx.root.join("docs/trackers/streams/s/readme.md");
    let before = std::fs::read(&path).unwrap();
    let out = boxed(&fx, &["new", "worklog", "s", "--title", "Two"]);
    assert_eq!(out.status.code(), Some(2));
    assert!(text(&out).starts_with("NOT DONE — "), "{}", text(&out));
    assert_eq!(text(&out).lines().count(), 1);
    assert_eq!(std::fs::read(&path).unwrap(), before);
}

#[test]
fn new_refuses_on_one_line_and_writes_nothing() {
    let fx = fixture();
    for (args, needle) in [
        (&["new", "nope", "k", "--title", "T"][..], "worklog"),          // names the templates
        (&["new", "worklog", "k"][..], "--title"),
        (&["new", "worklog", "--title", "T"][..], "key"),
        (&["new", "worklog", "new", "--title", "T"][..], "new"),
        (&["new", "worklog", "Bad_Key", "--title", "T"][..], "key"),
        (&["new", "worklog", "k", "--title", "two\nlines"][..], "line"),
    ] {
        let out = boxed(&fx, args);
        assert_eq!(out.status.code(), Some(2), "{args:?}: {}", text(&out));
        let t = text(&out);
        assert!(t.starts_with("NOT DONE — ") && t.lines().count() == 1 && t.contains(needle), "{args:?}: {t}");
    }
    assert!(!fx.root.join("docs/trackers").exists());
}

#[test]
fn a_key_taken_in_another_lifecycle_folder_is_refused() {
    let fx = fixture();
    let ledger = fx.root.join("docs/trackers/ledgers/taken");
    std::fs::create_dir_all(&ledger).unwrap();
    std::fs::write(ledger.join("readme.md"), "---\nkind: collection\ntitle: Taken\nentry_kinds: [note]\nstatuses: {open: open, done: terminal}\ninitial_status: open\nkey_style: dated\n---\n").unwrap();
    let out = boxed(&fx, &["new", "worklog", "taken", "--title", "T"]);
    assert_eq!(out.status.code(), Some(2), "{}", text(&out));
    assert!(!fx.root.join("docs/trackers/streams/taken").exists());
}

#[test]
fn a_repository_singleton_template_makes_its_one_ledger() {
    let fx = fixture();
    let dir = fx.root.join(".codescout/templates");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("notes.md"), "---\nlifetime: ledger\nsingleton: true\nsummary: repo notes\nentry_kinds: [note]\nstatuses: {open: open, done: terminal}\ninitial_status: open\nkey_style: dated\n---\n\n# {title}\n").unwrap();
    assert_eq!(boxed(&fx, &["new", "notes", "other", "--title", "N"]).status.code(), Some(2));
    assert_eq!(boxed(&fx, &["new", "notes", "--title", "N"]).status.code(), Some(0));
    assert!(fx.root.join("docs/trackers/ledgers/notes/readme.md").is_file());
}

#[test]
fn new_from_a_subdirectory_lands_in_the_repository_root_and_json_is_one_object() {
    let fx = fixture();
    let sub = fx.root.join("src/deep");
    std::fs::create_dir_all(&sub).unwrap();
    // `boxed` runs in `fx.root`; here the same command runs in `sub`. Copy `boxed`'s
    // environment into a helper `boxed_in(&fx, dir, args)` and make `boxed` call it.
    let out = boxed_in(&fx, &sub, &["new", "worklog", "from-sub", "--title", "T", "--json"]);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out));
    let v: serde_json::Value = serde_json::from_str(text(&out).trim()).unwrap();
    assert_eq!(v["done"], true);
    assert_eq!(v["key"], "from-sub");
    assert_eq!(v["rel_path"], "docs/trackers/streams/from-sub/readme.md");
    assert!(fx.root.join("docs/trackers/streams/from-sub/readme.md").is_file());
    assert!(!sub.join("docs").exists());
}
```

`--json` after the verb's arguments reaches `args.args`, not `BoxArgs.json` (`trailing_var_arg`). So `parse_args` accepts `--json` as a flag with no value and drops it, and `create` gives JSON when `BoxArgs.json` is set or `--json` is among `args.args`. Add one line to the first unit test of step 1: `assert_eq!(parse_args(&a(&["k", "--title", "T", "--json"])).unwrap().key.as_deref(), Some("k"));`.

- [ ] **Step 3: Run them to see them fail** — `scripts/with-slot.sh cargo test --lib -- cli::boxes::new` and `scripts/with-slot.sh cargo nextest run --no-default-features -E 'binary(cli_box)'`.
- [ ] **Step 4: Implement.** If the door refuses the fixture (it holds an empty `.git` folder, not a repository), make the fixture a real repository with `git init` in `fixture()`; do not weaken the door.
- [ ] **Step 5: Run them to see them pass.** Both commands of step 3.
- [ ] **Step 6: Commit** — `feat(box): codescout box new makes a box from a template through the doc door`.

---

### Task 5: Teaching, and a live run

**Files:**
- Modify: `.codescout/harness.md`, the module doc of `src/cli/boxes/mod.rs`, `src/main.rs` (the long help of `box`, if it lists the forms of the command)
- Modify: this plan (`## Outcome`)

- [ ] **Step 1: `.codescout/harness.md`.** Add one section, `## Making a box`, of at most 6 lines: `codescout box new` lists the templates; `codescout box new <template> <key> --title "<title>"` makes the box; a repository adds a template as `.codescout/templates/<name>.md`; a box owns its readme from then on. State the present only. If a test caps the size of this file, keep within it.
- [ ] **Step 2: The module doc of `mod.rs` and the long help of `box`** name `new` and `.codescout/templates/`.
- [ ] **Step 3: Live run in this repository, read only.** Run `codescout box new`, `codescout box new --json`, `codescout box help` and `codescout box help new` with the built binary (`target/` of the worktree, not the installed one). Paste the four outputs into `## Outcome`.
- [ ] **Step 4: Live run that writes, outside this repository.** In a new empty directory under the session scratchpad: `git init`, then `codescout box new worklog trial --title "Trial"`, `codescout box trial`, `codescout box trial check`. Paste the outputs into `## Outcome`. Do not make a box in this repository: a box made to test the command is a box nobody ends.
- [ ] **Step 5: Commit** — `docs(box): the harness index and the box help teach codescout box new`.

## Finish

1. `./scripts/gate.sh` in the worktree. Green, or the red is shown to the operator with its output.
2. A fresh Opus review of the whole branch. Its brief names the spec, this plan and the five Review Focus lines, and tells it to load `codescout-companion:reconnaissance` and `buddy:architecture-snow-lion` with the Skill tool, and to load the codescout tools with `ToolSearch` before its first read (native `Read` is blocked here).
3. Integrate into `experiments` with `--ff-only`, as `docs/RELEASE.md` says; rebase first if `experiments` moved.
4. Before `./scripts/rb.sh`: `git status --short -- src` in the main checkout must be empty, or the operator decides.
5. Post one notice with the SHA. Remove the worktree.
6. Record in `## Outcome`: what was built, what differs from this plan and why, and what stays open.

**Stays open after this plan (not tasks of it):** `docs/templates/session-log.md` and the `reconnaissance` skill still teach the copied file (spec D7; frictions plan C of session `764cde1f` changes the same skill). The horizon entry `2026-11-18-a-box-template-is-a-readme-schema-and-a-list-of-verb-names` can close when the operator has made a second box from `worklog`. The template `scratch` and the verbs `promote` and `end` are build steps 3 and 1 of the spec.

## Outcome

### Summary

Findings of the live runs:

- The temp-write guard refused the write run rooted under `TMPDIR` (`~/.cache/cc-tmp`); the rerun used an isolated `LIBRARIAN_DB` (a future live run needs the same).
- The make leaves `.codescout/write.lock` and `.codescout/write.lock.holder` untracked in the target repository (door behaviour, not part of this plan).
- The key-space hint of ruling (a') is a second line (and a `hint` JSON key) on purpose: the one exception to "every refusal is one line".

What was built (build step 2 of the spec `2026-11-21-box-lifetimes-templates-promotion-design.md`): the schema key `template` (a readme records the template it was made from; nothing reads it to change a box); a template as one Markdown file (`src/cli/boxes/templates.rs`) with the built-in `worklog` and repository templates in `.codescout/templates/<name>.md`, read through the read door, a broken file listed as `broken` and never stopping the rest; `codescout box new` (list, `--json`, help in every spelling) and `codescout box new <template> <key> --title …` (the make goes through the `doc` door, one `call:box` row plus the door's own `call:doc` row, the commit line printed for the caller, and a changed `.codescout/key-space.toml` named in it); the teaching in `.codescout/harness.md`, the module doc, the long help and `NEW_USAGE`.

What differs from this plan, and why:

- Part 1 had landed with more wiring than the plan knew: `wants_json`, `answer_of` and `usage_input` special-case the key `help`, and `new` needed the same (ledger rulings, Task 3). `help_text` returns `Result<String>`; `new` is answered only at the root.
- `call_tool` took `texts`, `encoded` and `stdin` after door-text landed; the make calls it with `&[]`, `false` and an empty reader.
- The door's key check (`check_key`) honours `.codescout/key-space.toml` (commit `efa0b9e0b`, the fix of `docs/issues/2026-11-21-singleton-repo-template-collides-with-its-own-key.md`): the plan did not foresee that a repository template file holds a key in the checkout, so a repository singleton template could never make its box. A repository that uses templates lists `.codescout/templates` under `exclude` in its `key-space.toml` (this repository does); `NEW_USAGE` says so. A malformed `key-space.toml` now refuses every `doc` create of an entry or a collection, by name.
- The `commit it:` block gained `git -C <root>` (cwd not the root) and `.codescout/key-space.toml` (changed and uncommitted); `--json` gained `root` and `also_commit` in those cases only.
- After the rebase onto the 24 commits of `experiments`, upstream records a script verb as a `call:box` row under its own key; one test of Task 3 was adjusted (`box k new x` is a script row of `k`).
- Gate: green on `7a82c0207` before the last rebase (LEAN 12243 passed, DEFAULT 12341 passed, Python 2257); after the last rebase onto `ac236872e` only the prompt-surface tests were re-run (the one upstream commit changes one line of `.codescout/system-prompt.md`).

What stays open (not tasks of this plan):

- Residual Minors of the last scoped re-review: the `broken` reason of a refused template link carries the read door's agent-facing hint; `--project` after the template name is not diagnosed when `project_root` or the template lookup fails first, and `--project=<dir>` gets the generic text; a root with a line break prints Rust escapes in `git -C`; a non-link NotFound race prints an absolute path in `read_template`.
- Before this plan, still true: `list` prints `broken: <file>: …` with the raw file name; `take_summary` rejects `\n` but not `\r`.
- A root `check` finding for a box whose key is in `RESERVED_KEYS` (a box named `new` made by a raw `doc create` is unreachable); the module cycle `core.rs` / `new.rs`; `CollectionSchema.template` (the template's name) beside `LoadedCollection.template` (the entry-template text); the change-detector test `the_reserved_keys_name_the_binarys_own_commands`.
- The make leaves `.codescout/write.lock*` untracked in the target repository: door behaviour, a bug file of its own.
- The temp-write guard refuses a write rooted under `TMPDIR`: relevant to build step 3 (the scratch box lives outside git).
- `docs/templates/session-log.md` and the `reconnaissance` skill still teach the copied file (spec D7; frictions plan C of session `764cde1f` changes the same skill). The horizon entry `2026-11-18-a-box-template-is-a-readme-schema-and-a-list-of-verb-names` can close when the operator has made a second box from `worklog`. The template `scratch` and the verbs `promote` and `end` are build steps 3 and 1 of the spec.

### Live run, reads (this repository)

The built binary of this worktree (`scripts/with-slot.sh cargo build`, copied to the session scratchpad as `cs-bin`), run from the worktree root. Stderr is merged in; none appeared.

```
$ codescout box new
templates   (codescout box new <template> <key> --title "<title>")
  worklog   stream   frictions, wins and residuals of one work stream; ends when every entry is terminal
[exit 0]

$ codescout box new --json
{"shown":true,"templates":[{"name":"worklog","lifetime":"stream","singleton":false,"summary":"frictions, wins and residuals of one work stream; ends when every entry is terminal","origin":"builtin"}],"broken":[]}
[exit 0]

$ codescout box help
box core: the verbs every box has (shown once per session; `codescout box help` shows it again)
  codescout box <key>                open: what the box adds, its verbs, the hot view, its rules
  codescout box <key> list           live entries: key, status, title   [--status S] [--all]
  codescout box <key> show <entry>   status and the Now section         [--full] [--section H]
  codescout box <key> find <text>    entries whose title or body holds the text   [--all]
  codescout box <key> check          the findings of the box
  codescout box <key> help [verb]    this card, or one verb
<entry>: a key, or a fragment of a key or a title that fits one entry.
Exit 2 with `NOT DONE — <reason>` or `NOT SHOWN — <reason>` is a refusal. --json gives one JSON object.
Without a key:
  codescout box new    make a box from a template (codescout box help new)
[exit 0]

$ codescout box help new
codescout box new                                       the templates
codescout box new <template> <key> --title "<title>"    make a box from a template
  [--owner "<who>"]        the owner line of the readme
  [--exit-when "<text>"]   a stream's end condition, in place of the template's
  [--json]                 one JSON object
A template is built in, or a file .codescout/templates/<name>.md of the repository.
A -h or --help after new asks for this help, also when it stands where a value would.
A singleton template of a repository needs .codescout/templates under exclude in .codescout/key-space.toml.
[exit 0]
```

Also run, to check the new usage line (read only, nothing made; `git status --short` showed no file made by them):

```
$ codescout box new -h
codescout box new                                       the templates
codescout box new <template> <key> --title "<title>"    make a box from a template
  [--owner "<who>"]        the owner line of the readme
  [--exit-when "<text>"]   a stream's end condition, in place of the template's
  [--json]                 one JSON object
A template is built in, or a file .codescout/templates/<name>.md of the repository.
A -h or --help after new asks for this help, also when it stands where a value would.
A singleton template of a repository needs .codescout/templates under exclude in .codescout/key-space.toml.
[exit 0]

$ codescout box new worklog --title --help
codescout box new                                       the templates
codescout box new <template> <key> --title "<title>"    make a box from a template
  [--owner "<who>"]        the owner line of the readme
  [--exit-when "<text>"]   a stream's end condition, in place of the template's
  [--json]                 one JSON object
A template is built in, or a file .codescout/templates/<name>.md of the repository.
A -h or --help after new asks for this help, also when it stands where a value would.
A singleton template of a repository needs .codescout/templates under exclude in .codescout/key-space.toml.
[exit 0]
```

### Live run, writes (a scratch repository)

Working directory: `<scratchpad>/live-new-run`, a new empty directory, `git init` done there. Outside every repository of the user.

**Finding 1 (not hidden).** The first run, in that directory with the ambient environment, refused:

```
$ codescout box new worklog trial --title Trial
NOT DONE — refusing to write an artifact rooted under the system temp dir (/home/marius/.cache/cc-tmp) into the shared persistent catalog — this is how probe/test runs pollute the catalog
[exit 2]
$ codescout box trial        -> NOT SHOWN — no collection "trial" has a readme ... [exit 2]
```

The refusal is the temp-write guard (`src/librarian/tools/temp_write_guard.rs`), which works as designed: `TMPDIR` of this machine is `~/.cache/cc-tmp`, the scratch directory lies below it, and `codescout box new` writes through the door into the real catalog. It is not in the code of this plan. The writes were rerun with an isolated catalog (`LIBRARIAN_DB=<scratchpad>/live-catalog/catalog.db`, a file under the temp dir, which the guard allows), so nothing reached the shared catalog. The runs below used it.

```
$ codescout box new worklog trial --title Trial
created docs/trackers/streams/trial/readme.md from template worklog
open it:    codescout box trial
commit it:  git add docs/trackers/streams/trial/readme.md
            git commit -m "docs(trackers): the box trial, made from the template worklog" -- docs/trackers/streams/trial/readme.md
[exit 0]

$ codescout box trial
core: check find help list show (codescout box help)
trial (stream): Trial
kinds: friction, win, residual
statuses: done (terminal), dropped (terminal), open (open), promoted (terminal); a new entry starts as open
own verbs: none

hot view: trial (docs/trackers/streams/trial): 0 of 0 hot, 0 live. Scope: this collection only; revisit and stale flags; no doctor check ran.

# Trial

The log of one work stream. It ends: when every entry is terminal, the stream is archived whole.

## What goes here

- `friction`: something that cost a failed call, a retry or a wrong turn. Say what happened and what you did.
- `win`: a way of working that prevented a worse outcome. Say what would have happened without it.
- `residual`: work that this stream leaves undone.

## How an entry ends

- `done`: finished, and nothing is worth keeping.
- `promoted`: the lesson went to a box that lasts, or to a file. The entry names it in a `**Promoted to:**` line.
- `dropped`: nobody will act on it. The entry says why in one line.

A confirmed win stays `open` until it is promoted or dropped.

## Entry template

**What happened:** <one or two lines>

**What I did:** <the recovery, or the way of working>

**Worth keeping:** <the lesson in one line, or "nothing">
[exit 0]

$ codescout box trial check
check: trial (docs/trackers/streams/trial). Scope: this collection folder and the names of the box's scripts; a cited target in another folder is not checked.
no findings.
[exit 0]

$ codescout box new worklog trial --title Trial        (second time)
NOT DONE — the folder docs/trackers/streams/trial already holds files; give a collection folder name that is free, or make entries in the collection that is there
[exit 2]

$ codescout box new worklog help --title H
NOT DONE — the key "help" is reserved (help, new, scratch); give another key
[exit 2]
```

The scratch repository holds only `docs/trackers/streams/trial/readme.md` and the lock files of `.codescout/`; `box new` committed nothing (as the help says: it prints the commit line). stderr of the write runs carried the usual startup WARN/INFO lines (deprecated `CODESCOUT_EMBED_MODEL`, `[[roots]]` in `workspace.toml`, project resolved); they are filtered out above. No box was made in this repository.
