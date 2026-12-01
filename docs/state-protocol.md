# State Protocol — Cross-Component Filesystem Contract

**Status:** open · **Owners:** codescout, codescout-companion, buddy · **Version:** 1 · **Tracker:** I-18

This document is the contract between the three cooperating components that share project
and user state through the filesystem:

- **codescout** — MCP server (Rust). Primary writer of `.codescout/`.
- **codescout-companion** — Claude Code plugin (bash hooks). Reader of `.codescout/`,
  writer of `cc_session_id`.
- **buddy** — Claude Code plugin (bash + Python). Owner of `.buddy/` and `~/.claude/buddy/`.

The components do not share a compiler. Schema changes that look local are interfaces
across plugin boundaries. **Every entry in this document is part of a public contract.**
Breaking changes require coordinated releases across the affected components.

## Why this document exists

Filesystem-as-IPC is the strongest form of coupling on this project: implicit, untyped,
runtime-only, distributed across processes that do not share a compiler. Without an
explicit contract, schema changes break silently across plugin boundaries — at runtime,
in production, with no diagnostic. This document names every shared path, its writer,
its readers, its schema, and its compatibility expectations.

It is also the prerequisite for safely retiring the `.code-explorer` / `.codescout`
backwards-compat fallbacks (tracker item [[test-escape-hardening:I-10]]): we cannot delete a path until every
reader is documented and migrated.

## Compatibility rules

1. **Adding a new path or new field to an existing record is a minor change.** Readers
   ignore unknown fields. Writers may emit it without coordinated release.
2. **Renaming or removing a path or field is a breaking change.** Requires:
   - Updated entry in this document with a deprecation note and end-of-support version.
   - One release supporting both old and new (writers emit both, readers accept both).
   - Subsequent release removes the old.
3. **Changing the value type of an existing field is a breaking change.** Same protocol
   as renaming.
4. **The schema version of an artifact** (where one is defined, e.g. `.buddy/<sid>/state.json::version`)
   bumps with every breaking change. Readers reject unknown future versions and warn —
   they do not silently misinterpret.
5. **Plugins that read a path they do not own must tolerate absence.** Returning to a
   sane default is preferable to crashing; warning is preferable to silent fallthrough.

## `.codescout/` — per-project, codescout-managed

<!-- audit-doc-refs:ignore — this document is a contract across three repos
     (codescout, codescout-companion, buddy) and describes runtime state. Its paths
     are deliberately not all resolvable from this checkout. -->

Primary writer: codescout server. Resides at `<project_root>/.codescout/`.

| Path | Writer | Readers | Purpose / Schema |
|---|---|---|---|
| `project.toml` | codescout `onboarding` tool, codescout config writes | codescout server (config load), companion `detect-tools.sh` (gates onboarding-prompt injection) | TOML config: `[project]` (name, languages), `[lsp.<lang>]` (mux toggle), `[security]` (shell_command_mode, indexing_enabled). Schema versioned implicitly by codescout MSRV; field additions are minor. |
| `system-prompt.md` | codescout `onboarding` tool (regenerated when `ONBOARDING_VERSION` bumps) | companion `session-start.mjs` (injects into Claude Code session) | Markdown. Free-form. Generated from `src/prompts/onboarding_prompt.md` + `builders.rs::build_system_prompt_draft`. Companion treats as opaque. |
| `memories/<topic>.md` | codescout `memory(action="write")` | codescout `memory(action="read"|"list")`, companion `session-start.mjs` (lists names only — content not parsed) | Markdown with optional frontmatter for anchors. Topic path = filename. |
| `private-memories/<topic>.md` | codescout `memory(action="write", private=true)` | codescout only | Same as memories/, but auto-gitignored. Companion does not list. |
| `anchors/<topic>.toml` | codescout memory anchor system | codescout staleness check | TOML sidecars for memory↔source-file anchors. Internal to codescout. |
| `embeddings.db` (legacy) | codescout legacy index | codescout legacy retrieval, companion `session-start.mjs` (queries `meta.last_indexed_commit` and `drift_report` view) | sqlite-vec virtual tables. **Being removed** — see `docs/trackers/2026-05-07-legacy-retrieval-removal.md` (L-01..L-15). Companion's drift query depends on `meta` table and `drift_report` view; when the legacy index goes, companion drift detection must move to the new stack or be removed. |
| `embeddings/project.db` | codescout `sync_project` binary, retrieval stack writers | codescout `semantic_search` | sqlite-format Qdrant per-project store (post-Phase 6). |
| `index-state.json` | codescout `sync_project` / `sync_worktree` completion, both via `index_state::write_index_state_with_dirty` — only `sync_worktree` (`src/retrieval/sync.rs`) ever populates `dirty_paths`; `sync_project` preserves whatever it finds but never adds to it | codescout `index(action="status")` (`git_sync` envelope); **companion** `session-start.mjs` (reads `last_indexed_commit` today) | JSON `{ last_indexed_commit, last_indexed_at (RFC3339), schema_version, dirty_paths }` (v2 — see the schema section below). `last_indexed_commit` = full git HEAD oid at sync time (`""` for non-git roots). Qdrant-era replacement for the legacy `meta.last_indexed_commit` reindex trigger — lets an out-of-process consumer detect external HEAD moves (checkout/pull/HEAD change) via a single file read, no internal-DB access. |
| `embeddings/lib/<name>.db` | codescout library indexing | codescout library-scoped search | Per-registered-library embeddings. |
| `libraries.json` | codescout `library(action="register")` | codescout library scope resolution | JSON array of registered libraries with paths and versions. |
| `cc_session_id` | **companion** `session-start.mjs` | codescout `usage` tracking | Plain-text Claude Code session UUID. **Cross-plugin write into a codescout-owned directory** — only companion writes here. Codescout reads it during usage.db correlation. |
| `tantivy/` (legacy) | codescout legacy keyword index | codescout legacy retrieval | **Being removed** with `embeddings.db`. |

