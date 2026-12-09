# Friction Measurement — instruments, measured rates, and what not to re-derive

Established 2026-08-19/20 by a five-agent reconnaissance into "how do we measure agent
friction". Read this **before** measuring anything about tool-call friction — three of the
instruments involved were found to be wrong, and two of them are still wrong.

## READ THIS FIRST — frequency is not friction, and the project has said so three times

**Before ranking `err_family` by count and reporting the top family as a friction problem,
read `2026-08-15-tool-usage-investigation:TU-7`.** It exists to stop exactly that:

> *"Ranking error families by count puts `il3_pipe_to_trimmer` (262) near the top. It is
> **healthy**... So frequency is not the signal — recovery is."* — TU-7, 2026-08-15, whose
> augmentation prompt adds that it was *"recorded specifically so it is not re-litigated by
> someone ranking error families by count."*

Sequence, because it is the cautionary tale: TU-7 records it (2026-08-15) → the Iron-Law
Gate Firing Audit replicates it, 96%/3%, and repeats the warning (2026-08-16) →
`tool-usage-patterns:T-25` ranks by count anyway and calls IL-3 "the single largest friction
family in the corpus" (2026-08-19) → a five-agent pass re-derives TU-7 from scratch at ~150k
tokens (2026-08-20). **A well-written negative result with an explicit do-not-re-litigate
note did not survive four days.** The decay was a stale *warning*, not a stale fact, which no
freshness check flags. Live datapoint for `capability-proposals:CAP-7`.

## Instrument health — check before trusting a number

