---
kind: plan
status: draft
title: 'Session scratch box: build step 3 of the box lifetimes spec'
tags:
- boxes
- scratch
- lifetimes
---

# Session Scratch Box Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** `codescout box scratch add|list|show|close|promote|end` gives each agent session a box outside git, under the resident root; the root box lists a dead session's box with its open entries for 14 days, then removes it and logs each dropped entry.

**Architecture:** `Lifetime::Scratch` comes back as a third value (spec D1, shape (a), operator 2026-11-29). A scratch box is a single-collection box laid out exactly like one in a checkout, but under a second root: `<resident root>/<repo>/boxes/<session id>/`. Its verbs live in one module that writes with the pure functions of `lifecycle/write.rs` and never calls git or the catalog. The root view gains the report and the expiry of D4, with the session liveness that `flush.rs` already computes.

**Tech Stack:** Rust; `src/cli/boxes/`, `src/librarian/lifecycle/`.

**Spec:** `docs/superpowers/specs/2026-11-21-box-lifetimes-templates-promotion-design.md`, as amended 2026-11-29 (§ Amendment, operator decision 5, D1 § How the binary sees it, D4, D6, tests 2 and 6–10). Passover: `docs/boxes/runtime/work-streams/2026-11-29-session-scratch-box-build-step-3-of-the-box-lifetimes-spec.md`.

## Global Constraints

- A scratch box writes no file inside any checkout, makes no commit, runs no git command, and does not use the catalog (`librarian.db`).
- Resident root: `$CODESCOUT_RESIDENT_ROOT`, else `${XDG_CACHE_HOME:-$HOME/.cache}/codescout-resident`; `<repo>` is the base name of the main checkout (the parent of `git rev-parse --path-format=absolute --git-common-dir` when that ends in `/.git`); a root inside the main checkout or the current checkout is refused. Same rule as `scripts/resident-scratch.sh`.
- Owner: `Session::from_env()` (`src/cli/boxes/core.rs`): `CLAUDE_CODE_SESSION_ID`, or `CODEX_SESSION_ID` with a Codex child mapped to its root. No id → refuse with one line naming `worklog`.
- Entry kinds: `note`, `todo`, `question`, `ruling`. Statuses: `open` (open), `done`, `dropped`, `promoted` (terminal).
- Expiry (operator decision 5): a box whose session is not live (`Liveness::Dead` or `Liveness::Unknown` from `flush::liveness_from`) and with no file changed for 14 days is removed by the root view, open entries included, after one line per dropped entry is appended to `<resident root>/<repo>/boxes/expired.log`. A box with a file changed in the last hour is never removed. A live session's box is never removed.
- A dead session's box with only terminal entries is removed by the root view (the one-hour guard applies).
- Every refusal is one line `NOT DONE — <reason>; <next step>`. Agent-facing text states the current situation only.
- The core card stays within its 800 bytes and gains at most one line for `scratch`.

## Review Focus

1. **The caller's own box in the report.** The root view must never list, expire or remove the box of the session that runs it, whatever its age → test in Task 5.
2. **A session id with characters unsafe in a path** (`/`, a leading `.`, an empty id): refuse, never write outside `boxes/` → test in Task 2.
3. **`promote` whose target refuses** (wrong kind, unknown box): the scratch entry stays byte-identical and open → test in Task 4.
4. **Two agents of one session writing at once** (a parent and its subagent share the id): two `add` calls give two files with two keys, neither lost → test in Task 4.
5. **`expired.log` cannot be written** (read-only folder): the box is not removed, and the report says why → test in Task 5.

---

### Task 1: `Lifetime::Scratch`

**Files:**
- Modify: `src/librarian/lifecycle/schema.rs` (`Lifetime`, `Lifetime::name`, `Lifetime::from_name`, the `exit_when` rules: `ExitRequired` stays for `stream`; `exit_when` on `scratch` is refused as on a ledger, with its own message)
- Modify: every `match` on `Lifetime` the compiler then names (today: `src/cli/boxes/end.rs`, `migrate.rs`, `open.rs`, `templates.rs`, `src/librarian/lifecycle/checks.rs`)
- Modify: `src/cli/boxes/templates.rs` (`take_lifetime` accepts `scratch`; its message lists the three; `door_input` refuses `Lifetime::Scratch` with `"a scratch box is made by its first codescout box scratch add"`)
- Test: `schema.rs` and `templates.rs` `tests` modules