### `.codescout/embeddings.db` schema (companion's read surface)

The companion reads two read-only surfaces of this database:

- `meta` table, key `last_indexed_commit` → string. Compared against `git rev-parse HEAD`
  to decide whether to trigger background reindex.
- `drift_report` view, columns: `file_path`, `max_drift`. Filtered by `max_drift > 0.1`
  to surface session-start drift warnings.

Both surfaces are **stable until [[2026-05-13-memory-port-to-qdrant-design:L-01]] ships and the legacy index is removed.** The
**reindex trigger** has now been ported to `.codescout/index-state.json` (see the next
section); the **drift-report** surface is still pending (port to per-chunk drift, or
remove from the companion).

### `.codescout/index-state.json` schema (freshness signal — supersedes the `embeddings.db` `meta` read)

Written by codescout on every successful `sync_project` or `sync_worktree` completion,
always through `index_state::write_index_state_with_dirty`
(`src/retrieval/index_state.rs`) — the plain `write_index_state` wrapper delegates to it
with an empty dirty list and has no production caller (tests only). `sync_worktree`
(`src/retrieval/sync.rs`) is the only writer that ever populates `dirty_paths`;
`sync_project` reads back and preserves whatever dirty set already exists but never adds
to it. Qdrant-era replacement for the now-frozen legacy `meta.last_indexed_commit`.

```json
{
  "last_indexed_commit": "<full git HEAD oid; empty string when the project root is not a git repo>",
  "last_indexed_at": "<RFC3339 timestamp>",
  "schema_version": 2,
  "dirty_paths": ["<forward-slashed, project-relative path>", "..."]
}
```

- **Reindex trigger (consumer):** compare `last_indexed_commit` to `git rev-parse HEAD`.
  Behind ⇒ trigger a background `codescout index`. A single file read — no internal-DB
  access, no process spawn.
- **codescout `index(action="status")`** reads the same file and emits a
  `git_sync: { status, behind_commits, last_indexed_commit, head_commit }` envelope
  (`index_state::git_sync_status`); `behind_commits` is computed via
  `git2::graph_ahead_behind`.
- **Indeterminate freshness** (no sidecar, non-git root, recorded commit unresolvable) ⇒
  `git_sync` is omitted rather than reported as up-to-date.
- `dirty_paths` (added in schema v2): project-relative paths this checkout's index
  must NOT inherit from main's index — non-empty only for a worktree delta sync.
  Forward-slashed, project-relative, identical in form to the `file_path` field on
  an indexed chunk's payload (`src/retrieval/sync.rs::to_forward_slash`). A sidecar
  written before this field existed has no `dirty_paths` key; readers treat an
  absent key as an empty list (`#[serde(default)]` on the Rust struct), so a v1
  sidecar keeps parsing rather than being read as "never indexed".
