# E8 roadmap: the old catalog is deleted

> **For agentic workers:** this is a roadmap, not a task plan. Each slice gets its own plan, written when the slice starts, from the tree as it then is. Use superpowers:subagent-driven-development per slice plan.

**Goal:** Delete the old catalog (`src/librarian/catalog/`, the machine-wide `catalog.db`), its writers and readers, the shadow diff and the cutover tool, so the derived index and the committed files are the only store.

**Architecture:** Seven slices, each merged on its own and each leaving a green tree. First move the live code out of `catalog/`, then take the live writers and readers off the old catalog, then delete the dead code, and only after the one-time migration delete the tool that performs it.

**Spec:** `docs/superpowers/specs/2026-11-11-repo-relative-artifact-key-design.md`; decisions D9, D11, D12 in `docs/research/2026-11-22-artifact-identity-e6-e8-remeasure.md`; ADR `docs/boxes/knowledge/adr/2026-11-24-the-artifact-identity-series-ends-on-the-derived-index-alone.md`; ADR `docs/boxes/knowledge/adr/2026-11-29-the-catalog-audit-trail-is-deleted-with-the-old-catalog-git.md`; state memo `.codescout/memories/artifact-identity-state.md` (STATE 2026-11-29, E7e-5, holds the E8 list).

**Read first, before any migration step:** `codescout box runtime/context-migration list --kind lesson`. The open lessons of the migration box apply to every export, build and tracker move.

## What the scout and the controller found (2026-11-30)

Measured on `experiments` at `05b0ec800`. "Checked" means the controller read the lines in this session; "scout" means a read-only scout reported it and the controller did not re-read it.

- **The old catalog is not only dead modules.** `src/librarian/catalog/` is about 25,000 lines with 451 tests, and 116 non-test and test files outside `catalog/` and `cutover/` still import it (scout). It also holds `artifact_chunk`, `artifact_vec_v2`, `catalog_audit`, `catalog_meta`, `entry_cite` (scout, from `schema.sql`, `mod.rs`, `audit/mod.rs`).
- **Every write path still opens an old-catalog transaction** (checked, `ctx.catalog.lock()` / `cat.conn` in non-test code): `event_create_derived.rs` (lines 138, 187, 321, 410), `link_derived.rs` (197, 201), `create.rs` (804, 855), `update.rs` (632, 667), `delete.rs` (five sites), `augment.rs` (five sites), `append_entry_derived.rs` (104-106: it resolves an entry citation `slug:local` with `augmentation::resolve_cite_ref(&cat.conn, raw)` and `cite_text::grammar_form_of(&cat.conn, ...)`).
- **The hex-id door reads old rows** (checked): `doc_ref.rs` `read_by_hex` (`artifact::get(&cat, &id)`, then `scope_of`) and `write_target.rs` (the `Input::Hex` arm, same shape). `scope_of` and `Scope` live in `derived/old_catalog.rs` (checked) and reach the door through `derived/diff.rs`.
- **Startup couples three things to the catalog** (checked, `src/librarian/mod.rs` `build_tool_context_with`): it opens `Catalog::open_with_workspace`, loads the global `workspace.toml` in the same call, and builds `derived_vectors` as `Some` only when the old `artifact_store` was built (`artifact_store_present.then(...)`). A Qdrant failure at startup sets the old store to `None` and so disables the derived vectors. `try_build_runtime_with` (`adapter.rs`) returns `None` on any error, which removes `doc`, `librarian` and the box route of `memory`.
- **Several `catalog/` files are not catalog code** (scout, partly re-read): the text grammars `event_text.rs` and `link_text.rs` (imports read: frontmatter, fences, relations only); `rekey.rs` (needs `augmentation::{entry_high_water_key, raw_declared_prefixes}`); `dual_write.rs` and `augmentation.rs` and `cite_text.rs` are each a text half that live code needs plus a database half that dies (`cite_text::grammar_form_of(conn, ...)` is database code; `with_cites`, `cites_line` and `CITES_LABEL` are text). `chunk.rs` holds `build_chunks`, `ChunkRow`, `ChunkGrain`, `embed_input_hash` that `derived/build.rs` uses. `find.rs` holds `ChunkHit` and `K_CAP`. `artifact.rs` holds `ArtifactRow`, which `preview/*` and `get_derived.rs` use.
- **The tracker CLI still imports cutover and shadow-diff code** (scout): `cli/trackers.rs` lines 26-34, `tracker_migration/inventory.rs:22`, `tracker_migration/plan.rs:37`, `cli/trackers/tests.rs:2`. D9 called this E8b; it is not done.
- **Doctor is a hybrid** (scout): five `fix=` modes need the old database; ten row-upkeep checks and five catalog-only checks read it; the catalog-health block reads it.
- **Machine files** (checked by `ls`, not opened): `~/.local/share/librarian/catalog.db` 556,568,576 bytes; `catalog.db.bak-20260831-preintegration` 39,854,080; `catalog.db.bak-20261111-after-identity-plan-a` 529,911,808; `.old-catalog-snapshot-wOiaYa/catalog.db` 542,203,904 (looks like a leaked snapshot, not confirmed); cutover reports; `vector-cache.db` 248,438,784 is not part of the catalog and stays. The repository's `.codescout/librarian.db` is a 0-byte stray.