**Interfaces:**
- Produces: `Lifetime::Scratch`, spelled `scratch` in a readme.

- [ ] **Step 1: Write the failing tests**

```rust
#[test] fn scratch_is_a_lifetime_spelled_scratch() { assert_eq!(Lifetime::from_name("scratch"), Some(Lifetime::Scratch)); assert_eq!(Lifetime::Scratch.name(), "scratch"); }
#[test] fn a_scratch_readme_needs_no_exit_when_and_refuses_one() { /* parse_schema of a readme with lifetime: scratch → Ok; with exit_when added → Err naming exit_when */ }
#[test] fn take_lifetime_accepts_scratch() { /* template extra with lifetime: scratch → Ok(Lifetime::Scratch) */ }
#[test] fn box_new_refuses_a_scratch_template() { /* door_input on a scratch template → Err containing "codescout box scratch add" */ }
```

- [ ] **Step 2: Run `cargo test --lib lifecycle::schema` and `cargo test --lib cli::boxes::templates` — compile errors, then failures**

- [ ] **Step 3: Add the variant; give each `match` arm the meaning below; fix the messages**

For each arm: where `end` archives a stream, `scratch` is refused (`end` of a scratch box is Task 4's verb); where `migrate` maps old folders, `scratch` is never produced; where `open` and `checks` print or check the lifetime, `scratch` prints `scratch` and has no `ended` key.

- [ ] **Step 4: Run `cargo test --lib` for the touched modules — all pass**

- [ ] **Step 5: Commit**

```bash
git commit -m "feat(lifecycle): scratch is a third lifetime, spelled lifetime: scratch; box new refuses it" -- src/librarian/lifecycle/schema.rs src/librarian/lifecycle/checks.rs src/cli/boxes/templates.rs src/cli/boxes/end.rs src/cli/boxes/migrate.rs src/cli/boxes/open.rs
```

---

### Task 2: The resident root and the scratch folder, in Rust

**Files:**
- Create: `src/librarian/lifecycle/resident.rs`; Modify: `src/librarian/lifecycle/mod.rs` (`pub mod resident;`)
- Test: `resident.rs` `tests`; `tests/resident_root_matches_script.rs`

**Interfaces:**
- Produces:
  - `pub fn resident_repo_root(start: &Path) -> Result<PathBuf, String>` — `<root>/<repo>` by the Global Constraints rule; does not create it.
  - `pub fn scratch_boxes_dir(start: &Path) -> Result<PathBuf, String>` — `<resident_repo_root>/boxes`.
  - `pub fn scratch_dir(start: &Path, session_id: &str) -> Result<PathBuf, String>` — `<scratch_boxes_dir>/<session_id>`; refuses an empty id, an id containing `/` or `\`, or starting with `.`.
  - `pub const EXPIRED_LOG: &str = "expired.log";`

- [ ] **Step 1: Write the failing tests**

```rust
#[test] fn the_root_follows_codescout_resident_root() { /* env CODESCOUT_RESIDENT_ROOT=<tmp>/r, repo "main"; == <tmp>/r/main */ }
#[test] fn a_linked_worktree_shares_the_main_checkouts_root() { /* git worktree add; resident_repo_root(worktree) == resident_repo_root(main) */ }
#[test] fn a_root_inside_the_checkout_is_refused() { /* CODESCOUT_RESIDENT_ROOT=<checkout>/x → Err containing "inside the checkout" */ }
#[test] fn an_unsafe_session_id_is_refused() { for id in ["", "a/b", "..", ".x", "a\\b"] { assert!(scratch_dir(start, id).is_err()); } }
```

Set and restore env vars in each test (the repository's test-isolation rule); use the crate's existing env-lock helper if the tests module of another env-reading module has one.

- [ ] **Step 2: Write `tests/resident_root_matches_script.rs`**: in a temp repo, with `CODESCOUT_RESIDENT_ROOT` set, `scripts/resident-scratch.sh` (run with `bash`, cwd the temp repo) prints `P`; `resident_repo_root(temp repo)` equals `P` (the script creates `P`; the test removes it).

- [ ] **Step 3: Run both — they fail to compile**

- [ ] **Step 4: Implement `resident.rs`** (git through `std::process::Command` with every variable of `crate::util::git_env::GIT_REDIRECTING_ENV` removed; `key_gate::git_raw` removes none, so do not copy it; `realpath -m` semantics = canonicalize the existing prefix and join the rest).

- [ ] **Step 5: Run — all pass. Commit**

```bash
git commit -m "feat(lifecycle): the resident root rule of resident-scratch.sh, in Rust, and the scratch folder of a session" -- src/librarian/lifecycle/resident.rs src/librarian/lifecycle/mod.rs tests/resident_root_matches_script.rs
```

---

### Task 3: The built-in `scratch` template

**Files:**
- Create: `src/cli/boxes/templates/scratch/readme.md`
- Modify: `src/cli/boxes/templates.rs` (`builtin()` gains `builtin_template("scratch", include_str!("templates/scratch/readme.md"))`)
- Test: `templates.rs` `tests`

**Interfaces:**
- Produces: a template named `scratch`, `lifetime: scratch`, `singleton: true`, `entry_kinds: [note, todo, question, ruling]`, statuses as in Global Constraints, `initial_status: open`, `key_style: dated`, no `exit_when`, no `commit` key, no `hot_cap`.

Readme body (agent-facing, current situation only):

```markdown
# Scratch: session {title}

Notes of one agent session, outside git. Nothing here is committed. When the session is gone and nothing has changed here for 14 days, the box is removed, and each open entry is named in `expired.log`.

- `note`: a fact or a measurement you need later in this session.
- `todo`: work you will do or hand over.
- `question`: something to settle; close it with the answer.
- `ruling`: a decision. Promote it before the session ends, or it is lost: `codescout box scratch promote <entry> --to <box>/<collection>`.
```

- [ ] **Step 1: Write the failing tests**: `builtin_named("scratch")` parses with `Lifetime::Scratch`, its kinds are exactly the four, and `codescout box new` lists it with `scratch` as its lifetime but refuses to make it (Task 1's `door_input` rule).
- [ ] **Step 2: Run — fails (no template)**
- [ ] **Step 3: Add the file and the `builtin()` line**
- [ ] **Step 4: Run `cargo test --lib cli::boxes::templates` — pass**
- [ ] **Step 5: Commit** `-- src/cli/boxes/templates/scratch/readme.md src/cli/boxes/templates.rs`

---

### Task 4: The verbs, `codescout box scratch …`

**Files:**
- Create: `src/cli/boxes/scratch.rs`; Modify: `src/cli/boxes/mod.rs` (`mod scratch;`, and in `run`, before the normal key path: `Some("scratch")` → `scratch::run`), `src/cli/boxes/core.rs` (one line in the core card)
- Test: `scratch.rs` `tests`

**Interfaces:**
- Consumes: `Lifetime::Scratch` (Task 1); `resident::{scratch_dir, scratch_boxes_dir}` (Task 2); the `scratch` template (Task 3); `write::{new_entry, change_status}`, `NewEntry`, `EntryFile`; `load_collection_dir`; `util::fs::atomic_write`; `Session::from_env`; for `promote`, `crate::cli::boxes::write::add` on the checkout root.
- Produces: `pub(super) async fn run(args: &BoxArgs, cwd: &Path, session: &Session, stdin: &mut dyn Read) -> Outcome` (the `Outcome` type `run` already prints).

Verbs (the box layout inside `scratch_dir` is the single-collection layout of a checkout box, `docs/boxes/scratch/readme.md` plus entry files; confirm it with `load_collection_dir(scratch_dir, "docs/boxes/scratch")` in the first test):
- `add [--kind K] --title T [--text body -]` — creates the box from the template on first use (title = first 8 characters of the session id), then writes one entry with `new_entry` and `atomic_write`; prints the key. A key collision (two agents, same second) takes the next free key, as `key_style: dated` does in a checkout box.
- *(no verb)* / `list` — the entries, open first, as `codescout box <key>` prints a collection.
- `show <entry> [--full]`.
- `close <entry> done|dropped [--text reason -]` — `change_status`.
- `promote <entry> --to <box>/<collection> [--kind K]` — calls `write::add` on the checkout root with the entry's kind (or `--kind`), title and full body, plus a last line `**Promoted from:** scratch box of session <id>, entry <key>`. Only if that returns success, set the scratch entry to `promoted`. A refusal of the target leaves the scratch entry byte-identical and prints the target's refusal.
- `end` — refuses while an entry is non-terminal and lists them; otherwise removes the folder.
- `--session <id>` on any verb but `add` addresses another session's box (to promote or close a dead session's entries).
- No session id: `NOT DONE — no session id (CLAUDE_CODE_SESSION_ID or CODEX_SESSION_ID); a note for later sessions goes in a worklog: codescout box new worklog <box>/<collection> --title <t>`.
- Core card line: `scratch: this session's notes, outside git: codescout box scratch add|list|promote`.

- [ ] **Step 1: Write the failing tests** (temp checkout; `CODESCOUT_RESIDENT_ROOT` = temp dir outside it; a `Session` with id `"s-1"`)

```rust
#[tokio::test] async fn add_writes_outside_the_checkout_and_git_status_is_clean() { /* add → file under <resident>/<repo>/boxes/s-1/docs/boxes/scratch/; `git status --porcelain` of the checkout is empty */ }
#[tokio::test] async fn the_first_add_creates_the_box_from_the_template() { /* readme has lifetime: scratch; load_collection_dir loads it with no finding */ }
#[tokio::test] async fn a_subagent_with_the_same_id_writes_into_the_same_box() { /* two adds with the same Session → one box, two entries */ }
#[tokio::test] async fn two_adds_in_the_same_second_give_two_keys() { /* same title, same second → two files */ }
#[tokio::test] async fn a_codex_session_gets_its_root_sessions_box() { /* Session::from_env with CODEX_SESSION_ID set, CLAUDE_CODE_SESSION_ID unset → add succeeds; folder named by Session::id */ }
#[tokio::test] async fn no_session_id_is_refused_with_worklog() { /* Session::none() → "NOT DONE —" and "worklog" */ }
#[tokio::test] async fn promote_writes_the_full_entry_and_marks_the_source_promoted() { /* target ledger in the checkout; target entry body ends with "**Promoted from:** scratch box of session s-1, entry <key>"; source status promoted */ }
#[tokio::test] async fn a_refused_promote_leaves_the_source_byte_identical() { /* --to unknown/box → source bytes unchanged, status open */ }
#[tokio::test] async fn end_refuses_with_an_open_entry_and_removes_when_all_terminal() {}
#[tokio::test] async fn session_flag_reads_another_sessions_box() { /* box of "s-0"; list --session s-0 from session s-1 */ }
```

- [ ] **Step 2: Run `cargo test --lib cli::boxes::scratch` — compile failure**
- [ ] **Step 3: Implement `scratch.rs`, the dispatch in `run`, the card line** (check the card stays within 800 bytes: the existing card-size test must stay green)
- [ ] **Step 4: Run `cargo test --lib cli::boxes` — all pass**
- [ ] **Step 5: Commit** `-- src/cli/boxes/scratch.rs src/cli/boxes/mod.rs src/cli/boxes/core.rs`

---

### Task 5: The report and the expiry in the root view

**Files:**
- Create: `src/cli/boxes/liveness.rs` (moved from `flush.rs`: `pub enum Liveness`, `pub fn liveness_of`, `pub(super) fn liveness_from`, with their tests and doc comments)
- Modify: `src/cli/boxes/flush.rs`, `src/cli/boxes/pending.rs`, `src/cli/boxes/record.rs` (import from `super::liveness`), `src/cli/boxes/mod.rs` (`mod liveness;`)
- Modify: `src/cli/boxes/scratch.rs` (the report and expiry functions), `src/cli/boxes/open.rs` (the root view prints the scratch lines after the `streams_text` lines)
- Test: `scratch.rs` `tests`, and one root-view test in `open.rs` `tests`

**Interfaces:**
- Consumes: `liveness::liveness_from(home) -> Box<dyn Fn(&str) -> Liveness>` (after Step 0); `resident::{scratch_boxes_dir, EXPIRED_LOG}`.
- Produces:
  - `pub(super) const SCRATCH_TTL_DAYS: u64 = 14;` and `pub(super) const SCRATCH_FRESH_GUARD_SECS: u64 = 3600;`
  - `pub(super) struct ScratchLine { pub session: String, pub open: usize, pub action: ScratchAction }` with `pub(super) enum ScratchAction { Listed { expires: NaiveDate }, RemovedTerminal, Expired { dropped: usize }, KeptCannotLog { why: String } }`
  - `pub(super) fn report_and_expire(boxes_dir: &Path, own: Option<&str>, liveness: &dyn Fn(&str) -> Liveness, now: SystemTime) -> Vec<ScratchLine>`
  - `pub(super) fn scratch_text(lines: &[ScratchLine]) -> String` — one line each: `scratch: <id8> <n> open, expires <date> (codescout box scratch --session <id> list)`; `scratch: removed <id8> (every entry was terminal)`; `scratch: removed <id8>, dropped <n> open entries (named in boxes/expired.log)`; `scratch: kept <id8>: cannot write expired.log (<why>)`.

Rules (per box folder under `boxes_dir`, skipping `own` and `EXPIRED_LOG`):
- `Liveness::Live { .. }` → nothing.
- A file in it changed less than `SCRATCH_FRESH_GUARD_SECS` ago → `Listed` if it has open entries, else nothing.
- Every entry terminal (an empty box counts) → remove → `RemovedTerminal`.
- Open entries, newest file younger than `SCRATCH_TTL_DAYS` → `Listed { expires: newest + 14 days }`.
- Open entries, newest file 14 days or older → append one line per open entry to `EXPIRED_LOG`: `<date>\t<session id>\t<entry key>\t<kind>\t<title>`; only if every append succeeded, remove the folder → `Expired { dropped }`; else `KeptCannotLog`.

- [ ] **Step 0: Move session liveness out of `flush.rs`** (architecture review 2026-11-29: `Liveness`, `liveness_of` and `liveness_from` already serve `pending.rs` and `record.rs`, and the expiry is their third user; a change of the flush policy must not silently change who loses a scratch box). Move the three items and their tests to `src/cli/boxes/liveness.rs` unchanged; point `flush.rs`, `pending.rs` and `record.rs` at `super::liveness`. Run `cargo test --lib cli::boxes` — the same tests pass, none changed. Commit alone: `refactor(box): session liveness gets its own module; flush, pending and record import it` `-- src/cli/boxes/liveness.rs src/cli/boxes/flush.rs src/cli/boxes/pending.rs src/cli/boxes/record.rs src/cli/boxes/mod.rs`.

- [ ] **Step 1: Write the failing tests** (temp `boxes_dir`; set file mtimes with `filetime` or `std::fs::File::set_modified`)

```rust
#[test] fn a_live_sessions_box_is_never_touched() {}
#[test] fn the_callers_own_box_is_never_listed_or_removed() { /* own = Some("s-1"), its box 30 days old with open entries → untouched, not in lines */ }
#[test] fn a_dead_box_with_open_entries_13_days_old_is_listed_with_its_expiry() { /* Listed { expires: newest + 14 } */ }
#[test] fn a_dead_box_with_open_entries_14_days_old_expires_and_logs_each_entry() { /* folder gone; expired.log has 2 lines with key and title */ }
#[test] fn an_unknown_liveness_counts_as_not_live() { /* Liveness::Unknown, 14 days → Expired */ }
#[test] fn a_box_changed_in_the_last_hour_is_kept() {}
#[test] fn a_dead_box_with_only_terminal_entries_is_removed() {}
#[test] fn a_box_is_kept_when_expired_log_cannot_be_written() { /* expired.log is a directory → KeptCannotLog; folder present */ }
#[test] fn the_root_view_prints_the_scratch_lines_after_the_streams() { /* open.rs: root view text contains "scratch: " after "can end:" or "boxes:" */ }
```

- [ ] **Step 2: Run — fails**
- [ ] **Step 3: Implement; wire `report_and_expire` into the root view with `own = session.id`, `liveness::liveness_from(crate::platform::home_dir())`, `SystemTime::now()`; skip the whole report when `scratch_boxes_dir` errors or does not exist**
- [ ] **Step 4: Run `cargo test --lib cli::boxes` — all pass**
- [ ] **Step 5: Commit** `-- src/cli/boxes/scratch.rs src/cli/boxes/open.rs`

---

### Task 6: Acceptance through the binary

**Files:**
- Create: `tests/cli_box_scratch.rs`

- [ ] **Step 1: Write the end-to-end tests** with `env!("CARGO_BIN_EXE_codescout")`, a temp checkout, `CODESCOUT_RESIDENT_ROOT` outside it, and `HOME` set to a temp dir with no session registry (every other session is `Unknown`):
  1. Spec test 2: `CLAUDE_CODE_SESSION_ID=s-1 codescout box scratch add --kind note --title x` exits 0; `git status --porcelain` is empty; the file exists under the resident root.
  2. Spec test 7: a second process with the same id adds into the same box.
  3. Spec test 10: `CODEX_SESSION_ID=<valid id>` alone creates that session's box.
  4. Spec test 8: `promote <key> --to <ledger>` writes the target with the `Promoted from` line and the full body.
  5. Spec tests 6 and 9: a box of session `s-0` with one open entry, mtimes set 13 days back: `CLAUDE_CODE_SESSION_ID=s-1 codescout box` lists it; set 14 days back: the next `codescout box` removes it and `expired.log` names the entry.
- [ ] **Step 2: Run `cargo test --test cli_box_scratch` — pass** (it builds on Tasks 1–5)
- [ ] **Step 3: Live check in a scratch clone of this repository**: add two notes from this session, promote one to `runtime/runtime`, read the root view; then remove the scratch clone.
- [ ] **Step 4: Commit** `-- tests/cli_box_scratch.rs`, and close the passover's `## Now` with `codescout box runtime/work-streams now <entry>` naming the commits.

---

## Not covered by this plan

- Retention of resident evidence and workspaces (bug `2026-11-29-resident-scratch-root-has-no-retention-cache-codescout`, issue `db0811b084ccb409`): another design.
- A hook at session end that runs `end` (spec D4 alternative, "may be added later as a reminder").
- Teaching agents to use the box (system prompt, SubagentStart text in claude-plugins): after this ships, measured.

## Self-review (writer, 2026-11-29)

- Spec coverage: D1 shape (a) → Task 1; the resident rule and its script test (Constraints) → Task 2; D6 kinds → Task 3; D3 promote from scratch, D4 `end`, `--session`, the caller with no id → Task 4; D4 report and expiry, operator decision 5 → Task 5; spec tests 2, 6, 7, 8, 9, 10 → Task 6.
- Writer's calls: `exit_when` is refused on a scratch readme (its end is fixed by D4); the box title is the first 8 characters of the session id; `promote` reuses `write::add` on the checkout so the target's own rules and commit policy apply unchanged; `Liveness::Unknown` counts as not live, the spec's rule for `UnresolvableHere`; session liveness moves to its own module before its third user (Task 5 Step 0).
- Types: `scratch_dir`, `scratch_boxes_dir`, `EXPIRED_LOG`, `report_and_expire`, `ScratchLine`, `ScratchAction`, `SCRATCH_TTL_DAYS` are spelled the same in every task.