| Instrument | State | Consequence |
|---|---|---|
| `usage.db` `cc_session_id` | **FIXED 2026-08-20; the HISTORICAL CORPUS is still affected** (re-verified 2026-08-31) | The mechanism is repaired: `call_tool_inner` now reads the rendezvous's current id per call and falls back to the construction-time snapshot only when the rendezvous has none. Bug archived `status: fixed` — `docs/issues/archive/2026-08-20-telemetry-session-id-frozen-while-the-ledger-re-keys-per-call.md`; pinned by `a_tool_call_after_a_rendezvous_rekey_writes_the_new_cc_session_id` (`src/server.rs`), which asserts the newly stamped conversation is what lands in `tool_calls`. **But rows written BEFORE the fix keep their frozen label** — the 30.9% (8,980/29,103) measured in mixed pools is not retroactively repaired, so for any window spanning 2026-08-20 still group by `session_id` and disambiguate by `called_at`. Cite by symbol, not line: the memory's old `:115-125` / `:974-977` refs had both drifted by 2026-08-31. **Re-verified 2026-11-12**: `dispatch_tool_call` (`src/server.rs`) polls the rendezvous once per call, and the id it records is the request-asserted conversation, else the native root, else `serving_session` (the rendezvous id), else the construction-time `cc_session_id` (`recorded_session`, passed into `UsageRecorder::new`). **Trap:** for a stamped subagent call the asserted principal is the composite `<session_id>/<agent_id>`, so `cc_session_id` can hold that composite rather than the bare session id (the comment at `asserted_agent` in `call_tool_inner` says this conflation is real and filed separately) — group a mixed pool by the part before `/`, or use the `agent_id` column |
| `usage.db` subagent attribution | **FIXED 2026-09-20 going forward; the HISTORICAL CORPUS is still a blend** (re-verified 2026-10-19) | `tool_calls` now has `agent_id` and `started_at` columns (migration in `src/usage/db.rs`, bug `docs/issues/archive/2026-09-20-usage-db-records-session-id-but-never-agent-id.md`, `status: fixed`; decision in `docs/boxes/knowledge/adr/2026-11-23-a-subagent-is-a-principal-its-identity-is-the-session-id.md`: a principal is `(session_id, agent_id)`). **NULL `agent_id` is ambiguous** — disambiguate by `started_at`: `started_at IS NULL` = recorded before the migration (agent unknown, 72.7% of calls / 68.3% of errors measured on the old corpus came from subagents filed under the parent), `agent_id IS NULL AND started_at IS NOT NULL` = the session's own parent (stamped client) or an unstamped client (unknown). Do not backfill `started_at` for old rows. Rows before the migration remain a parent/subagent blend |
| `usage.db` `friction_target` | **LARGELY FIXED; one exclusion is now a DECISION** (re-verified 2026-08-31, code shape re-verified 2026-09-08) | `extract_friction_target` (`src/usage/mod.rs`) now reads **8** keys — `name_path`, `symbol`, `name`, `query`, `path`, `file_path`, `rel_path`, `pattern` — so the `file_path` gap is closed and `rel_path` (never named in the old row) is covered too. **`command` is deliberately absent**, documented at the function as *"a decision rather than an oversight"* with its own pinned test `extract_friction_target_ignores_shell_commands`: a shell command is not a symbol or a path, and `cwd` is where a call ran, not what it addressed. So `run_command` errors are still target-less **by design** — 438 rows, the largest such population — and the remedy if a consumer needs it is a new column, not widening this one. `id`/`topic` remain absent. The `is_friction` gate still holds, so a non-overflowed success still never carries a target |
| `cc.py` cost/token output | **FIXED 2026-08-20** (`llm-proxy:38d80eb`, patch-id `03643e99d03f76f6ee32d5632a40521b47b80d0d`) | Summed `message.usage` per JSONL line; one completion is 2-3 lines each carrying an identical usage dict. Was **2.1-2.6x inflated**. Now deduped by `message.id`, and `cmd_stats` prints the fan-out. **Figures published BEFORE this fix are still wrong and cannot be scaled** — the factor varies per session (2.55x, 2.26x measured), so recompute from the transcript |
| `cc.py` profile discovery | **FIXED 2026-08-27** (`llm-proxy:docs/issues/2026-07-10-ccpy-config-dir-hardcoded-and-path-encoding.md`) | Was: `PROJECTS_DIR` hardcoded to `~/.claude`, silently blind to `~/.claude-sdd` / `~/.claude-kat`. Now `CLAUDE_DIR = Path(os.environ.get("CLAUDE_CONFIG_DIR") or (Path.home() / ".claude"))`, with `test_claude_dir_respects_config_dir_env_var`. The same commit fixed a second defect the BROKEN row never mentioned: `path_to_project_key` mapped only `/`→`-`, but CC also maps `.`→`-`, so any `.worktrees/` project missed. **The `~/.claude`-vs-`CLAUDE_CONFIG_DIR` defect is a RECURRING CLASS, not a one-off** — a second live instance was found 2026-08-27 in `prompt-engineering:tests/prompt_tdd/test_integration.py` (mock plants at hardcoded `~/.claude`, adapter reads `CLAUDE_CONFIG_DIR`), filed at `prompt-engineering:docs/issues/2026-08-27-integration-test-plants-transcript-in-the-wrong-claude-home.md`. Before writing anything that resolves a CC profile path, grep for `~/.claude` and check it honours the env var; the one-line fix above is the proven shape |
| `usage.db` `input_json`/`output_json` | **`input_json` GOOD since 2026-11-05; `output_json` ABOUT HALF EMPTY** (measured 2026-11-11) | `input_json` is recorded on every call (operator decision 2026-11-02, bug `20d94ebc7deec094`; 0 empty rows since 2026-11-05). `output_json` is recorded only when the server runs with `--debug` (`UsageRecorder::write_content`): 21,485 of 41,997 rows (51%) of the last 5 days had none, all without an `agent_id`; the running servers without the flag were started by Codex, while the `sdd`, `kat` and `stef` Claude profiles pass it. A server built from `8b9e1c7f2` / `f453c1013` onward also writes `output_bytes`, `command_exit`, `command_timed_out` and `client_name` on every row, with or without `--debug`; NULL means not recorded, never passed; rows of older builds keep NULL and nothing is backfilled. Evidence and the open gaps: the box `quality/frictions` (`codescout box quality/frictions recent`; FR-3 is the old tracker's name for them, and `docs/trackers/frictions/` no longer exists) |
| `err_family` + backfill | **GOOD** | **69 families** as of 2026-11-12 (counted from `ERR_FAMILIES` in `src/usage/db.rs`; it was 51 on 2026-10-19 and 26 before the taxonomy grew), fingerprint-versioned via `PRAGMA user_version`. Cite by symbol, not line — the old `:225`/`:444-483`/`:485-525` refs had drifted: the const is `ERR_FAMILIES`, the marker is computed by `err_family_fingerprint`/`fingerprint_families`, and the one-time repair is `backfill_legacy_rows`, all in `src/usage/db.rs`. Adding a family re-classifies history on next open |
| Querying `usage.db` at all | **TWO TRAPS, both return a number rather than an error** (2026-08-31) | `called_at` is **UTC**, so a window built from local wall-clock silently selects the wrong hours; and a query containing a host's IP **self-matches**, because that query is itself logged with the IP in its arguments, so the count is never zero. Plus the boundary: `usage.db` records **only MCP calls**, so a task run entirely on native `Bash` audits as zero activity — indistinguishable from a task that did nothing. Detail in memory `catalog-sql-hazards` § *Auditing `usage.db`* |
| CC `toolDenialKind` | **GOOD, unused** | Structural field on `type:"user"` entries; `is_error:true` on 153/153 denials; stable across CC 2.1.233-235. Prefer it to text-grepping denial messages, which overcounts ~4x |

## Measured friction rates — the 2026-08-20 replication of TU-7, with a base rate

Ground truth: 840 matched errors = 74.5% of the 30-day error corpus, transcript-joined by
exact `(tool_name, input_json)` equality. Base friction rate **27.0%** (label = retry of the
same mistake, or ≥3 calls to recover, or no recovery within 25 calls — the pass's own
construct; absolute rates move with the threshold, ordering does not).

- **Iron-Law gates are the healthiest errors AND the highest-volume.** `il2_structural_edit`
  0.16x lift, `il3_shell_on_source` 0.50x, `il1_read_overlaps_symbol` 0.68x,
  `il3_pipe_to_trimmer` 0.71x — all **below** base rate. Median calls-to-recovery corpus-wide
  is **1**. (TU-7 reached the same conclusion on recovery/repeat; this adds the base rate.)
- **`err_family IS NULL` is the high-friction bucket** — 53.2%, **1.97x lift**.
- IL violations concentrate **75-88% in dispatched subagents**, which never receive the
  parent's injected guides. Dispatch-briefing problem (Iron Law 6), not a `source.md` slice
  problem.
- Note TU-7's own contrast still holds and is sharper than volume: `write_scope_denied` had
  the corpus's **highest** immediate-repeat rate (26%) on only 42 hits, versus
  `il3_pipe_to_trimmer` at 3% on 262 — the difference being a message that names a concrete
  corrective action.

## Detector validation — what failed and what replaced it

| Predicate | Precision | Lift | Verdict |
|---|---|---|---|
| fire on every error | 27.0% | 1.00x | baseline |
| `repeat_family` (best variant) | 31.2% | 1.16x | reshaped |
| `target_thrash` (≥3 on one target) | 27.1% | **1.00x** | **dropped** — friction-random |
| `route_around` (different tool succeeds on same target) | 21.5% | **0.79x** | **dropped** — firings are agents correctly obeying the gate |
| ~~`S-A OR S-B`~~ | ~~48.0%~~ | ~~1.78x~~ | **S-B FALSIFIED 2026-08-20 — see below** |

`S-A` = consecutive-error run in one session with no intervening success. `S-B` =
`err_family IS NULL`.

**S-B does not survive measurement against `usage.db` itself.** Re-measured with
`scripts/friction-probe.py` (calibrated against TU-7 first — ratios 0.9 / 0.82 / 0.63,
ordering preserved):

| Predicate (usage.db only, 30-day corpus) | NULL | classified | ratio |
|---|---:|---:|---:|
| immediate repeat (TU-7's discriminator) | **2.8%** (2/71) | ~4-5% avg | NULL is **better** |
| same tool succeeds later | 15.5% | 11.2% | 1.38x |
| `calls_to_recovery` | mean **1.13**, 0% unrecovered | mean 1.0–1.67 | mid-pack |
| *(POV1's transcript-joined label)* | *53.2%* | *27.0%* | *1.97x* |

The NULL bucket is **49% librarian/artifact API-shape errors + 31% one worktree-activate
write gate** — one uncovered *surface*, not a general untaught population. Classifying it is
worth doing for taxonomy reasons; it is not a friction detector. **`S-A` survives**: 84 runs
of length ≥2 over 30 days, 16.0% of errors inside one.

Caveat recorded so the mistake is not repeated: one test run during this refutation was
itself invalid — "recovery = a later success sharing `friction_target`" returns ~99%
friction for *both* arms, because `friction_target` is only populated when `is_friction` is
true, so a success essentially never carries one. The divergence from POV1's label is
therefore **unexplained, not attributed**.

## Before/after comparison — not yet possible, and what it would take

Use `scripts/friction-probe.py --split-at "<UTC>" --clean-only`. On a 2026-08-18 22:30
cutoff: adjusted effect **0.86pp** against **±0.40pp** Poisson noise (**2.15σ**), needing
**~8,071 clean calls per arm** for 80% power against **1,740** available — **4.6× more
data**. Re-run when that closes; do not quote the delta before then.

Three confounds must be handled every time, and a fourth is unhandled:

1. **Workload mix** — across that cutoff `run_command` went 34.8% → 48.9% of calls while
   `symbols`/`edit_code`/`read_file`/`grep` all fell. Per-tool rates span 0.31% (`grep`) to
   6.91% (`edit_code`), so the aggregate moves with no behaviour change. Handled by direct
   standardisation; `mix_coverage` flags an extrapolating adjustment.
2. **Build identity** — `codescout_sha` is per call and builds run *concurrently*, so a time
   split mixes builds and a build split mixes time. `codescout_dirty` went **4% → 22%**;
   `--clean-only` drops those.
3. **Reconnects** — the 24h window held **15 builds across 23 processes**. "After" is not
   one condition; the probe says so on every run.
4. **UNHANDLED — mix confounding is fractal.** `read_markdown` looked 2.4× worse after the
   cutoff with its error *composition* unchanged (`librarian_managed_artifact` 68% before,
   67% after) — the within-tool workload moved. The unit that would fix it is
   (tool × target-kind), which needs `friction_target`, NULL on 96.6% of rows. A third
   independent argument for that bug.

## Signal availability — what lives where

- **`thinking` blocks are empty**: 0 of 4,906 carry text (Opus-5/Sonnet-5 emit an encrypted
  `signature` only; only `claude-sonnet-4-6` emits plaintext). Do not build on them.
- **`is_error` is bimodal**: absent on codescout `RecoverableError`s *by design*
  (`RecoverableError → isError:false`), present on 100% of hook denials. A transcript-level
  error scan cannot see codescout's largest error population — count from `usage.db.outcome`.
- **Narration self-reports work**: first-person error admissions (`I was wrong`, `I blurred`,
  `misread`) 12 hits at 100% precision; self-correction verbs 39 at 100%. Guessed families are
  the weak ones — `actually` 337 hits at ~25%, `wait` fired **once** in 4,180 blocks.
- **User corrections do not text-match**: 67 keyword hits over 154 user entries, **0 genuine**
  (all synthetic wrappers). Only 3 real across 4 large sessions. The agent is the better
  instrument for this class.
- **Transcript joins**: `sessionId` == `cc_session_id` always, but subagents live in
  `projects/<enc>/<sid>/subagents/agent-*.jsonl` (291 files across 3 profiles here) — top-level
  counting undercounts by up to 47%. 3 of 22 sessions have no transcript at all. `2c518eb6`
  exists in two profiles, the shorter copy stale — prefer the longest.
- **`promptId`** is the turn key (0/126 contiguity violations) but is **not resume-stable**;
  `cc_session_id` is the durable one. Compaction summaries and task-notifications mint fresh
  `promptId`s (system-triggered pseudo-turns).
- **Turn/token axes are transcript-only by construction** — codescout sees one
  `call_content()`; `promptId` is never sent to the server and tokens live in the API response.
- **Box verb and `codescout py` runs are rows of `usage.db`** (from 2026-11-21): `call:box`
  (`input_json` `{"key","verb","args"}`) for every box verb run, script verbs included, and
  `call:py` (`{"script","args"}`) for a script run by hand; the `py` a box starts writes none.
  `error_msg` is `exit code N: <reason>`, the reason at most 400 characters (a `NOT DONE` line
  of stdout, else the last three non-empty stderr lines joined with ` | `; a `call:py` row has
  no stdout tail, so the `NOT DONE` rule is for box rows); each argument is cut at 1,000
  characters. Blind spots: no `usage.db` means no row, and an old run has none; a refusal
  printed on stdout with exit 0 is a success row; a failed commit step after a verb that
  exited 0 is `exit code 1: not committed: <what the step said>`; a `check` that reports
  findings (exit 1) is a success row; the family of a row is guessed from the reason text. The
  readers named in the probe entries (`codescout box quality/probes list`) leave `call:` rows out, but `measure_buffer_misuse.py`,
  `measure/join.py` and `probe_entry_read_grain.py` do not.
  Read them with `codescout box frictions recent`; `codescout box quality/probes list` holds the full list.

## Where the work lives

- **Design**: `capability-proposals:CAP-9` — five items, ordered, with a substrate check and
  four open questions. Items 1-2 (attribution fix, `S-A OR S-B`) are prerequisites; 3-5 each
  have an open decision. **Start at the attribution bug, not the detector.**
- **Bugs**: six filed 2026-08-20 in `66654f53` (patch-id
  `8ddbe5e10a9851ec7b7db241e4590b51956a09df`) under `docs/issues/2026-08-20-*`. **As of 2026-10-19
  all six are `status: fixed` and archived** (`docs/issues/archive/2026-08-20-*`) — the `cc.py` cost double-count, fixed cross-repo in
  `llm-proxy:38d80eb`; the `err_family` NULL head, fixed in `4c7608ee`
  (patch-id `ec94d2846dc69de4f1db40928ba995d53ddcbb42`), 69 of 73 now classify with 4
  one-off residue by design; and the `friction_target` alias gap, fixed in `db76f69a`
  (patch-id `bac32905dd0eb7ebb2fc156cb651723cbd2be00a`). That fix added `file_path` and
  `rel_path` only: `command`-addressed calls (438 rows) remain target-less **by decision**,
  and historical rows were **not** backfilled, so any attribution figure computed over rows
  written before `db76f69a` still understates coverage.
- **Tool-usage lessons**: box `codescout/tool-usage-patterns`, entries `t-25` (corrected, with the decay story) and
  `t-26` (grep-vs-structured-telemetry, with false-positive rates), in `docs/boxes/codescout/tool-usage-patterns/`.
- **Prior art that must be read first**: `2026-08-15-tool-usage-investigation:TU-7` and
  `2026-08-16-iron-law-gate-firing-audit`. Both are dated snapshots whose own contracts forbid
  extending them — new evidence opens a new dated document.
- **`pika_observations`** exists in `usage.db` with a full typed schema, created by a buddy plugin
  skill (codescout does not own the DDL). The 30-day retention sweep (`write_record` in
  `src/usage/db.rs`) now spares any `tool_calls` row a `pika_observations` row still points at
  (when the table exists), because `usage.db` never enables `PRAGMA foreign_keys` and its
  `ON DELETE CASCADE` therefore never fires — `docs/issues/archive/2026-08-20-pika-observations-orphaned-by-the-retention-sweep.md`,
  `status: fixed`, pinned by `retention_spares_a_row_referenced_by_a_pika_observation`.

## One claim that did NOT reproduce

An analysis pass reported an uncatalogued error family `"another codescout instance is writing
to this project"` from concurrent subagent dispatch. **Zero rows match it**; a wider
instance/locked/concurrent sweep returns only the IL-3 families. Do not hunt for it. The real
unclassified head was the worktree/activate write block (22 hits); it now has its own family, `worktree_activate_required` in `ERR_FAMILIES` (bug `2026-08-20-largest-unclassified-error-is-the-worktree-activate-write-block.md`, fixed).