## Decisions

Operator, 2026-11-30:
- **O1.** The audit trail is deleted (ADR `2026-11-29-the-catalog-audit-trail-is-deleted-with-the-old-catalog-git`). The committed `.codescout/audit/*.jsonl` shards stay in git and are read by nothing.
- **O2.** The migration run starts with a read-only census of every git root that holds rows; the operator then names the repositories to export. Nothing is committed into another repository until the operator says so.
- **O3.** Plan shape: this roadmap, then one plan per slice (the operator did not answer; the controller recommended it and proceeds).

Controller rulings (2026-11-30; cost if wrong in each):
- **R1.** The global `workspace.toml` (`roots`, `umbrellas`, `rules`) keeps loading at startup as it does now; only the catalog open goes. Cost: a broken global file still disables the librarian, as today.
- **R2.** `doctor fix=export_augmentations` stays until the migration run is done, then goes with `cutover`. Cost: one dead fix mode lives until E8-6.
- **R3.** After E8-2, `doctor` reads only checkouts that are served by the derived index; a checkout with no index is named in `served` with its state and no check runs (the rule the umbrella already follows). Cost: a non-member checkout is not reported by `doctor` any more.
- **R4.** The migration can run with any binary that still has `cutover`, so no pinned build is needed before E8-6; E8-5 keeps `cutover` working on a real old database by raw SQL.

## Decision still needed from the operator

- **H1. What happens to a 16-hex artifact id after the catalog goes?** Today `doc(get id=<hex>)`, `src_id` and `dst_id` resolve a hex id through the old row (`read_by_hex`, `write_target.rs`). The 16 hex characters are the first 16 of the SHA-256 of the row's absolute path (scout, from `schema.sql`; the code also computes it in `artifact_id_from_abs`). Options: (a) refuse every hex id in one line that names the key remedy (simplest; no old row to ask; consistent with D11); (b) resolve a hex id by hashing the absolute path of each document of the index (works only for a document at its current path on this machine). Recommended: (a). This decides the hex door only; it does not decide the fate of `scope_of` and `Scope`: `text/entry_section.rs` `ledger_key_note`, a live append path, calls `scope_of`, so both must move out of `derived/old_catalog.rs` before E8-6 whatever H1 says (found in E8-0). H1 is needed before the E8-2 plan.

## Slices

Each slice leaves a green tree, passes the gate once at integration, and merges only on the operator's word. Order is binding except where a note says a slice can move.

