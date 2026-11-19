---
id: cd358ef660194c23
kind: plan
status: draft
title: 'Artifact identity Plan E4b-2: the event and history readers, and find across checkouts'
owners:
- marius
tags:
- identity
- plan-e
- e4b
- derived-readers
topic: artifact-identity
---

# Artifact identity Plan E4b-2: the event and history readers, and find across checkouts — Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** `doc(event_list)`, `doc(graph)`, `doc(state_at)`, `librarian(workspace_state_at)` and `doc(find)` at `scope=repo|umbrella|all` answer from the checkout's derived index and from git, in the shapes they have today, inside the server's 60 s tool timeout.

**Architecture:** Events and edges are read from the `event` and `edge` tables of `<git root>/.codescout/derived.db`. A past state is read from git: the document's blob at a cutoff commit, parsed by the same `parse_document` the index uses, so no catalog event is replayed. A scope wider than one checkout opens each member checkout's index on its own blocking thread under one deadline, and never mixes the old catalog and the derived index in one page.

**Tech Stack:** Rust, rusqlite, git2, `tokio::task::spawn_blocking`; the `librarian::derived` modules of E2 to E4b-1 and the E4a readers `get_derived.rs` and `find_derived.rs`.

**Spec:** `docs/superpowers/specs/2026-11-11-repo-relative-artifact-key-design.md` (§ The store boundary: `field_patch` events have no committed home, "git history of the file records more"; `status_change` and `superseded_by` live in the frontmatter and the entry's `log`; `note`, `verdict`, `intent`, `reviewed`, `external_signal` events are sections of the document; § A git-history cache is a cache; § Tools that change meaning). Inputs: E4b-1 state `docs/research/2026-11-17-artifact-identity-plan-e4b1-execution-state.md` (section "Start here for E4b-2"), E4a state `a680b3800e040a32` (§ Duties for E4b to E8), Plan E scout `02d716631c64e393` (§ E4). The Opus plan review of this plan is in the SDD workspace (`plan-review.md`: C1 to C3, I1 to I17, M1 to M14); this text answers it.

## Where E4b-2 sits

E4a flipped `doc(get)` and `doc(find)` at `scope=project`. E4b-1 made the refresh proportional and landed on `integration/identity-e4-e8-20261117` at `d00e57297`. E4b-2 flips the readers that answer about history and about more than one checkout. E4c (CLI, `constitution_check`, `goal_aggregation`, companion hooks, G6 id removal) and E4d (`doctor`, link scanner, `audit_doc_refs`) follow. The CLI builds its context with `DerivedSource::Absent`, so `codescout doc …` stays on the old catalog until E4c. The cutover window (Q4) stays ahead of every release.

## What the scout measured (2026-11-18, release, read-only run on this repository at `HEAD`)

| Work | Result |
|---|---|
| `rules_from_commit` | 8 ms |
| `parse_document` over all 2,879 `.md` blobs (42 MB), no cache | 1.07 s |
| first-parent walk of 8,266 commits | 195 ms |
| read and parse one blob at `HEAD~2` | 0.3 ms |
| event sections in this repository's files | 0 (not migrated yet: tests carry fixtures) |

So a per-document `state_at` costs under a millisecond after the index open (33 ms when current), a timestamp cutoff costs one first-parent walk, and a whole-tree read costs about a second. A cold index build is 5.5 s (disk 7 s); a seeded worktree 250 ms; so a fan-out over N cold checkouts is the one cost that can pass 60 s.

## Rulings made while writing this plan

Each ruling names what it costs if it is wrong. The executor records further rulings in the SDD ledger.

- **E4b2-R1 Scope.** In: `event_list` (module `timeline.rs`; there is no separate `timeline` action), `graph`, `state_at`, `workspace_state_at`, `doc(find)` at `repo|umbrella|all` and its widening hints. Out, ruled: `status` (it reports reindex progress rows of the old catalog; it reads no artifact identity; E5 owns it) and `context` (its entry-anchor packing reads old slugs `<slug>:<local>`, its `last_appraisal` reads catalog events, and its candidates come from the semantic path; it needs its own plan, **E4b-3**). Cost if wrong: the operator asks for `context` here; it becomes a further task.
- **E4b2-R2 Branch.** Worktree `.worktrees/e4b2-readers-20261118`, branch `feat/e4b2-readers-20261118` from `integration/identity-e4-e8-20261117` at `d00e57297`. It lands by `git fetch . <sha>:integration/identity-e4-e8-20261117` (a fast-forward-only ref update) after the gate runs green on that exact commit. Nothing reaches `experiments` before the cutover window; nothing is pushed. Every code commit subject ends with `(E4b-2 Task N)`.
- **E4b2-R3 One gate for the derived path.** A flipped tool reads the derived index exactly when `ctx.derived == DerivedSource::Checkout` and `derived_checkout(ctx)` is `Some` and the subject resolves in this checkout. A key resolves through `resolve_for_read`; a hex id follows `resolve_for_read` too (it refuses a hex with no old row and no derived match, and a row inside the checkout that is neither indexed nor skipped; it returns `ReadResolution::OldCatalog` only for rows outside both roots and for skipped paths). Otherwise the tool runs its old code unchanged. Output keys do not change (G6 is E4c); ids shown are the old ids from `OldIds::id_for`, as E4a-R8; where a node or row has a key a `key` field is added (additive).
- **E4b2-R4 Events come from sections, not replay.** `event_list` and the event nodes of `graph` read the `event` table. The derived path does not show: `field_patch`, `status_change`, `superseded_by`, `worktree_fork` and `worktree_merge` events, any event the old catalog holds with `text_twin = "skipped: …"`, and the events of a document no longer in the tree (the old path keeps those). An event's `id` is the section's `event_id`; two sections with one id are two rows (E2-R7). `since` is applied in SQL, not after the page is cut, so `truncated` describes the filtered set. An empty `kinds` list is no filter, as in the old SQL. The order is `created_at_ms DESC, heading_line DESC` (the old tie-break was the event id, a ULID; the two differ only for events of one millisecond). `resolved_by_verdict_id` is looked up among the events of the same document (a verdict in another document that resolves this intent is not shown). `triggered_by_source` stays `"<kind>:<uri>"`, built from `source_json`, and so does the source node id and the `triggered_by` edge of `graph`. Cost: the dropped events.
- **E4b2-R5 One event store per session.** Once `event_list` reads sections, `doc(get)` must too, or a session shows no events in one tool and some in the other. Task 4 moves the two event reads of `get`'s derived branch (`latest_event` and the freshness inputs, `get.rs` near line 448) to `query::events_of`, and, because the kind `superseded_by` has no section (so `freshness::compute` could never give `Superseded`), the derived branch of `get` sets freshness to `Superseded` when the document's status is `superseded` (the same rule as R6 for `state_at`; found in the Task 4 review). Precondition, checked in Task 4 Step 1 by reading `src/librarian/cutover/`: the cutover run that commits the `.gitignore` line also exports events to sections. If it does not, Task 4 stops and reports. **Result (Task 4 implementer, `cutover/mod.rs:5-6`, `plan.rs:920`, `apply.rs:53`, `derived_checkout` at `tools/mod.rs:222`): it does not.** The cutover never commits the `.gitignore` line (it runs no `git commit`, `git add` or `git mv`, D-R2); `cutover export` writes the event sections and the operator commits that result by hand, as a separate step from the line, and the read-side opt-in is the line alone. **Controller ruling (the operator's "go" on option (a) of the open item stands): proceed as written.** Cost: in the window between committing the line and committing the exported events a repository shows no events on the derived path; the cutover manual (Task 12 Step 4) orders the steps, exported events committed before the line. Until a repository's cutover has run, a repository that carries the line (this one does, `.gitignore:88-89`) shows no events on the derived path. **The operator decides this** (see "Open for the operator"): the alternative is a per-checkout marker that the events step has run, separate from the opt-in line.
- **E4b2-R6 `state_at` reads git, not events.** The document is read at `rel_path` (the path the current index gives it) in the cutoff commit's tree and parsed; `frontmatter` comes from its metadata. `field_patch` and `status_change` events are not replayed: the spec gives `field_patch` no committed home and the file is the record. For an entry document (`EntryDoc` parsed with a `log`), `status_at_as_of` is `status_after()` of the newest `log` item dated on or before the cutoff's UTC date (the spec's amendment: a squash merge erases git history, so the entry carries its own); the note says log dates are day-granular. `ParsedDocument` does not carry the `log` (the build drops it and a cache-shape change would need a `PARSER_VERSION` bump), so `at_commit` offers `entry_log_at(repo, cutoff, rel_path) -> Result<Option<Vec<LogItem>>>` (no `rules`: the entry parser reads only the frontmatter), and `state_from_parsed` takes the log as a parameter; `workspace_state_at` calls the helper per entry document (Task 6 ruling A). **Ruling D (after the Task 6 review): the log is read from the document's blob at `HEAD`, not from the cutoff blob.** The cutoff blob holds only items written before that commit, so reading it recovers nothing the frontmatter does not say; the log at `HEAD` is the history a squash merge would have erased from git, which is the reason for the rule. When the file is absent at `HEAD` (renamed or deleted) the helper falls back to the cutoff blob's log. When no item is dated on or before the cutoff's date, the status is the frontmatter status in the cutoff commit, with the day-granularity note. For any other document it is the frontmatter status at that commit. `latest_event_summary` and the freshness inputs come from the event sections of the parsed text with `created_at_ms <= cutoff.time_ms`. `supersession_chain` is the keys of the citations of the parsed document whose line maps to the canonical rel `supersedes` in `relation_rels` (label `Supersedes`, `lifecycle::relations`), taken from `Reference::File { key }`, each turned into an old id through `query::documents_with_key` and `OldIds::id_for` (the keys are kept as `supersession_keys`, additive). `freshness_at_as_of` is `Freshness::Superseded` when the status at the cutoff is `superseded` (the kind `superseded_by` has no section, so `freshness::compute` could never give it). A document with no file at that path in that commit is a recoverable refusal that says it may have been renamed; a document that is uncommitted (`DocumentRow.uncommitted`) says it is not committed at that commit. A rename is not followed. Cost: no rename following; catalog-only `status_change` events are lost (3 in the old catalog).
- **E4b2-R7 The cutoff.** `Cutoff { commit, time_ms }`: `time_ms` is the committer time of the commit in milliseconds (a rebased commit's author time is older than its place in history; the old tool used `authored_at`; the difference is the author/committer gap of rebased commits). A `commit` is a hash prefix of at least 4 hexadecimal characters that names one commit reachable from `HEAD` (a ref name such as `main` or `HEAD~2` is refused: the old tool took hash prefixes only). An ambiguous prefix names up to two short candidates (enumerated through the object database, since `revparse_single` gives none); an unknown or unreachable one says so and names `timestamp`. A `timestamp` is the newest first-parent commit of `HEAD` with committer time `<= timestamp`; none is a refusal that names the oldest commit's time.
- **E4b2-R8 Freshness at the cutoff is a cache value.** `doc_history.committed_at` is in **seconds**; the tool multiplies by 1000. The row is chosen by walk position: `doc_history.walk_pos` counts back from the indexed commit (0 is `HEAD`, larger is older); the cutoff commit's position is found by walking first-parent from `HEAD` to it; rows with `walk_pos >=` that position are at or before the cutoff and the newest of them has the smallest `walk_pos`; a cutoff commit that is not on the first-parent chain (a side branch) uses the newest row with `committed_at * 1000 <= time_ms` (Task 6 ruling B). That row's time is `file_updated_at`. When `history_meta.shallow = 1` `freshness_at_as_of` is `Freshness::Unknown` with `freshness_note: "history is bounded"`; when no row qualifies in an unbounded history it is `Unknown` with `freshness_note: "no history row at or before the cutoff"` (Task 6 ruling C; stricter than the spec's "never read as fact for an absent row": a row above the graft is real, but the rule stays simple). `freshness_now` uses the file's mtime as `get` does and the current index's events. Cost: bounded clones show `unknown` where the old catalog showed a value.
- **E4b2-R9 Wider scopes.** `repo` is the current checkout without the subdirectory prefix: no new index, no fan-out. `umbrella` (and `all`, which `resolve_scope` aliases to `umbrella` when one is configured, else refuses, unchanged) takes the members of the umbrella in `workspace.toml`, which the old filter uses (`or_of_prefixes(&umb.members)`; the spec's "name scan" is a later source: **a departure the operator may veto**). Each member is a path prefix, so it becomes `(git_root, prefix)`: the git root of the member and the member's subdirectory as a `rel_path` prefix (as `subdirectory_prefix` does); a session in a linked worktree uses its own checkout for its main checkout's member; members with one git root are one checkout, with the union of their prefixes. The call reads derived only when `ctx.derived == Checkout` and **every** member checkout is opted in (`guard::opted_in(git_root)`, the committed `.gitignore` line, factored out of `derived_checkout`). A member that is not opted in, has no git repository, or has an unborn `HEAD` is "not opted in" and sends the whole call to the old catalog with `hints.scope_store = "old_catalog"` and `hints.not_opted_in = [<repo names>]` (a no-git member: its name is its directory name, and the hint suggests `git init`). Pages never mix stores. Cost: an umbrella with one repository not yet cut over keeps the old behaviour until it is.
- **E4b2-R10 Fan-out deadline.** Members open concurrently, each on its own blocking thread, all against one `Instant` deadline (`tokio::time::timeout_at`, so N members never wait N times). The budget is half the project's `tool_timeout_secs` (`config/project.rs`; 30 s at the default of 60); `doc` is not exempted. A member not finished by the deadline is left out of the page and named in `hints.checkouts_pending` with `partial: true`; its open continues on its thread. A process-wide in-flight registry (`Mutex<HashSet<PathBuf>>` of roots being opened) keeps a retry from starting a second cold build of a root whose open is still running: that member is reported pending at once. A member whose open fails (a refused guard, `SQLITE_BUSY` after the 5 s busy timeout of a stale index, an I/O error) is named in `hints.checkouts_failed` with its outermost message. Pending and failed members are named by `build::repo_name_of` on their committed `.codescout/repo.toml` (read through git), else the directory name; never by a path. `total` and every count then cover only the answering members, and the hint says so (negative results name their scope, ADR 2026-08-27). Cost: a slow first call over cold checkouts returns a partial answer with a way to retry.
- **E4b2-R11 Order and widening hints.** Across members the order is E4a-R9's total order (uncommitted first, `updated_at` descending, then `rel_path`) with the member's repo name before `rel_path` as the last key; each item carries `repo`. Once a checkout reads derived at project scope, `more_in_repo` is counted from the same index (Task 8 changes the E4a path on purpose and updates its test), so that following `expand` delivers the count. `more_in_umbrella` and `more_in_workspace` are omitted on the derived path (counting them would open every member to print a hint); `widen_to_umbrella` is added (additive) with the member count and the call to make. The derived path counts no main twins, so bug `3da0c4251d56a2b9` does not arise there. `semantic` search stays on the old catalog (E5). The prompt surfaces that name `more_in_umbrella` (`src/prompts/guides/librarian-runtime.md`, `src/librarian/prompts/companion_hint.md`) are checked in Task 10 against `src/prompts/README.md`.
- **E4b2-R12 `graph` on the derived path.** A node is a document (id = old id, `key`); an edge is a resolved `edge` row (`dst_key` not NULL, kind `file` or `entry`), its `rel` the stored `rel` or `"cites"` when it is NULL, and `rels` filters on that value. Outgoing edges only, as today. Edges are deduplicated on `(src, dst, rel)`, keeping the first in `ord` order (the old `artifact_link` key is `(src_id, dst_id, rel)`; the derived table holds one row per citation, so a document that cites one target four times would otherwise show four identical edges; found in the Task 5 review). `unresolved` (additive) counts the document's edges of kinds `unknown_key`, `key_collision`, `undefined_token`, `ambiguous_token` and `malformed`; edges of kind `local` and `cross_repo` are neither. With `include_events`, event nodes come from the `event` table of each visited document (their `artifact_id` is the old id of that document), edges `parent`, `resolves`, `mutates` and `triggered_by` from its columns, and a `source_json` becomes the node `{"node_type": "source", "id": "<kind>:<uri>", "kind", "uri"}` (R4).
- **E4b2-R13 `workspace_state_at` population.** The population is the documents of the cutoff tree (`documents_at`), with `kinds` and `include_archived` read from the metadata **at the cutoff**: a document deleted since appears (its old id is `OldIds::id_for` of its path; in a linked worktree session it carries the main-root id), one added since does not. The old population was today's catalog rows; this is the time-travel reading. The cap of 200 takes the first 200 by `rel_path`, `more_in_scope` counts the rest. `freshness_now` comes from each member's current index. Cost: a document whose status changed since is filtered by its old status.
- **E4b2-R14 Limits** (release, `/dev/shm`, this repository, current index; each about twice the measured parts; a miss stops the plan like E4b1-R12). Measured on the fixture of Task 12 Step 1 (a clone of this repository plus a document with 50 event sections and one with a verdict chain): `event_list` ≤ 100 ms; `graph` depth 3 ≤ 200 ms; `state_at` by commit ≤ 150 ms and by timestamp ≤ 400 ms; `workspace_state_at` at project scope ≤ 2.5 s and at an umbrella of three clones ≤ 6 s; `find` `scope=repo` ≤ 150 ms; `find` over an umbrella of three current clones ≤ 400 ms; and the number of cold clones that fit before the answer turns partial is printed (no limit; it is the figure the cutover guide quotes).
- **E4b2-R15 Carried E4a findings.** The double `derived_checkout` per `get` is not in `get.rs`: it is `resolve_doc_refs` plus `get_derived::subject`; this plan does not remove it (one repository read and one blob read; E4c may). A reader test for a linked worktree and one for a bare repository: Tasks 2 and 7. Done in E4b-1: `history_meta` holds one row (E4b1-R5). Later: `report.history` can say `Reused` after `settle` dropped the history, an unknown stored `change_kind`, `read_stored`'s first-parent check order, one extra tree read in an extension, a shallow clone staying `Current` after `--deepen`, `is_current` against `history::reusable` on a bounded index (E5, with the history work); the `OldCatalog` race refusal that names `reindex`, the `create` and `update` result shape (E4c); the old path's missing `hidden_archived` (E8 deletes the old path).

## Global Constraints

- Nothing is pushed. Nothing reaches `experiments` before the cutover window (Q4).
- `TOOL_SURFACE_CHAR_BUDGET` is 57_574 and is never raised. This plan edits no tool description or schema; `server::tests::tool_surface_under_budget` stays green with no edit. A prompt-surface edit (Task 10) follows `src/prompts/README.md`.
- A read opens `derived.db` only through `derived::reader::open_fresh`, called through `read_fresh` or `read_members` (blocking thread, no catalog lock held: E4a-R20). A new module that names the path or calls `derived_catalog_in` is added to the tripwire in `tests/inline_gates.rs` (`only_the_reader_and_the_cutover_use_the_checkouts_catalog_path`); a module that only calls `open_fresh` needs no entry.
- No new text, error or hint names an absolute path (E4a refusals); a git message is not passed through (git2's class and code only).
- `doc_history` is read only as a labelled cache (spec amendment `b6770f764`): nothing shows `doc_history.status` or `.author` as the record.
- Every project has git (operator, 2026-11-18); a read may write `.codescout/derived.db` for now (operator, 2026-11-18).
- `doc` is not exempted from the 60 s `tool_timeout_secs`.
- `Fresh.root` and `Fresh.refresh` carry `#[cfg_attr(not(test), expect(dead_code, …))]`: a task that reads either in production removes that attribute, or `clippy -D warnings` fails the gate.
- Gate: `CODESCOUT_GATE_TMPFS_BASE=/dev/shm ./scripts/gate.sh`, green on the exact commit that lands. Per task: `scripts/with-slot.sh cargo test --lib <module>` and `rustfmt --edition 2021 --check` on the touched files.
- Shared-checkout rules: stage by exact path, `git diff --cached --name-only`, then `git commit -m … -- <paths>` in separate calls; never `git stash`, never `--no-verify`, never unstage a peer's staged paths. In this worktree plan and tracker writes pass `workspace=<main root>`.

## Review Focus

1. A `commit` prefix that matches two commits, a prefix shorter than 4 characters, a ref name, a commit not reachable from `HEAD`, an unborn `HEAD`, a cutoff before the first commit → Task 2 and Task 6 tests.
2. A document with no events, one with more events than `limit` (the overfetch and `truncated` flag), a `kinds` filter that matches none, and an empty `kinds` list → Task 1 and Task 4 tests.
3. A tree entry at the path that is a symlink, a submodule, a directory, a file outside the cutoff's key space, or a file that is not UTF-8 → Task 2 tests (`EntryAt`, `AtCommit::NotADocument`), surfaced as refusals by Tasks 6 and 11.
4. A member checkout that is not opted in, has no git, has an unborn `HEAD`, is slow, or whose stale index another process holds locked; and a retry while a member's open is still running → Task 7 tests.
5. `workspace_state_at` with a cutoff before any document (empty population names its scope), a `timestamp` in the future (clamps to `HEAD`), and a document deleted since the cutoff (it appears) → Task 11 tests.

---

### Task 1: Event, edge and history readers over the derived tables

**Files:**
- Modify: `src/librarian/derived/query.rs`
- Test: the `tests` module of `query.rs` (the E4a fixtures `doc`, `hist`, `meta` and `origin_with_two_commits` show the style)

**Interfaces:**
- Consumes: the `event`, `edge`, `document`, `doc_history` and `history_meta` tables (`schema.rs` `SCHEMA_SQL`).
- Produces (all `pub`, in `query.rs`):
  - `struct EventRecord { rel_path: String, heading_line: u32, event_id: String, kind: String, created_at_ms: i64, author: Option<String>, anchor_commit: Option<String>, head_commit: Option<String>, parent: Option<String>, resolves: Option<String>, source: Option<serde_json::Value>, mutates: Vec<String>, payload: serde_json::Value }`
  - `fn events_of(conn: &Connection, rel_path: &str, kinds: Option<&[String]>, since_ms: Option<i64>, until_ms: Option<i64>, limit: usize) -> rusqlite::Result<Vec<EventRecord>>` — E4b2-R4 order, both bounds inclusive, at most `limit` rows; `None` and `Some(&[])` for `kinds` both mean no filter.
  - `fn event_resolved_by(conn: &Connection, rel_path: &str, event_id: &str) -> rusqlite::Result<Option<String>>` — the `event_id` of the newest event of that document whose `resolves` is `event_id`.
  - `struct EdgeRecord { src_rel_path: String, dst_rel_path: String, dst_key: String, rel: String, kind: String }`
  - `fn edges_from(conn: &Connection, rel_path: &str) -> rusqlite::Result<(Vec<EdgeRecord>, usize)>` — the resolved edges (E4b2-R12) in `ord` order with `dst_rel_path` joined from `document.key`, and the `unresolved` count of R12.
  - `struct HistoryRow { walk_pos: i64, commit_sha: String, committed_at_s: i64 }`; `fn history_of(conn: &Connection, rel_path: &str) -> rusqlite::Result<Vec<HistoryRow>>` (ascending `walk_pos`); `fn history_is_bounded(conn: &Connection) -> rusqlite::Result<bool>` (`history_meta.shallow = 1`).

- [ ] **Step 1: Write the failing tests** `events_of_returns_newest_first_and_honours_every_bound`, `events_of_keeps_two_sections_with_one_id_as_two_rows`, `events_of_with_a_kinds_filter_that_matches_none_is_empty`, `events_of_with_an_empty_kinds_list_is_no_filter`, `event_resolved_by_finds_the_verdict_in_the_same_document_only`, `event_resolved_by_with_two_verdicts_takes_the_newest`, `edges_from_gives_cites_for_a_null_rel`, `edges_from_counts_malformed_and_unknown_key_as_unresolved_but_not_local_or_cross_repo`, `edges_from_joins_dst_key_to_the_documents_path`, `history_of_is_ascending_and_in_seconds`, `history_is_bounded_reads_the_meta_row` (fixture: documents built through the E2 build over a temp git repository whose files carry event sections written with `catalog::event_text::render_event_section` and citations).
- [ ] **Step 2: Run** `scripts/with-slot.sh cargo test --lib derived::query` → fails (functions undefined).
- [ ] **Step 3: Implement** the types and functions above. One `SELECT` per function, no `LIKE`; `kinds` as `IN (…)` with bound parameters; `payload` and `source` parsed from their JSON columns (a column that does not parse is an `Err`, not `Null`).
- [ ] **Step 4: Run** the same command → pass.
- [ ] **Step 5: Commit** `feat(identity): event, edge and history readers over the derived index (E4b-2 Task 1)`.

### Task 2: Documents at a commit, read from git

**Files:**
- Create: `src/librarian/derived/at_commit.rs`
- Modify: `src/librarian/derived/scan.rs` (the typed `entry_at`), `src/librarian/derived/mod.rs` (one `pub mod at_commit;` line)
- Test: the `tests` modules of `at_commit.rs` and `scan.rs`

**Interfaces:**
- Consumes: `build::{parse_document, rules_from_commit, key_space_from_commit, ParsedDocument, CompiledRule}`; `scan::{scan_commit, blob_text, ScannedFile, Skip}`. Do not write a second file selection.
- Produces:
  - in `scan.rs`: `pub(super) enum EntryAt { Absent, Symlink, NotBlob, NotUtf8, Text(String) }` and `pub(super) fn entry_at(repo: &git2::Repository, commit: &git2::Commit, rel_path: &str) -> anyhow::Result<EntryAt>`; `blob_text` becomes a wrapper of it that keeps its loud errors for `rules_from_commit` and `repo_name_of`.
  - in `at_commit.rs` (all `pub`): `struct Cutoff { pub commit: git2::Oid, pub time_ms: i64 }`; `enum CutoffSpec<'a> { Commit(&'a str), TimestampMs(i64) }`; `fn resolve_cutoff(repo: &git2::Repository, spec: CutoffSpec<'_>) -> anyhow::Result<Cutoff>` (E4b2-R7; its refusals are `LibrarianRecoverableError`s naming no path); `enum AtCommit { Document(Box<ParsedDocument>), Absent, NotADocument(&'static str) }` with the reasons `"not a regular file"`, `"not UTF-8"` and `"outside the key space"`; `fn document_at(repo: &git2::Repository, cutoff: &Cutoff, rel_path: &str, rules: &[CompiledRule]) -> anyhow::Result<AtCommit>` (applies the cutoff commit's key space as `scan_commit` does); `fn documents_at(repo: &git2::Repository, cutoff: &Cutoff, rules: &[CompiledRule], under: Option<&str>) -> anyhow::Result<Vec<(String, ParsedDocument)>>` (every document of the cutoff tree under the prefix, sorted by `rel_path`).

- [ ] **Step 1: Write the failing tests** in `at_commit.rs`: `a_prefix_matching_two_commits_is_refused_naming_two_short_candidates`, `a_prefix_under_four_characters_and_a_ref_name_are_refused`, `a_commit_not_reachable_from_head_is_refused_and_names_timestamp`, `a_timestamp_picks_the_newest_first_parent_commit_at_or_before_it`, `a_timestamp_in_the_future_is_head`, `a_timestamp_before_the_first_commit_is_refused`, `document_at_reads_the_blob_of_that_commit_not_the_working_tree`, `document_at_reports_a_symlink_a_submodule_and_a_directory_as_not_a_regular_file`, `document_at_reports_non_utf8_as_not_utf8`, `document_at_reports_a_file_outside_the_key_space`, `a_path_absent_at_the_commit_is_absent`, `documents_at_head_equals_the_documents_of_the_index` (a clean working tree; an index built at `HEAD`: the same `rel_path` set, and per path the same `kind`, `status`, `title` and `key_of(rel_path)` as `query::documents`), `documents_at_works_in_a_linked_worktree_and_a_bare_repository`; in `scan.rs`: `entry_at_types_every_case_and_blob_text_keeps_its_errors`.
- [ ] **Step 2: Run** `scripts/with-slot.sh cargo test --lib derived::at_commit derived::scan` → fails.
- [ ] **Step 3: Implement.** Cutoff by prefix: enumerate commits by object-database prefix (`git2` `Odb::foreach` or `revparse_single` for the unique case), then `graph_descendant_of(head, id)` (or equal to `head`). A timestamp walks `HEAD`'s first parents (`parent(0)`), as measured (195 ms for 8,266 commits). `documents_at` is `scan_commit` plus `parse_document` of each `Ok` text under the cutoff commit's rules; a file with a `Skip` is not a document and is left out.
- [ ] **Step 4: Run** the same command and `cargo test --lib derived::scan` → pass. The oracle test is the contract: if it needs the file selection to change, stop and report.
- [ ] **Step 5: Commit** `feat(identity): read documents at a commit from git (E4b-2 Task 2)`.

### Task 3: Keys reach the derived readers

**Files:**
- Create: `src/librarian/tools/derived_read.rs`
- Modify: `src/librarian/tools/doc_ref.rs` (the E4a-R14 exemption and the module doc), `src/librarian/tools/get_derived.rs` (a `#[cfg(test)]` open counter in `read_fresh`), `src/librarian/tools/mod.rs` (module line), `src/librarian/derived/reader.rs` (remove the `expect(dead_code)` on `root`)
- Test: `tests` modules of `doc_ref.rs` and `derived_read.rs`

**Interfaces:**
- Consumes: `derived_checkout`, `read_fresh`, `resolve_for_read`, `ReadTarget`, `old_ids`, `OldIds`.
- Produces (in `derived_read.rs`): `pub(super) enum Read<T> { Derived { value: T, target: ReadTarget }, OldCatalog(String) }` and `pub(super) async fn with_subject<T: Send + 'static>(ctx: &ToolContext, id: &str, read: impl FnOnce(&Fresh, &ReadTarget, &OldIds) -> anyhow::Result<T> + Send + 'static) -> anyhow::Result<Read<T>>`. Two hops, as E4a's `subject`: `derived_checkout(ctx)` (none → `OldCatalog(id)`), `read_fresh(project, Ok).await` (blocking open, owned `Fresh` back), `resolve_for_read` and `old_ids(ctx, project)` on the async side (`&ToolContext` is not `'static`; `OldIds` is `Send`), then a second `spawn_blocking` that moves `Fresh`, the target and the ids into `read`. In `doc_ref.rs`: `const DERIVED_READ_ACTIONS: [&str; 1] = ["get"];` — the list a tool joins **in the commit that makes it call `with_subject`** (Tasks 4 to 6 each add their action, `event_list`, `graph`, `state_at`, with their own contrast test), because an action in the list whose tool does not yet read the derived index would receive an unresolved key and answer an empty success; the exemption that today names `get` alone covers the actions in the list when `derived_checkout(ctx)` is `Some`.

- [ ] **Step 1: Write the failing tests** `a_key_of_a_document_the_old_catalog_lacks_is_answered_on_the_derived_path_for_event_list_graph_and_state_at` (the same call with no derived checkout is refused by the old resolver), `a_hex_id_follows_resolve_for_read_not_the_old_resolver`, `with_subject_opens_the_index_once_per_call` (the counter), `with_subject_hands_the_closure_the_old_ids`, `with_subject_with_no_derived_checkout_is_the_old_catalog`.
- [ ] **Step 2: Run** `scripts/with-slot.sh cargo test --lib tools::derived_read tools::doc_ref` → fails.
- [ ] **Step 3: Implement** the exemption and `with_subject`. Do not move `get` onto `with_subject`.
- [ ] **Step 4: Run** the same command and `cargo test --lib tools::get` → pass.
- [ ] **Step 5: Commit** `feat(identity): keys reach the derived readers through one subject helper (E4b-2 Task 3)`.

### Task 4: `event_list` reads the event sections, and `get` with it

**Files:** Modify `src/librarian/tools/timeline.rs`, `src/librarian/tools/get_derived.rs` and `src/librarian/tools/get.rs` (the two event reads of the derived branch). Test: `tests` modules of `timeline.rs` and `get.rs`.

**Interfaces:** Consumes `with_subject` (Task 3), `events_of`, `event_resolved_by` (Task 1). Produces nothing new (`get_derived::Derived` gains `latest_event: Option<EventRecord>`). In this commit add `"event_list"` to `DERIVED_READ_ACTIONS` (`doc_ref.rs`) with a contrast test through `resolve_doc_refs` (the key is left as given with a derived checkout, refused without), and remove the `expect(dead_code)` attributes of `with_subject` and `Read` (`derived_read.rs`).

- [ ] **Step 1: Record the precondition of E4b2-R5.** The check was made once (result in R5: the cutover does not commit the line; ruling: proceed). Write in the report the file:line evidence you re-verify, then continue; do not stop.
- [ ] **Step 2: Write the failing tests** `event_list_on_a_derived_checkout_reads_the_event_sections`, `event_list_pages_with_truncated_and_a_hint_when_more_match`, `event_list_since_is_applied_before_the_page_is_cut`, `event_list_shows_resolved_by_verdict_id_and_resolves_intent_id`, `event_list_triggered_by_source_is_kind_colon_uri`, `event_list_mutates_artifacts_are_old_ids`, `event_list_by_key_and_by_hex_id_agree`, `event_list_on_a_document_with_no_events_is_empty_not_an_error`, `event_list_with_no_derived_checkout_is_unchanged` (the existing tests keep passing untouched), and in `get.rs` `get_on_a_derived_checkout_reads_latest_event_and_freshness_from_the_sections`.
- [ ] **Step 3: Run** `scripts/with-slot.sh cargo test --lib tools::timeline tools::get` → fails.
- [ ] **Step 4: Implement** the derived branch of `timeline::call` (overfetch `limit + 1`, truncate; keep every output key of today: `id`, `kind`, `payload`, `anchor_commit`, `head_commit`, `author`, `created_at`, `parent_event_id`, `triggered_by_source`, `mutates_artifacts`, `resolves_intent_id`, `resolved_by_verdict_id`) and `get`'s event facts (E4b2-R5).
- [ ] **Step 5: Run** the same command → pass.
- [ ] **Step 6: Commit** `feat(identity): event_list and get read event sections from the derived index (E4b-2 Task 4)`.

### Task 5: `graph` reads the edge table

**Files:** Modify `src/librarian/tools/graph.rs`. Test: its `tests` module.

**Interfaces:** Consumes `with_subject` (Task 3), `edges_from`, `events_of` (Task 1). Produces nothing new. In this commit add `"graph"` to `DERIVED_READ_ACTIONS` with its contrast test (as Task 4).

- [ ] **Step 1: Write the failing tests** `graph_on_a_derived_checkout_follows_resolved_edges_to_depth`, `graph_nodes_carry_old_ids_and_keys`, `graph_rels_filter_uses_cites_for_an_unlabelled_edge`, `graph_unresolved_counts_the_five_kinds_and_not_local_or_cross_repo`, `graph_depth_outside_one_to_three_is_refused_as_today`, `graph_include_events_adds_event_nodes_with_the_old_artifact_id_and_parent_resolves_mutates_triggered_by_edges`, `graph_names_a_source_node_with_the_kind_colon_uri_id`, `graph_with_no_derived_checkout_is_unchanged`.
- [ ] **Step 2: Run** `scripts/with-slot.sh cargo test --lib tools::graph` → fails.
- [ ] **Step 3: Implement** E4b2-R12: breadth-first over `edges_from` with one open index for the whole call (the closure given to `with_subject` runs the walk), the visited set keyed by `rel_path`.
- [ ] **Step 4: Run** → pass.
- [ ] **Step 5: Commit** `feat(identity): graph reads edges and events from the derived index (E4b-2 Task 5)`.

### Task 6: `state_at` reads the document at the cutoff

**Files:** Modify `src/librarian/tools/state_at.rs` (`replay_state_at` and `resolve_cutoff_ts` stay: the old paths call them), `src/librarian/derived/reader.rs` (remove the `expect(dead_code)` on `refresh` only if this task reads it). Test: the `tests` module of `state_at.rs`.

**Interfaces:** Consumes `with_subject` (Task 3), `resolve_cutoff`, `document_at` (Task 2), `events_of`, `history_of`, `history_is_bounded` (Task 1), `freshness::{compute, FreshnessInputs, Freshness}`. In this commit add `"state_at"` to `DERIVED_READ_ACTIONS` with its contrast test (as Task 4), and remove the `expect(dead_code)` on `Fresh.root` in `reader.rs` (this task reads it in production). Produces `pub(crate) fn state_from_parsed(parsed: &ParsedDocument, cutoff: &Cutoff, history: &HistoryAt, old_ids: &OldIds, keys: &dyn Fn(&str) -> Option<String>) -> DerivedState` where `DerivedState` is `ReplayedState` plus `supersession_keys: Vec<String>` and `freshness_note: Option<&'static str>`, and `pub(crate) fn history_at(rows: &[HistoryRow], bounded: bool, cutoff_pos: Option<i64>, cutoff: &Cutoff) -> HistoryAt` (E4b2-R8) — both shared with Task 11. `ReplayedState` gains no field; `DerivedState` wraps it.

- [ ] **Step 1: Write the failing tests** `state_at_by_commit_shows_the_status_the_file_had_in_that_commit`, `state_at_does_not_replay_a_field_patch_event` (the old catalog holds one; the derived answer ignores it), `state_at_of_an_entry_document_reads_the_status_from_its_log_at_the_cutoff_date`, `state_at_by_timestamp_uses_the_newest_first_parent_commit`, `state_at_names_a_missing_path_as_possibly_renamed_and_an_uncommitted_one_as_not_committed`, `state_at_refuses_a_symlink_blob_and_non_utf8`, `state_at_freshness_is_unknown_with_a_note_on_a_bounded_history`, `state_at_freshness_uses_the_walk_position_row_and_seconds_times_1000`, `state_at_freshness_with_out_of_order_committer_times_follows_the_walk`, `state_at_freshness_is_superseded_when_the_status_at_the_cutoff_is_superseded`, `state_at_latest_event_summary_ignores_events_after_the_cutoff`, `state_at_supersession_chain_is_old_ids_and_keys_come_with_it`, `state_at_with_both_or_neither_cutoff_is_refused_as_today`, `state_at_with_no_derived_checkout_is_unchanged`.
- [ ] **Step 2: Run** `scripts/with-slot.sh cargo test --lib tools::state_at` → fails.
- [ ] **Step 3: Implement** E4b2-R6 to R8: one `with_subject` call opens the index; the closure opens the repository at `fresh.root`, resolves the cutoff, reads `document_at`, reads the history rows and the bounded flag, and the current events for `freshness_now`.
- [ ] **Step 4: Run** → pass.
- [ ] **Step 5: Commit** `feat(identity): state_at reads the document at the cutoff commit (E4b-2 Task 6)`.

### Task 7: The checkouts of a scope, opened under one deadline

**Files:**
- Create: `src/librarian/derived/fanout.rs`
- Modify: `src/librarian/derived/guard.rs` (`opted_in(git_root: &Path) -> anyhow::Result<bool>`, beside `IGNORE_LINE`; `tools::derived_checkout` calls it), `src/librarian/tools/scope.rs` (`members_of`, beside `apply_scope`), `src/librarian/derived/mod.rs`, `src/librarian/tools/doc_ref.rs` (`OldIds::for_root`)
- Test: the `tests` modules of `fanout.rs` and `scope.rs`

**Interfaces:**
- Consumes: `open_fresh`, `opted_in`, `WorkspaceConfig` (`umbrellas[].members: Vec<PathBuf>` are path prefixes) and `CurrentProject`.
- Produces: in `scope.rs` `pub(crate) struct Member { pub git_root: PathBuf, pub prefixes: Vec<String> }`, `pub(crate) struct Members { pub checkouts: Vec<Member>, pub not_opted_in: Vec<String> }` and `pub(crate) fn members_of(ws: &WorkspaceConfig, current: Option<&CurrentProject>, scope: Scope) -> anyhow::Result<Members>` (E4b2-R9; `Project` and `Repo` give the current git root only; the caller has already checked `ctx.derived == DerivedSource::Checkout`); in `fanout.rs` `pub(crate) struct Answered<T> { pub repo: String, pub root: PathBuf, pub value: T }`, `pub(crate) struct Fanout<T> { pub answered: Vec<Answered<T>>, pub pending: Vec<String>, pub failed: Vec<(String, String)> }`, `pub(crate) async fn read_members<T: Send + 'static>(roots: &[PathBuf], deadline: tokio::time::Instant, opener: fn(&Path) -> anyhow::Result<Fresh>, read: impl Fn(Fresh) -> anyhow::Result<T> + Send + Sync + 'static) -> Fanout<T>` (E4b2-R10; production `opener` is `open_fresh`), `pub(crate) fn fanout_budget(tool_timeout_secs: u64) -> Duration` (half), and in `doc_ref.rs` `OldIds::for_root(root: &Path) -> OldIds` (ids from `artifact_id_from_abs(root/rel)`, no worktree map).

- [ ] **Step 1: Write the failing tests** in `scope.rs`: `members_of_project_and_repo_is_the_current_git_root`, `members_of_umbrella_maps_a_member_subdirectory_to_a_git_root_and_a_prefix`, `members_of_umbrella_dedupes_one_git_root_and_unions_its_prefixes`, `a_linked_worktree_session_uses_its_own_root_for_its_main_checkouts_member`, `a_member_with_no_git_an_unborn_head_or_no_committed_line_is_not_opted_in`, `a_non_checkout_context_reads_the_old_catalog_at_umbrella_scope`; in `fanout.rs`: `read_members_returns_every_answer_when_all_are_current`, `a_member_over_the_deadline_is_pending_and_its_open_still_finishes` (a test opener blocked on a barrier; afterwards the index is current), `one_deadline_bounds_the_wait_for_many_slow_members`, `a_retry_while_an_open_is_in_flight_is_pending_at_once_and_starts_no_second_open`, `a_stale_index_locked_by_another_process_is_failed_after_the_busy_timeout` (a test busy timeout; a current index answers under WAL), `a_failed_message_names_no_absolute_path`, `pending_and_failed_members_are_named_from_repo_toml_else_the_directory_name`.
- [ ] **Step 2: Run** `scripts/with-slot.sh cargo test --lib tools::scope derived::fanout` → fails.
- [ ] **Step 3: Implement** with one `spawn_blocking` per root and `tokio::time::timeout_at` on each join (a thread cannot be cancelled and must not be); the in-flight registry removes a root when its thread ends, also on panic (a drop guard).
- [ ] **Step 4: Run** → pass; also `cargo test --lib tools::doc_ref` (the `derived_checkout` tests) → pass.
- [ ] **Step 5: Commit** `feat(identity): open the checkouts of a scope under one deadline (E4b-2 Task 7)`.

### Task 8: `doc(find)` at `repo` scope

**Files:** Modify `src/librarian/tools/find.rs`, `src/librarian/tools/find_derived.rs`. Test: `find_derived_tests.rs`.

**Interfaces:** Consumes `derived_page` (E4a). Produces `derived_page` accepting a subdirectory prefix of `None` (scope `repo`), and `more_in_repo` counted from the same index (E4b2-R11).

- [ ] **Step 1: Write the failing tests** `find_scope_repo_lists_the_whole_checkout_not_just_the_project_subdirectory`, `find_more_in_repo_at_project_scope_is_the_count_scope_repo_delivers`, `find_scope_repo_in_a_linked_worktree_counts_no_main_twins`, `find_semantic_stays_on_the_old_catalog_at_scope_repo`, `find_scope_repo_on_a_checkout_that_is_a_bare_repository_is_refused_as_a_non_checkout`.
- [ ] **Step 2: Change the E4a tests on purpose, and list them in the report:** `semantic_and_wider_scopes_still_read_the_old_catalog` (`find_derived_tests.rs:655-669`: rewrite its `repo` half, keep its `semantic` half), the assertion at `find_derived_tests.rs:757-760` ("more_in_repo stays the old catalog's"), and the module doc of `find_derived.rs:1-9`.
- [ ] **Step 3: Run** `scripts/with-slot.sh cargo test --lib tools::find tools::find_derived` → fails.
- [ ] **Step 4: Implement** it. The project-scope result is otherwise as E4a left it.
- [ ] **Step 5: Run** the same command and `cargo test --lib server::tests::tool_surface_under_budget` → pass.
- [ ] **Step 6: Commit** `feat(identity): doc(find) scope repo reads the checkout's index (E4b-2 Task 8)`.

### Task 9: `doc(find)` at `umbrella` and `all`

**Files:** Modify `src/librarian/tools/find.rs`, `src/librarian/tools/find_derived.rs`. Test: `find_derived_tests.rs`.

**Interfaces:** Consumes Task 7 (`members_of`, `read_members`, `OldIds::for_root`), `derived_page`. Produces `derived_page_scoped(ctx: &ToolContext, members: &Members, filter: Option<&FilterNode>, archived: ArchivedCount<'_>, limit: usize, offset: usize) -> Result<(DerivedPage, FanoutNotes)>` where `FanoutNotes { pending: Vec<String>, failed: Vec<(String, String)>, members: usize }`; per member it uses the member's root, its prefixes, `OldIds::for_root` and the repo name from the open index's `checkout` row.

- [ ] **Step 1: Write the failing tests** `find_scope_umbrella_merges_checkouts_in_the_total_order_with_repo_on_each_item`, `find_scope_umbrella_with_one_repo_not_opted_in_reads_the_old_catalog_and_says_so`, `find_scope_umbrella_with_a_no_git_member_names_it_and_suggests_git_init`, `find_with_a_pending_member_is_partial_and_names_it`, `find_with_a_failed_member_is_partial_and_names_it_with_its_message`, `find_offset_and_limit_page_over_the_merged_order`, `find_hidden_archived_counts_over_every_answering_member`, `find_scope_all_aliases_umbrella_and_is_refused_without_one_as_today`, `find_on_a_non_checkout_context_reads_the_old_catalog_at_umbrella_scope`.
- [ ] **Step 2: Run** `scripts/with-slot.sh cargo test --lib tools::find tools::find_derived` → fails.
- [ ] **Step 3: Implement** E4b2-R9 to R11 in `find`'s `derived_project` decision: the scope picks a `Members` set; one non-opted-in member sends the call to the old catalog whole.
- [ ] **Step 4: Run** → pass.
- [ ] **Step 5: Commit** `feat(identity): doc(find) reads the member checkouts of umbrella and all scope (E4b-2 Task 9)`.

### Task 10: Widening hints and the prompt surfaces

**Files:** Modify `src/librarian/tools/find.rs` (`build_hints`), `src/prompts/guides/librarian-runtime.md` and `src/librarian/prompts/companion_hint.md` only if they describe the count of `more_in_umbrella`. Test: `find_derived_tests.rs`.

- [ ] **Step 1: Write the failing tests** `the_derived_path_omits_more_in_umbrella_and_more_in_workspace_and_adds_widen_to_umbrella_with_the_member_count`, `widen_to_umbrella_names_the_call_to_make`, `an_old_catalog_call_keeps_every_widening_hint_as_before`.
- [ ] **Step 2: Run** `scripts/with-slot.sh cargo test --lib tools::find tools::find_derived` → fails.
- [ ] **Step 3: Implement** E4b2-R11. Read `src/prompts/README.md` § Caps and the style guide before touching a prompt surface; a prompt text change that is not character-neutral re-measures `tool_surface_under_budget` and logs it; the guide says whether `ONBOARDING_VERSION` bumps.
- [ ] **Step 4: Run** the same command, `cargo test --lib server::tests::tool_surface_under_budget` and the prompt-surface tests (`cargo test --lib prompts::`) → pass.
- [ ] **Step 5: Commit** `feat(identity): the widening hints of find on the derived path (E4b-2 Task 10)`.

### Task 11: `workspace_state_at` reads the tree at the cutoff

**Files:** Modify `src/librarian/tools/workspace_state_at.rs`. Test: its `tests` module.

**Interfaces:** Consumes Task 2 (`documents_at`), Task 6 (`state_from_parsed`, `history_at`), Task 7 (`members_of`, `read_members`, `OldIds::for_root`). Produces nothing new.

- [ ] **Step 1: Write the failing tests** `workspace_state_at_lists_the_documents_of_the_cutoff_tree`, `a_document_deleted_since_the_cutoff_appears_and_one_added_since_does_not`, `kinds_and_include_archived_filter_on_the_metadata_at_the_cutoff`, `freshness_filter_applies_to_freshness_at_as_of_and_superseded_is_reachable`, `a_cutoff_before_any_document_is_empty_and_names_its_scope`, `a_future_timestamp_is_head`, `the_cap_of_200_takes_the_first_200_by_rel_path_and_reports_more_in_scope`, `scope_umbrella_reads_every_member_or_names_the_pending_ones`, `scope_umbrella_with_a_member_not_opted_in_reads_the_old_catalog`, `workspace_state_at_with_no_derived_checkout_is_unchanged`.
- [ ] **Step 2: Run** `scripts/with-slot.sh cargo test --lib tools::workspace_state_at` → fails.
- [ ] **Step 3: Implement** E4b2-R6 to R10 and R13: `documents_at` per member (parse cost measured 1.07 s for 2,879 documents), at-as-of values from the parsed text, `freshness_now` from each member's current index.
- [ ] **Step 4: Run** → pass.
- [ ] **Step 5: Commit** `feat(identity): workspace_state_at reads the tree at the cutoff (E4b-2 Task 11)`.

### Task 12: Measurement, gate and the manual

**Files:** Modify `src/librarian/derived/reader.rs` (add `measure_reader_timings` beside `measure_refresh_timings`, `#[ignore]`), `docs/manual/src/concepts/artifact-cutover.md`.

- [ ] **Step 1: Extend the measurement** for every limit of E4b2-R14. The fixture: a clone of the branch tip on `/dev/shm` carrying the ignore line, a document with 50 event sections and one with a verdict chain, and an umbrella of three clones in a constructed `workspace.toml`. Run `CODESCOUT_MEASURE_REPO=<clone> scripts/with-slot.sh cargo test --release --lib measure_reader_timings -- --ignored --nocapture`, printing each number beside its limit and the count of cold clones that fit before the answer turns partial.
- [ ] **Step 2: Run it** and record every number in the report. A miss stops the plan.
- [ ] **Step 3: Gate** on the untouched tree: `CODESCOUT_GATE_TMPFS_BASE=/dev/shm ./scripts/gate.sh` → FMT, CLIPPY, LEAN, DEFAULT and Python 0.
- [ ] **Step 4: Manual.** `artifact-cutover.md` names which tools read the derived index at which scopes, that a wider scope reads the old catalog until every member is cut over, the partial-answer hints, that the events shown are the sections of the files (what R4 lists is not shown), **the order of the cutover steps: commit the exported events (`cutover export`) before committing the `.gitignore` line, because the line alone switches `event_list` and `get` to the sections (E4b2-R5)**, that `state_at` reads the file at the commit, and that `codescout doc …` (the CLI) stays on the old catalog until E4c.
- [ ] **Step 5: Commit** `test(identity): reader timings and the cutover manual for E4b-2 (E4b-2 Task 12)`.

## After the last task (controller)

Whole-branch review (Opus), one fix wave, scoped re-review (SDD skill). Landing at the operator's word: merge `experiments` into the branch (it moves while a plan runs: gate the merged commit, not an earlier one), gate that exact commit, `git fetch . <sha>:integration/identity-e4-e8-20261117`, `scripts/worktree-remove.sh`, `git branch -D` after `merge-base --is-ancestor`. State doc `docs/research/2026-11-18-artifact-identity-plan-e4b2-execution-state.md`, memory `artifact-identity-state`, the session log.

## Open for the operator

- **E4b2-R5 (needs a decision):** on the derived path events are the sections of the files. A repository that carries the ignore line but has not run the cutover's events step (this one) shows no events in `event_list` and `get`. The plan moves `get` with `event_list` so a session sees one store. The alternative is a per-checkout marker that the events step has run, separate from the opt-in line.
- **E4b2-R1:** `status` out and `context` in its own plan E4b-3. Say if `context` belongs here.
- **E4b2-R9:** an umbrella reads the old catalog until every member repository is cut over, and its members come from `workspace.toml` (what the old filter uses), not from the spec's name scan. Say if the name scan must come first.
- **E4b2-R6:** `state_at` does not follow a rename.