- `schema_version` is **informational only** — no consumer compares it today. It
  records the on-disk shape a sidecar was written under, but every known reader
  (codescout's own `git_sync_status`, the companion session-start hook) reads
  specific named fields directly and ignores unrecognised ones; none branches on
  this value. If version-gated degradation is ever implemented, update this line
  to describe the actual mechanism rather than the aspiration.

> Covers *external* changes (checkout / pull / HEAD move) only. Edits made *through*
> codescout's own write tools mark files in an in-memory dirty set. For a project that
> already has this sidecar, a background sync takes that set after 5 s without a write
> (`docs/manual/src/concepts/auto-reindex-on-edit.md`).
## `.buddy/` — per-project, buddy-managed

Resides at `<project_root>/.buddy/`. Buddy is sole writer; nothing else writes here.

| Path | Writer | Readers | Purpose / Schema |
|---|---|---|---|
| `<sid>/state.json` | buddy hooks (`session-start`, `post-tool-use`, `user-prompt-submit`) | buddy statusline, `/buddy:*` slash commands | JSON `{version: 1, signals: {context_pct, last_edit_ts, last_commit_ts, session_start_ts, prompt_count, tool_call_count, last_test_result, recent_errors, idle_ts}, derived_mood, suggested_specialist, last_mood_transition_ts}`. **Schema versioned via top-level `version`.** Atomic writes via `mkstemp + os.replace` (iron rule). |
| `<sid>/narrative.jsonl` | buddy `post-tool-use.sh::accumulate_narrative` | buddy judge worker | JSONL, one entry per tool call: `{timestamp, type, text, ...optional fields}`. **Append-only, currently unbounded** — capping is tracker item I-03. |
| `<sid>/verdicts.json` | buddy plan-judge worker | buddy `pre-tool-use.sh`, statusline | JSON judge findings: `{verdict, severity, evidence, correction, affected_files}`. Refreshed every N tool calls. |
| `<sid>/cs_verdicts.json` | buddy cs-judge worker | buddy statusline (badge), `/buddy:check` | JSON, codescout-specific judge findings. Same shape as `verdicts.json`. |
| `<sid>/active_plan.json` | `/buddy:summon`, plan-detection logic | buddy hooks, judge | JSON: active plan metadata for judge prompt assembly. |
| `.current_session_id` | buddy `run.mjs session-start` | slash commands (`resolve_session_id_for_command`) | Plain-text current session UUID. Resolved with PPID fallback. |
| `by-ppid/<PPID>/session_id` | buddy `run.mjs session-start` | slash commands (PPID-resolved fallback) | Plain-text session UUID indexed by parent PID. GC'd when stored `started_at` doesn't match `ps -o lstart`. |
| `by-ppid/<PPID>/started_at` | buddy `run.mjs session-start` | session-start GC | Plain-text process start time (output of `ps -o lstart`). |
| `memory/INDEX.md` | buddy memory protocol | buddy memory dedup, future-summon load | Markdown index per memory protocol. Sole catalog of project memories. |
| `memory/<specialist>/<slug>.md` | buddy `/buddy:remember`, autonomous mid-turn writes | buddy summon (loads when specialist is summoned) | Markdown with frontmatter `{specialist, scope: project, slug, created, updated, tags}`. Body contains lesson + reasoning. |
| `memory/common/<slug>.md` | same | loaded for every summoned specialist | Same shape as per-specialist; stored under `common/` for cross-buddy lessons. |

**No cross-component reads of `.buddy/`.** Buddy is fully encapsulated within its own
namespace. Codescout-companion does not touch this directory.

## `~/.claude/buddy/` — global, buddy-managed (mirrored to `~/.claude-sdd/buddy/`)

<!-- audit-doc-refs:ignore — buddy-owned paths; buddy is a sibling repo. -->

| Path | Writer | Readers | Purpose / Schema |
|---|---|---|---|
| `identity.json` | buddy statusline (`bones.py::roll_form`) | buddy statusline | JSON `{user_id, form, label, eyes_for_mood}`. Form binding deterministic via FNV-1a + mulberry32 from user-id. |
| `memory/INDEX.md` | buddy memory protocol | buddy memory dedup, future-summon load | Same shape as project INDEX. |
| `memory/<specialist>/<slug>.md` | buddy `/buddy:remember --global`, autonomous writes | buddy summon | Same shape as project memories; mirrored to `~/.claude-sdd/buddy/memory/<specialist>/<slug>.md` if multi-instance configured (`buddy/data/instances.json`). |
| `memory/common/<slug>.md` | same | loaded for every summoned specialist | Same. |
| ~~`state.json`~~ | (deprecated) | — | **Removed.** `run.mjs session-start` performs one-shot deletion if found. Was per-user state before per-session refactor. |

**Mirror discipline:** Global writes call `mirror_global_write()` from `scripts/memory.py`.
INDEX regeneration on the mirror is lazy — performed when the mirror instance next summons
a specialist.

## Cross-component touch surface (the seam)

The only paths written by one component and read by another are:

| Path | Writer → Reader | Frequency | Failure mode if contract drifts |
|---|---|---|---|
| `.codescout/cc_session_id` | companion → codescout | Once per Claude Code session start | codescout `usage` tool fails to correlate sessions; stats are noisy but not broken. |
| `.codescout/system-prompt.md` | codescout → companion | Once per onboarding (rare) + read on every session start | If codescout changes the format from markdown to something else, companion injects garbage into Claude Code. **Treat content as opaque — only existence is the contract.** |
| `.codescout/memories/*.md` | codescout → companion | Listed on every session start | Companion reads filenames only. Filename rename: companion still works (lists whatever is there). Path layout change (e.g. moving to `memories/v2/`): companion stops listing → minor regression on session-start memory hint. |
| `.codescout/embeddings.db` | codescout → companion | Read on every session start | Schema break: companion's drift/reindex hooks fail silently. Currently mitigated by `2>/dev/null`; the user sees no warning. **If `meta.last_indexed_commit` or `drift_report` are renamed without coordination, companion drift warnings disappear.** |
| `.codescout/project.toml` | codescout → companion | Read on every session start | Companion string-matches `drift_detection_enabled = true` (`hooks/session-start.mjs`). codescout **retired that key on 2026-08-15**, so the match now always fails and companion's drift block is skipped — the wanted outcome, since it queried the retired sqlite `drift_report` table. This row previously said removal would make companion "behave as if drift detection is on (default-true assumption)"; that was backwards. The match is fail-closed, and reading the hook is what settled it. |

Everything else is single-owner and not part of the cross-component contract.

## Versioning protocol — concrete steps for a breaking change

When a schema change is unavoidable:

1. **Bump the schema version.** For artifacts with explicit `version` (currently
   `.buddy/<sid>/state.json` only), increment. For artifacts without explicit version
   (everything else), the *change date* in this document serves.
2. **Update this document first.** Add a "Deprecated since v<X>" note on the old shape;
   add the new shape; specify the dual-write window.
3. **Writer changes go first.** New writer emits both old and new fields. Old readers
   continue to work.
4. **Reader changes follow.** New reader prefers new shape, falls back to old. Releases
   between writer and reader updates can ship in either order.
5. **Old shape removal is the last release.** Document the end-of-support version. Search
   the repo for old-shape references and confirm none remain in supported releases.
6. **Add or extend an integration test** in the affected component(s) that round-trips
   read→write→read across the version boundary.

## Integration test discipline

<!-- audit-doc-refs:ignore — the test files named here live in the buddy and
     codescout-companion repos (Python and bash), which is why a Rust checkout
     cannot resolve them. -->

Each component should carry a `state_contract` test that round-trips its read+write
surface against fixtures matching this document:

- **codescout** — `tests/state_contract.rs` (proposed): assert `.codescout/project.toml`
  parses with all documented fields; `cc_session_id` is read as plain text; legacy
  `embeddings.db::meta::last_indexed_commit` query syntax stays valid.
- **codescout-companion** — `tests/state_contract.sh` (proposed): mock a `.codescout/`
  directory with documented files; run hooks; assert no errors and expected stdout.
- **buddy** — already has `tests/test_hook_helpers.py`, `tests/test_state.py`,
  `tests/test_data_catalogs.py`. Extend with explicit cross-version state.json roundtrip
  per the rule above.

Tests catch contract drift at CI time rather than at user-visible runtime.

## Backwards-compat fossils — explicit cleanup target

These exist today and **must be retired** as part of tracker item [[test-escape-hardening:I-10]]. They are listed
here so [[test-escape-hardening:I-10]] has an authoritative checklist:

- `.code-explorer/` directory (legacy of `.codescout/` rename)
- `~/.claude/buddy/state.json` (legacy global state — `run.mjs session-start` deletes on first run)
- Routing config name fallbacks: `codescout-companion.json` (canonical) →
  `codescout-routing.json` → `code-explorer-routing.json` (legacy)
- Hard-coded `embeddings.db` schema reads (companion drift detection) — moves to new
  stack as legacy retrieval is removed.

When [[test-escape-hardening:I-10]] lands, each of these is removed in `codescout-companion` v2.0; this document
is updated to drop the fossil entries; and a one-time migration warning is printed if
the legacy path is detected.

### Not part of I-10 — `<project>/.codescout/guide_hints/`

<!-- audit-doc-refs:ignore — this section documents a directory whose whole point is that
     it should NOT exist. Every `.codescout/guide_hints/` ref under this heading is
     dangling by construction once the cleanup below has been run, which is the section
     being accurate rather than drift — the same rationale as CHANGELOG's `### Removed`
     marker. Scope is this subsection only. -->

Orphaned data, not a fallback. The per-session guide-hint ledger used to live here; as of
`17119957` it is written to `<per-user-state>/codescout/guide_hints/` instead
(`per_user_state_dir()`, i.e. `$XDG_STATE_HOME` or `~/.local/state`).

**Nothing reads the old location.** The only production resolver is `src/server.rs:290`,
whose `or_else` fallback names `per_user_state_dir()` and has no in-project branch at all;
when that returns `None` the ledger is ephemeral rather than project-backed.
`GuideLedger::load` has exactly one production caller. The `LedgerFile::Legacy` arm in
`src/tools/guide_ledger.rs` handles the legacy **shape** — a bare `Vec<String>` with no
per-topic stamps — not the legacy **location**, and its own doc comment says those files
"are abandoned, not migrated".

Two consequences worth stating, because neither is visible from the code that moved:

- The 35-day GC (`gc()`) only walks the directory it is handed, which is now the per-user
  one. **Nothing will ever clean the old directories up.**
- This is per-repo residue: *every* project that ran codescout before `17119957` has one,
  each holding one JSON file per session ever opened there.

**Whether it is gitignored is per-repo, and you must check before deleting.** codescout
gitignores `.codescout/`; not every project does. Measured 2026-08-18 across 13 checkouts
on one machine: 12 untracked, and **one — `mirela/backend-kotlin` — had 75 of these files
committed**, so a blanket `rm -rf` sweep deleted tracked content there. It was fully
recoverable (`git checkout -- .codescout/guide_hints`, all 75 restored from HEAD), but
only because git had them; in a repo that tracks them, this is a real deletion.

This paragraph exists because an earlier revision of this very section asserted the
directory was gitignored, generalising from codescout to every project without checking
one — and the sweep that followed was the first test of the claim.

Unreachable-by-code and untracked-by-git are independent properties. The first is
established above and holds everywhere; the second must be established per repo:

```
# check FIRST — non-empty output means these files are committed here
git -C <project_root> ls-files .codescout/guide_hints/

# only then
rm -rf <project_root>/.codescout/guide_hints/

# and confirm nothing tracked went with it
git -C <project_root> status --porcelain | grep guide_hints
```

Recorded here rather than filed as a bug: the data is unreachable by any code path, so
there is no correctness impact and nothing to regress. In a repo that *tracks* it, the
better fix is `.gitignore` plus `git rm --cached` — the per-session cache should not have
been in history in the first place, and after `17119957` it is permanently orphaned there.

## Known gaps in the contract (open work)

- The `.buddy/<sid>/narrative.jsonl` schema is implicit — every JSONL entry contains
  whatever `accumulate_narrative` chose to write. Tracker I-03 (rotation) is a good
  occasion to also pin a stable schema with required vs optional fields.
- Buddy memory frontmatter schema is documented in `buddy/data/memory-protocol.md` but
  not formally validated. A `python3 -m scripts.validate_memory_frontmatter` pass would
  catch malformed frontmatter at write time.
- `.codescout/project.toml` field set is documented in the codescout config module but
  not duplicated here field-by-field. If this document grows divergent from
  `src/config/project.rs`, prefer the Rust definition; treat this section as a guide.

## Maintenance

This document is a living artifact. Append entries when new shared paths are introduced;
amend when shapes change; mark deprecations explicitly. The discipline mirrors the other
trackers in `docs/trackers/`: any session that touches a shared path must verify this
document is still correct before completing the change.