| Slice | What it does | Deletes | Waits for |
|---|---|---|---|
| **E8-0** live code leaves `catalog/` | Moves items that live code needs, with no behaviour change: the grammar files, the text halves of `dual_write`, `augmentation` and `cite_text`, `rekey`, the pure half of `chunk`, `ChunkHit` and `K_CAP`, `ArtifactRow` with its builder, the vector backend selector of `artifact_store.rs`. Adds a guard test that fails when a moved item is defined, or re-exported, under `catalog/`. Plan: `2026-11-30-artifact-identity-plan-e8-0-live-code-leaves-the-catalog-module.md`. | nothing | nothing |
| **E8-1** the live writers drop their old row | Removes the old-catalog transaction from `create`, `update`, `delete`, `augment`, `event_create_derived`, `link_derived`, `append_entry_derived`; ports the `slug:local` entry-citation resolution to the derived index; deletes `ensure_old_row`, `refresh_old_row_if_present`, `old_rows_maintained`, `row_upkeep.rs`, `old_row.rs`, the old reindex phase, `indexer.rs`, the `backfill-chunks` CLI, the old artifact vector stores, the `catalog_frontmatter_sync` hook; decouples `derived_vectors` from `artifact_store`. Highest risk: it changes live write paths. | about 15,000 lines | E8-0 |
| **E8-2** the live readers drop the catalog | Removes `get`'s observations, augmentation and commits reads, the `find` `augmented` filter, `tracker_design`'s `list_all_ids` walk, `audit_doc_refs`' old ids, `status`' catalog progress rows, `preview/memory.rs`' observations; applies H1; deletes the five `doctor fix=` modes, the ten row-upkeep checks, the catalog-only checks and the catalog-health block (R2 keeps `export_augmentations`); rewords the `without_a_catalog_row` refusals with the typed `RefusalKind`. | readers, doctor surface | E8-1, H1 |
| **E8-3** the audit trail goes (O1) | Deletes `catalog/audit/`, `tools/audit_log.rs`, the `audit_log` action, doctor's audit block, `tests/audit_shards_cross_machine.rs`; re-measures `TOOL_SURFACE_CHAR_BUDGET`. Can run before E8-2. | about 4,600 lines | E8-1 |
| **E8-4** `ToolContext.catalog` is removed | Adds a fixture seam that builds a context with no catalog, drops the field and the startup open (R1 keeps the workspace load). 542 fixture occurrences, 198 builder sites (scout). Split by directory. | the field, the open | E8-1, E8-2, E8-3 |
| **E8-5** `catalog/` is deleted | Freezes a minimal old-schema fixture and inlines `row_from_sql`, `AugmentationRow`, `AUGMENTATION_COLUMNS` into `cutover/` (R4), then deletes `catalog/` (about 25,000 lines, 451 tests minus the moved ones), `graft.rs`, `migrate_v6.rs`. | `catalog/` | E8-4 |
| **E8-6** the migration source goes | **Done on branch `e8-6` (2026-12-06); not merged into `experiments`.** Plan: `2026-12-06-artifact-identity-plan-e8-6-the-migration-source-goes.md`. Deleted: `cutover/`, `cli/cutover.rs`, `cli/derive_shadow.rs`, `derived/diff.rs`, `derived/old_catalog.rs`, `old_fixture.rs`, the frozen old-schema fixtures, `doctor fix=export_augmentations`, the old-catalog check of `trackers apply`, and the cutover manual page (about 23,200 lines). `code_refs.rs` moved to `src/librarian/` (Ruling A). `DocSource::of_members` stays, because doctor calls it. | the migration tool | the migration run |

## Operator actions that stay outside every slice

- The migration run (O2): the census, the repository list, each export commit into another repository, and the point of no return that `trackers apply` is. I stop and ask before each.
- Removing the machine files that only the old catalog used. Irreversible and outside the repository: I list them and never delete them. Nothing in the server reads them after E8-6. Listed with `ls` on 2026-12-06:
  - `~/.local/share/librarian/catalog.db`, `catalog.db-wal`, `catalog.db-shm`;
  - the two backups `catalog.db.bak-20260831-preintegration` (with its `-wal` and `-shm`) and `catalog.db.bak-20261111-after-identity-plan-a`;
  - the snapshot directories `.old-catalog-snapshot-wOiaYa` and `.old-catalog-snapshot-xlku6c`;
  - the 48 cutover reports `cutover-report-*.json` and `cutover-report-*.md`;
  - any Qdrant collection named `artifact_chunks_*` (not listed here);
  - the 0-byte `.codescout/librarian.db` of the main checkout.

  `~/.local/share/librarian/vector-cache.db` stays: it is the live embedding cache (`src/librarian/vector_cache.rs`).
- The plugin changes from E7e-4 that must land with the release: `claude-plugins` `goal-stop-hook.mjs` and `tracker-hygiene/SKILL.md`; after the release, every MCP server needs `/mcp`.

## Migration census (O2, 2026-12-04, read-only)

Read with `mode=ro` from `~/.local/share/librarian/catalog.db` (557 MB) by a session script that groups rows by the git root of `artifact.abs_path`. The categories are those of the 2026-11-24 census: augmentations, typed events (not `field_patch`, `worktree_fork`, `worktree_merge`), typed links (not `cites`, `worktree_of`), written entry citations (`entry_cite.origin = 'write'`).

- **Totals equal the 2026-11-24 census:** 118 augmentations, 181 typed events, 65 typed links, 13 written citations; 10,703 rows under 65 roots. The newest catalog-only state was written on 2026-11-27, so the old binaries that still hold the file open (22 processes on 2026-12-04, all builds older than E8-4) added none after that; the newest `artifact` row update is 2026-12-01 (rows are rebuilt from files).
- **21 roots hold catalog-only state; 44 hold rows only** (1,175 rows, nothing to export).

| state | aug | ev | lnk | cit | root | `derived.db` |
|--:|--:|--:|--:|--:|---|:-:|
| 122 | 40 | 59 | 10 | 13 | `claude/codescout` | Y |
| 62 | 17 | 24 | 21 | 0 | `mirela/backend-kotlin` | - |
| 38 | 18 | 7 | 13 | 0 | `stefanini/southpole/MRV-poc` | Y |
| 28 | 14 | 2 | 12 | 0 | no git root (see below) | - |
| 24 | 2 | 21 | 1 | 0 | `claude/claude-plugins` | Y |
| 19 | 0 | 14 | 5 | 0 | `personal/6-origins/website` | - |
| 15 | 0 | 15 | 0 | 0 | worktree `~/.codex/worktrees/e511/MRV-poc` | - |
| 13 | 2 | 11 | 0 | 0 | `personal/home/ha` | Y |
| 11 | 0 | 11 | 0 | 0 | worktree `~/.codex/worktrees/51a5/ie-pal-engine` | - |
| 8 | 6 | 2 | 0 | 0 | `stefanini/invest-europe/ie-pal-engine` | - |
| 7 | 6 | 0 | 1 | 0 | `mirela/eduplanner-ui` | Y |
| 7 | 1 | 6 | 0 | 0 | worktree `~/.codex/worktrees/ec87/claude-plugins` | - |
| 6 | 2 | 3 | 1 | 0 | `claude/researcher` | - |
| 6 | 0 | 6 | 0 | 0 | worktree `~/.codex/worktrees/b5be/ie-pal-engine` | - |
| 3 | 2 | 0 | 1 | 0 | `stefanini/invest-europe/lang-pal-engine` | - |
| 2 | 2 | 0 | 0 | 0 | `claude/whatsapp` | - |
| 2 | 2 | 0 | 0 | 0 | worktree `metrics-collector/.worktrees/dp-assess` | - |
| 1 | 1 | 0 | 0 | 0 | `mirela/eduplanner-mobile` | Y |
| 1 | 1 | 0 | 0 | 0 | `mirela/deployment` | - |
| 1 | 1 | 0 | 0 | 0 | `personal/home/garaj` | - |
| 1 | 1 | 0 | 0 | 0 | `claude/pi` | - |

All paths are under `/home/marius/work/` unless they start with `~`. The no-git-root group (grouped by hand, about 29 facts): about 24 in directories that exist but are not git repositories (`mirela/advertising` 14, `personal/home/terasa` 6, `personal/misc/avatar` 3, `~/Documents/PFA` 1), which `cutover` cannot export because it needs a git repository; about 5 in worktrees that no longer exist.

**`cutover plan` on codescout (HEAD `627d67dc0200`, 2026-12-04):** `derived.db` does not mean nothing is left. The plan moves 1 event and rewrites 43 citations into `[[key]]` form in 23 files, among them 16-hex ids such as `bf167b83c0166a24`; the hex-to-key map exists only in the old catalog, so these rewrites are possible only before it goes. Unrecoverable rows are almost all of documents not in HEAD (345 `params_entry`, 34 events, 33 observations, 13 written citations). The one loss on a document still in HEAD: 106 `params_entry` rows of `docs/trackers/legibility-backlog.md` (legibility-scan candidates, 44 KB of params, including closed candidates and their before/after measures), which have no committed home.

**`cutover plan` on 14 more repositories (2026-12-05, all exit 0).** `export` writes three things at once, with no flag to separate them: the catalog-only state, the renames that give a file a valid key, and the citation rewrites. In most repositories the renames and rewrites are the bulk of the change.

| repository | state moved (params entries / shapes / events / links) | renames | citation rewrites | files |
|---|---|--:|--:|--:|
| `mirela/backend-kotlin` | 212 / 16 / 23 / 8 | 47 | 1824 | 352 |
| `stefanini/invest-europe/ie-pal-engine` | 41 / 6 / 2 / 0 | 52 | 693 | 114 |
| `stefanini/southpole/MRV-poc` (has `derived.db`) | 0 / 0 / 0 / 0 | 0 | 231 | 102 |
| `personal/6-origins/website` | 0 / 0 / 14 / 5 | 0 | 276 | 97 |
| `mirela/eduplanner-ui` (has `derived.db`) | 31 / 6 / 0 / 0 | 12 | 280 | 82 |
| `mirela/eduplanner-mobile` (has `derived.db`) | 0 / 1 / 0 / 0 | 21 | 20 | 26 |
| `stefanini/invest-europe/lang-pal-engine` | 4 / 2 / 0 / 0 | 1 | 72 | 22 |
| `personal/home/ha` (has `derived.db`) | 0 / 2 / 1 / 0 | 1 | 95 | 20 |
| `claude/claude-plugins` (has `derived.db`) | 0 / 0 / 0 / 0 | 2 | 25 | 16 |
| `claude/pi` | 0 / 0 / 0 / 0 | 0 | 160 | 14 |
| `claude/whatsapp` | 8 / 1 / 0 / 0 | 1 | 19 | 13 |
| `claude/researcher` | 2 / 1 / 3 / 0 | 1 | 2 | 8 |
| `mirela/deployment` | 0 / 1 / 0 / 0 | 2 | 10 | 8 |
| `personal/home/garaj` | 26 / 1 / 0 / 0 | 0 | 10 | 4 |

Unrecoverable rows that are not of a deleted document: `params_entry` "entry id is not a token" (MRV-poc 93, backend-kotlin 36, claude-plugins 18, ie-pal-engine 9) and `params_other` "params outside the entry collection have no committed home" (1 to 13 per repository). Renames refused for a key collision (MRV-poc 56, backend-kotlin 59, claude-plugins 90, ie-pal-engine 32) lose no state; those documents stay ambiguous to a key until renamed by hand.

**Exported 2026-12-05 (operator's word):** `claude/researcher` (`5b8d73a`), `mirela/deployment` (`397b2ae`), `claude/whatsapp` (`0d9d3a4`), each one commit of exactly the files the export report lists; renames kept content (`cmp` against HEAD). `cutover build` ran in deployment and whatsapp (problems 9 and 22, all `duplicate_key` or `invalid_key` of file names already in HEAD); researcher has no build yet, because its `.gitignore` does not ignore `.codescout/derived.db`. The export rewrites no path in inline code or in a hidden directory, so a rename leaves such text behind (deployment `.claude-plugin/README.md:271` was an untracked link, fixed by hand). Blocked by uncommitted operator work in a file the export writes: `personal/home/garaj` (`docs/trackers/carport-corrections.md`), `stefanini/invest-europe/lang-pal-engine` (`CLAUDE.md`, `eval_results/README.md`). Later the same day the operator said to commit in every repository: researcher `.gitignore` (`6668f5b`, build 44 documents, 0 problems); garaj operator work `03eb57d`, export `c253544`, build 4 documents, 0 problems; lang-pal-engine operator work `3da2d8df`, export `8a0c4366`, build 150 documents, 5 problems (`invalid_key`, `duplicate_key`). **Export gap:** a Markdown link whose text is inline code (``[`docs/issues/_TEMPLATE.md`](docs/issues/_TEMPLATE.md)``) is not rewritten when its target is renamed, so the export leaves it broken in a file it writes; fixed by hand in lang-pal-engine `91c6f2e0`. Check each later export for links to a renamed path.

**Exported 2026-12-05, second wave (operator: "continua"; on the link question: "Commit as is").** Each repository: one commit of the export's files plus the Markdown links its renames broke (a link is fixed only when its target resolved to the renamed file at HEAD), then `cutover build`.

| repository | export commit | links fixed | build |
|---|---|--:|---|
| `claude/pi` | `ef178980` (+ `.gitignore` `c9e33fea`) | 0 | 85 documents, 7 problems |
| `claude/claude-plugins` | `174d8de0` | 0 | 776 documents, 20 problems |
| `mirela/eduplanner-mobile` | `795f156` | 1 | 150 documents, 16 problems |
| `mirela/eduplanner-ui` | `277729fe` | 0 | 324 documents, 20 problems |
| `personal/6-origins/website` | `cc55904` | 0 | 363 documents, 24 problems |
| `stefanini/invest-europe/ie-pal-engine` | `e410509` (ignore line in `.git/info/exclude`, a client repository) | 3 | 389 documents, 26 problems |
| `mirela/backend-kotlin` | `5c33f0cbe` | 2 | 1111 documents, 45 problems |
| `personal/home/ha` | `3d47a76` (operator work first: `4e1142a`) | 0 | 57 documents, 3 problems |

The export turns working Markdown links into `[[key]]`, which a forge does not render as a link (the spec's non-goal): converted links per repository 15 to 174; the operator accepted it. Mentions of an old name in prose or inline code are not rewritten (for example ha `operations/PROMPT_VALIDATION.md`, 7 mentions; backend-kotlin `ktor-server/docs/BUILD_GUIDE.md`, 8). Not exported: `stefanini/southpole/MRV-poc` and `claude/codescout` (live sessions with a running server on 2026-12-05), the five worktrees, and the directories with no git root.

**Third wave, 2026-12-05, after the operator stopped the sessions there:** `stefanini/southpole/MRV-poc` export `d8d571a9` (102 files, no renames, build 1832 documents, 47 problems); `claude/codescout` export `235485c9c` (23 files: 1 `note` event, 43 citation rewrites; another session's uncommitted `severity: high` line committed first as `91f6ed830`; build 4451 documents, 37 problems). Every git repository of the census that holds catalog-only state is now exported. Left for the operator: the five worktrees (about 41 events), the directories with no git root (about 24 facts; operator's ruling 2026-12-06: left as they are, their catalog-only state is accepted as lost), and the uncommitted audit shard rows (committed 2026-12-05 as `e472bd688`: 76,028 rows, append-only).

**Worktrees audited 2026-12-05 (four read-only subagents, key claims re-checked).** dp-assess (metrics-collector) and ec87 (claude-plugins): nothing worth keeping, dropped. 51a5 (ie-pal-engine): its 11 events are in files of `origin/dev`, dropped; the worktree itself still holds 9 unmerged commits and finished uncommitted documents, so it must not be removed without an owner. b5be (ie-pal-engine): the production-promotion note with its UAT caveat was only in the catalog; recovered as an event of `docs/superpowers/specs/2026-11-16-ie-analyst-clarifications-design.md` (`6fb58a7`). e511 (MRV-poc): the main export missed its 15 notes, because the catalog row of `evidence-agent-session-log.md` held only the worktree path; the MRV-poc ledger's `F-66` and `F-67` resolution notes were recovered into that ledger (`d8177b2a`), statuses left open because the `F-66` follow-up `e86eaef4` is not merged. **Lesson:** a session that works in a worktree writes catalog state under the worktree path, and the main checkout's export does not see it.

**ie-pal-engine redone on a current `dev` (operator's word).** The first export `e410509` sat on a local `dev` 108 commits behind `origin/dev`. Saved as branch `backup/pre-cutover-redo-20261205`, removed with `git reset --keep`, the operator's four local commits rebased onto `origin/dev` (one conflict in the operator's uncommitted `ie-analyst-clarifications-session-log.md` resolved by keeping upstream's `mitigated` statuses and the new F-3 row), then exported again: `2142f98`, `.gitignore` `bd78c1a`, build 461 documents. **Lesson:** before an export, check that the branch is not behind its upstream, not only that the tree is clean; at export time MRV-poc had also moved to the branch `fix/approved-draft-guard`, which now carries its export `d8d571a9`.

## Carried from E7e-5 (the E8 list)

`timemachine_full_chain` stays ignored until E8; `catalog_degraded`; `DocSource::of_members` and its `Default`; `ReadResolution` (one variant); `get_table::load_root_and_rel_path` dead refusals; `ReplayedState.seeded_from_current_row` and `status_from_current_row`; `cross_root_cites_edges: None` and `Scope::All` in `DoctorScope::new`; `scope_fallback` (bug `2026-11-29-scope-fallback-is-always-false-in-find-context-workspace`); `without_a_catalog_row` (bug `2026-11-29-without-a-catalog-row-maps-an-unknown-artifact-id-error-that`); the E8 text pass (`bundled/file-provenance.py:533`, `adapter.rs` "the old path (no served)", `derived/diff.rs` comments, `docs/TAXONOMY.md:91`, `artifact-cutover.md` history phrases); the suspect ADR `2026-11-24-the-artifact-identity-series-ends-on-the-derived-index-alone` (its anchor `ROWS_STOPPED_REMEDY` is gone).

Of this list, `timemachine_full_chain`, `ReadResolution`, `load_root_and_rel_path`, `seeded_from_current_row` and `status_from_current_row`, `cross_root_cites_edges` and `scope_fallback` were settled in E8-7; see the next section for each outcome.

## The E8 tail (after E8-6)

E8-6 deleted the migration source. These paths of the E7e-5 list import none of it, so E8-6 left them (Ruling E of the E8-6 plan). E8-7 (plan `docs/superpowers/plans/2026-12-06-artifact-identity-plan-e8-7-the-e8-tail.md`, branch `e8-7`, base `76794ee76`) took them as one slice. Done, one line per item with its outcome and commit:

- `timemachine_full_chain` (`tests/librarian/timemachine_smoke.rs`): deleted in `ff647876c`. Each of its 18 steps was matched to a running test first; two tests were added for what only the parked test pinned, `a_note_without_a_string_text_is_refused_and_writes_nothing` (`note.text required`) and `event_list_kinds_keeps_only_those_kinds_newest_first` (the `kinds` filter), in `ee96dae1c` and `0f3994eff`. Steps 17 and 18 pinned the old dual write, which the derived path does not have; `event_create_derived_tests.rs` pins the refusal of a `superseded_by` event. `a_plain_document_reads_stale_after_its_review_known_wrong` stays: it pins the open bug `2026-11-24-freshness-reads-a-reviewed-event-as-stale-when-the-event-is`.
- `ReadResolution` (one variant, `Checkout`): deleted in `f264f80c6`; `resolve_for_read` returns the `ReadTarget`. The roadmap was wrong about `ReadTarget.old_id`: it is live (`get_derived.rs` and `context_derived.rs` read it) and stays.
- `get_table::load_root_and_rel_path`: kept, `20d2faed0`. The function is live through the nested-checkout narrowing; its later roots (`main_root`, `managed_roots`), the P-R7 arm and the no-root refusal are not reached from `get`, which passes a path below `git_root`, the first root. `derived/scan.rs` skips no directory, so a tracked `.worktrees/x/docs/boxes/b/b/readme.md` is a document of the index, and when `.worktrees/x` has its own `.git` the narrowing in `root_and_rel_path` (`tools/mod.rs`) reads the table from the nested checkout. Its doc comment says so, and the new test `a_readme_below_a_nested_checkout_is_read_from_that_checkout` pins it.
- `ReplayedState.seeded_from_current_row` and the `status_from_current_row` key of the `workspace_state_at` items: deleted in `a56d679e1`, with the test that pinned the key. The key was always false, so an agent-visible response loses one key.
- `cross_root_cites_edges: None` in `DoctorScope::new`: kept, not dead. The roadmap was wrong. `DoctorScope::new` leaves it `None` at `Scope::All` on purpose (`src/librarian/tools/doctor/scope.rs:105-110`), and `doctor.rs` reads it (about lines 846 and 910).
- `scope_fallback` (bug `2026-11-29-scope-fallback-is-always-false-in-find-context-workspace`, closed `fixed`): the five assertions that the key is absent were deleted in `a56d679e1`; no test names it now.
- The comment sweep: comments that told the old catalog's history now state what the code does (`8d146efc5`, `044916569`). `git grep -niE "old catalog|old-catalog|old_catalog" -- 'src/*.rs'` went from 131 hits to 50. The 50 are guard assertions (`src/librarian/writers_boundary_tests.rs`, 23), docs and tests of the hidden ignored flags (`src/cli/trackers.rs` and its tests, 7), guards and strings of `src/prompts/mod.rs` (7), `delete_derived_tests.rs` (9), and a few assertion strings and function names.

Not done in E8-7: `link_scan::diff` and its constant `CITES_REL` have no user in `src/` or `tests/` (a dead module, a code change); the test names and a panic text in `read_gate_tests.rs` and `src/memory/intent/boxes.rs` and the comments of `tests/cli_doc.rs` still tell the old-catalog story. The state memo lists them under NEXT.

E8-8 (plan `docs/superpowers/plans/2026-12-07-artifact-identity-plan-e8-8-the-last-leftovers.md`, branch `e8-8`) did all five: `link_scan::diff` deleted in `8386f3890`, `readme_table` narrowed to `git_root` alone in `298f7a667`, the two test names and the panic text in `cb9a44d7d`, the `tests/cli_doc.rs` comments in `fd53db445`.

## Found while executing E8-0 (2026-11-30)

Carry these into the plan of the slice named in front of each.

- **E8-1:** `ChunkGrain` (`catalog/chunk.rs`) has one non-test user, `indexer.rs:8`, which E8-1 deletes, so it dies there; it is not moved. `derived_vectors.rs` no longer imports `artifact_store`; the decoupling in `librarian/mod.rs` only deletes the `artifact_store` side. The guard `the_vector_backend_selector_is_defined_in_derived_vectors` reads `artifact_store.rs` and panics when E8-1 deletes the file: delete that guard (or its `artifact_store.rs` half) in the same commit.
- **E8-3:** `audit::resolve_actor` is pure environment logic and two live write paths call it (`tools/create_lifecycle.rs`, `tools/update.rs`, for the entry `log` actor). E8-0 moved it to `tools/session_key.rs`, so E8-3 only deletes `catalog/audit/`.
- **E8-5:** `derived/old_catalog.rs` calls `catalog::snapshot_catalog` (`old_catalog.rs:363`) and lives until E8-6, so E8-5 must inline `snapshot_catalog` into `cutover/` with `row_from_sql`, `AugmentationRow` and `AUGMENTATION_COLUMNS`. The guard `moved_items_are_defined_outside_the_catalog_directory` asserts that `catalog/` is not empty and trips when E8-5 deletes `catalog/`: delete the guard file in E8-5.
- **E8-5/E8-6:** `text/` keeps compiling after `catalog/` goes only if `Catalog` and `WriteRootsArm` leave `tools/mod.rs` (E8-4), `read_door::for_catalog` goes, `augmentation_sidecar` sheds its row and `Catalog` functions, and `old_catalog.rs` stops calling `snapshot_catalog`. `text/entry_section.rs` imports `derived::diff::{scope_of, Scope}`; move `scope_of` and `Scope` to a module that survives (for example `text/`) before E8-6.
- **E8-1 (found in the residual triage, 2026-11-30):** `bundled/file-provenance.py` is a live reader of the machine-wide catalog that no slice names (the roadmap lists only a text pass at line 533). `catalog_paths()` (line 136, id to path) and `catalog_live_paths()` (line 159, the rows `key_index` resolves a document key against) open `~/.local/share/librarian/catalog.db` read-only, or the path in `FILE_PROVENANCE_CATALOG`. Both swallow every failure and return empty, so a missing or stale catalog does not crash the script: a `doc` write that names its document by key gets no target and reads as UNKNOWN. That starts at E8-1, not at the operator's file deletion, because from E8-1 no live writer adds a row, so a document created afterwards is never in the key index. Read at the bytes: the two functions, `catalog_targets` (line 488, `_KEY_FIELDS_BY_ACTION` already lists `rekey_prefix`), and the grep of non-Rust files, where `bundled/file-provenance.py` is the only live-code hit (the `claude-plugins` scripts hold none). Not checked: what consumes the attribution, and whether a test pins the key path. The E8-1 plan must give `key_index` a source that needs no database; a candidate is the checkout's tracked markdown files read through `document_key`, which already mirrors `key_of`. A 16-hex id in an old transcript can no longer resolve after the catalog goes, whatever H1 decides; say so in the script's docstring.
- **Plan drift recorded:** the E8-0 plan's "known to stay" list named `SectionRollback`, `restore_section_after_failed_commit` and `another_repository_refusal`; the move rule moved them because moved code calls them.

## Review focus for the whole of E8

- A write that used to leave an old row now leaves none: no verb may fail, hang or lose a file write because the old catalog is absent or locked.
- A repository that never opted in is refused in one line on every read and write; no verb opens a catalog for it.
- The librarian still starts when `catalog.db` does not exist and when it is unreadable.
- No agent-visible text names the catalog, `reindex` "so the catalog reads the file", or `audit_log`.
- Every deleted test names a twin or the contract it pinned, as in E7e-5.
