---
id: 95dc967c407310a8
kind: bug
status: fixed
title: legibility_scan's auto-close cannot distinguish a repaired defect from a removed detector
tags:
- cluster/gate-keyed-on-unobservable-event
closed: 2026-10-16
opened: 2026-09-21
owner: marius
related: []
severity: medium
unverified: 'RESOLVED 2026-10-16. Was: PARTIAL FIX (820a5d8c), cause 3 (a threshold widening closes a marginal row as refactored) not fixed. Cause 3 is fixed at 4be94370. Residual, standing: the live artifact cd886c414f6751b4 still carries the previous render_template wording for the Retired heading until it is re-attached (cosmetic), and rows closed as refactored by a past threshold change cannot be told apart after the fact.'
---

# BUG: legibility_scan's auto-close reports a repair for a removed detector — the close predicate is monotone under detector removal

## Summary

`reconcile` (`src/librarian/tools/legibility_scan/mod.rs:242-312`) closes any prior `open` backlog
row whose key is **absent from the current scan** (`:300`). Absence is the whole predicate. Retiring
a detector makes every one of its candidates absent, so *retire the detector* and *repair every one
of its candidates* produce byte-identical `current` slices — and the rule reports the same success
for both, writing `status: "closed"`, a `closed_at`, and a `before → after` delta.

The tracker's own verdict already records this happening, seven times in one scan
(`docs/trackers/legibility-backlog.md:77`). What makes it a bug rather than a note is that those
seven rows are still in the params collection today and **no field distinguishes them** from the
twelve genuine closes sitting beside them — same `status`, same `defects`, same `closed_at` — while
`render_template.j2` files all nineteen under a heading that reads `### Closed (refactored — before →
after)` with a column headed `defects cleared`.

**Re-verified 2026-09-25 (medium-tier sweep, `experiments` @ `fcd451de`) — still live, and a fourth cause.**
25 closed candidates, 19 of them `name_collision` closed 2026-06-13 — the detector's retirement, not a repair:
`Defect` now has only `OverBudgetBody` and `UnMappableFile` (`src/legibility/mod.rs:15-18`, confirmed by the
coordinator). A genuine close (`LspClient/did_change`) and a detector-removed one (`SensitiveString/fmt`) carry
identical keys and no `closed_reason`; `reconcile`'s close rule (`legibility_scan/mod.rs:298-310`) and the template's
"Closed (refactored …)" / "defects cleared" text are unchanged. Threshold-widening is confirmed structurally
(gate `exceeds_inline_limit`, closing row's `after.budget` = `MAX_INLINE_TOKENS`), not measured. **Not listed here:**
a renamed or deleted symbol also closes as "refactored" with `after = None`, since `measure_target` returns `None`
(`src/legibility/mod.rs:351-367`).

## Symptom (Effect)

Read 2026-09-21 from artifact `cd886c414f6751b4` via
`doc(action="get", id=…, entry_filter={"status": {"eq": "closed"}})`:

```
entry_total: 42        entries matching status == "closed": 25
  1 row  defects = ["over_budget_body", "name_collision"]
  5 rows defects = ["over_budget_body"]
 19 rows defects = ["name_collision"]        <- all nineteen closed_at == "2026-06-13"
```

Of the nineteen `name_collision` rows, **twelve are genuine** trait-impl relocations — the ten
`src/lsp/client.rs::LspClient/*` rows plus `LspManager/notify_file_changed` and
`LspManager/shutdown_all` — and **seven closed because `919dbe5c` deleted the detector**:

```
src/config/sensitive.rs::SensitiveString/fmt
src/config/sensitive.rs::SensitiveString/from
src/lsp/mux/process.rs::read_proc_memory
src/util/fs.rs::RepoPath/from
src/util/path_security.rs::DEFAULT_DENIED_EXACT
tests/fixtures/nav-eval-rust/src/trait_dispatch.rs::Counter/next
tests/fixtures/typescript-library/src/extensions/advanced.ts::BookMetadata
```

That seven-versus-twelve split is **derived by subtraction from prose**, not read off the rows.
Every discriminator a row carries is identical across the two sets:

| field | genuine twelve | detector-removed seven |
|---|---|---|
| `status` | `closed` | `closed` |
| `defects` | `["name_collision"]` | `["name_collision"]` |
| `closed_at` | `2026-06-13` | `2026-06-13` |
| `after` | a body-token measure | a body-token measure |

`after` is written by `crate::legibility::measure_target` (`:303`), which measures body tokens and
lines — a dimension a *collision* defect never concerned — so it is equally meaningless for both
sets and therefore separates neither.

**Can a reader tell them apart today? No — and the render asserts the wrong one.**
`src/librarian/tools/legibility_scan/render_template.j2` emits:

```
### Closed (refactored — before → after)

| key | defects cleared | before → after | closed |
```

and loops `{% for c in candidates if c.status == "closed" %}`. Both kinds render as **refactored**,
with `name_collision` **cleared**. The only discriminator anywhere in the corpus is the hand-written
verdict at `docs/trackers/legibility-backlog.md:77`, which names the genuine set by *description* —
*"the `LspClient` cluster + the two `LspManager` forwarders"* — and leaves the reader to subtract.

**One reading caveat, not part of this defect.** In this checkout the committed body's `### Closed`
table at `docs/trackers/legibility-backlog.md:68-70` is **empty**, and its header reads *"Scanned
2026-08-28 · 47 open"* while this catalog's `scan_meta` reads `last_scan_at: 2026-06-15`,
`n_candidates: 17`. Body and params disagree; the catalog is machine-local and gitignored
(`docs/conventions/cross-machine-catalog-resume.md`). Recorded so that a reader who opens the
markdown, sees no closed rows, and concludes the rows are gone does not draw the wrong conclusion —
the twenty-five rows are in params. Diagnosing that divergence is out of scope here.

## Reproduction

```
doc(action="get", id="cd886c414f6751b4",
    entry_filter={"status": {"eq": "closed"}})
```

then read `$.entries[*].defects`, `$.entries[*].closed_at`, `$.entries[*].key`. Nineteen rows carry
`["name_collision"]` and one `closed_at`. Cross-read `docs/trackers/legibility-backlog.md:77` for
which seven of them are meaningless. There is no third source.

The mechanism reproduces without the corpus: `reconcile(&prior, &[], …)` — the second call in
`reconcile_opens_then_auto_closes_with_delta` (`:565-595`) — is exactly the detector-removal input,
and it asserts `status == "closed"`.

## Environment

Branch `experiments`, HEAD `46c3aa57770421592a8e36573c4d57a530e3d74f`. Catalog
`~/.local/share/librarian/catalog.db` on this host. The code path is `librarian`-feature-gated, i.e.
compiled by the default lane and **not** by `--no-default-features` (`CLAUDE.md` § *Development
Commands*).

## Root cause

`src/librarian/tools/legibility_scan/mod.rs:249` builds the key set from the current candidate list
alone:

```rust
let current_keys: HashSet<&str> = current.iter().map(|c| c.key.as_str()).collect();
```

and `:300-308` closes on absence from it:

```rust
if row.status == "open" && !current_keys.contains(row.key.as_str()) {
    row.status = "closed".to_string();
    row.closed_at = Some(today.to_string());
    row.after = crate::legibility::measure_target(files, &row.rel_file, &row.name_path)
        .map(|(tokens, lines)| Measure { tokens, budget: crate::tools::MAX_INLINE_TOKENS, lines });
}
```

The condition the rule *means* is **this defect was repaired**. That event is outside `reconcile`'s
observation boundary: it is handed `prior`, `current`, `files` and `today`, and never the detector
roster, the previous roster, or the diff between them. It substitutes the proxy **the key is absent
from the current scan**, and the proxy is satisfied by at least three causes:

1. the code was refactored and the defect is gone — the intended one;
2. the detector that produced the candidate was deleted — measured, `919dbe5c`;
3. the threshold widened so a marginal candidate stopped qualifying — see below.

**The close predicate is monotone under detector removal.** This is `CLAUDE.md` § *Testing
Discipline*'s first law holding about a **production close-rule** rather than a test: a rule cannot
detect a change its predicate is monotone under. Removing a detector can only *shrink* `current`,
and shrinking `current` can only *satisfy* the predicate — so no reading of `current` can ever
separate cause 2 from cause 1. Widening the sample does not help; the refuting observation is not
recorded anywhere.

Measured 2026-09-21: `919dbe5c` (*"feat(legibility): remove name_collision defect (language-agnostic
by subtraction)"*, ADR `docs/trackers/ledgers/adr/2026-11-23-the-legibility-scan-measures-only-language-agnostic-defects.md`) retired the detector.
`src/legibility/mod.rs:15-18` now declares exactly two `Defect` variants — `OverBudgetBody`,
`UnMappableFile` — and `src/legibility/mod.rs:495-514` carries a test literally named
`index_lane_does_not_flag_name_collisions`.

**Cause 3 is inferred, not measured.** The closed row's `after.budget` is written from
`crate::tools::MAX_INLINE_TOKENS` (`:306`) and `over_budget_bodies`
(`src/legibility/mod.rs:129-148`) flags a body against that budget, so raising the constant would
drop every marginal candidate out of `current` and auto-close it as refactored — with a
`before → after` delta that is a genuine measurement of a body nobody touched. Inferred from those
two sites; **not measured**, and deliberately not measured, because deriving it means mutating a
shared-checkout constant.

**Why this class rather than the neighbouring ones.** `IC-24`
(`value-correct-in-a-frame-its-name-does-not-state`) was checked first, because *"closed"* is exactly
a value published under a name that states more than it holds. It is rejected on `IC-24`'s own
discriminator — that the value be *"exactly right and exactly recoverable"*. The value here is not
recoverable: the reason for the absence is precisely what the row does not hold, which is the whole
defect. `IC-16` (`assertion-that-cannot-fail`) was checked and rejected — this is a production
predicate, not an assertion, and it *can* be false (a re-emitted key re-opens the row at `:274-278`).
`IC-2`'s claim — *a gate whose condition is an event outside its observation boundary substitutes a
proxy, and the substitution fails silently, because a proxy returns a plausible answer rather than an
error* — holds clause by clause. This member falls in `IC-2`'s **filesystem/repo-scoped** half: the
substrate that would answer the question (the detector roster) exists in-process and `reconcile` was
simply not given it.

## Evidence

### The close rule, `src/librarian/tools/legibility_scan/mod.rs:298-310`

```rust
for row in rows.iter_mut() {
    if row.status == "open" && !current_keys.contains(row.key.as_str()) {
        row.status = "closed".to_string();
        row.closed_at = Some(today.to_string());
        row.after = crate::legibility::measure_target(files, &row.rel_file, &row.name_path)
```

### Its doc comment, `:237-239` — the substitution stated as fact

```
/// 2. auto-close every prior `open` row whose key is absent from the current scan —
///    its defect is gone — recording `after` (re-measured) and `closed_at`.
```

*"its defect is gone"* is the proxy being read as the claim, in the code that performs the
substitution.

### The tracker's own verdict, `docs/trackers/legibility-backlog.md:77`

> **2026-06-13 — `name_collision` retired as a defect class.** (ADR
> `docs/trackers/ledgers/adr/2026-11-23-the-legibility-scan-measures-only-language-agnostic-defects.md`, commit `919dbe5c`.) The 7 open
> `name_collision` rows that closed on this scan closed because the **detector was removed, not
> because the code was refactored** — their before→after deltas are not meaningful (they render as
> "structural").

### The test pins the behaviour on the failing input

`src/librarian/tools/legibility_scan/mod.rs:565-595`,
`reconcile_opens_then_auto_closes_with_delta`, scan 2:

```rust
let rows2 = reconcile(&prior, &[], &[small_file()], "2026-06-14");
assert_eq!(rows2[0].status, "closed");
assert_eq!(rows2[0].closed_at.as_deref(), Some("2026-06-14"));
```

`current = &[]` is an empty candidate list — *the* signature of a removed detector. So this is not a
coverage gap that a sharper test would catch: the suite specifies the behaviour, and any fix must
change this test, not merely add one.

### The render labels both kinds "refactored"

`src/librarian/tools/legibility_scan/render_template.j2`:

```
### Closed (refactored — before → after)

| key | defects cleared | before → after | closed |
|---|---|---|:--:|
{% for c in candidates if c.status == "closed" -%}
```

## Hypotheses tried

1. **Hypothesis:** this is already filed as a bug. **Test:**
   `doc(action="find", kind="bug", filter={"status": {"in": [open, taken, investigating, fixed,
   mitigated, wontfix, zombie]}})`, plus `grep -rln 'legibility_scan|legibility-backlog|name_collision'
   docs/issues/` and `grep -rln 'auto-close|auto_close|autoclose' docs/issues/`. **Verdict:**
   **rejected** — no bug file. The failure is stated in *prose* in two trackers:
   `docs/trackers/legibility-backlog.md:77` and
   `docs/trackers/2026-09-21-kat-telemetry-findings-for-codex-sync.md:174`. Neither is a filed record;
   neither is reachable by `doc(action="find", kind="bug", …)`.
2. **Hypothesis:** a reader can separate the seven from the twelve using the row data.
   **Test:** read `status`, `defects`, `closed_at`, `after` for all 25 closed rows via `entry_filter`.
   **Verdict:** **rejected** — identical on every field across both sets (§ *Symptom*).
3. **Hypothesis:** `render_template.j2` marks the difference. **Test:** read the template.
   **Verdict:** **rejected** — it does the opposite, filing both under *"Closed (refactored)"* with a
   *"defects cleared"* column.
4. **Hypothesis:** the defect is only historical, closed with the detector. **Test:** read
   `reconcile` at HEAD. **Verdict:** **rejected** — the predicate at `:300` is unchanged and applies
   to the two surviving detectors. Any future retirement, or a `MAX_INLINE_TOKENS` change, re-runs it.

## Fix

**Not attempted — filing only.** Two directions, neither adopted here:

- **Give `reconcile` the roster.** Pass the set of defect kinds the current scan is capable of
  emitting, and close on absence *only* for rows whose every defect is still producible. A row whose
  detector is gone takes a distinct terminal state — `retired` — with no `after` delta, because there
  is no delta to state. This is the fix that makes the two causes distinguishable rather than merely
  annotated.
- **At minimum, record the reason.** A `closed_reason` field on `CandidateRow`, written by
  `reconcile`, so the render can stop calling every close a refactor. Weaker: it still has to *infer*
  the reason, so without the roster it can only record "absent from scan".

Both are schema changes to `CandidateRow` plus a params migration, and both require editing
`reconcile_opens_then_auto_closes_with_delta`, whose current assertion is the defect.

Retagging the seven existing rows is a separate and smaller repair. If it is taken, the surface is
`doc(action="update_entry", id="cd886c414f6751b4", entry_collection="candidates", entry_id=…,
fields={…})` **per row** — never a `params` array rewrite, which replaces the collection wholesale
(`CLAUDE.md` § *Session Intelligence Trackers*, the 2026-08-16 19→1 loss).

## Tests added

Superseded 2026-10-06 by the partial fix below (commit `820a5d8c`): seven tests added in `src/librarian/tools/legibility_scan/mod.rs`, listed under `## Partial fix (2026-10-06)`. The original text read "N/A — no code change in this commit." The guard described next is what the first of them implements.

Naming the guard the fix would owe, because the obvious one is vacuous: asserting that a closed row
*has* a `closed_reason` is monotone under the field being defaulted, and asserting that the backlog
contains *no* `retired` rows is monotone under the whole branch being deleted. The discriminating
case is a two-scan fixture where scan 2 drops a **defect kind** rather than a candidate, and the
assertion is that the row's terminal state differs from the one produced by scan 2 dropping the
candidate with the kind still live — i.e. a test that the two causes are *distinguishable*, which is
the claim, rather than that either is labelled.

## Workarounds

Read `docs/trackers/legibility-backlog.md` § *Verdicts* before trusting any `closed` row dated
`2026-06-13`. There is no programmatic workaround: the information is not in the data.

## Partial fix (2026-10-06)

- **SHA:** `820a5d8c` (`experiments`)
- **patch-id:** `dca79a68efd49ef14307f268af6829e03095b78e`

What is covered. `reconcile` (`src/librarian/tools/legibility_scan/mod.rs`) now lets the row's own `defects` decide what absence from the current scan means. A row whose `defects` include a kind no scan can emit any more (checked against `LIVE_DEFECTS`, today `over_budget_body` and `un_mappable_file`) becomes status `retired` with `closed_reason: "detector_removed"` and no `after`. A row whose defects are all live and whose target still re-measures closes as `closed` / `refactored` with the `before → after` delta. A row whose defects are all live but whose target no longer resolves closes as `closed` / `symbol_gone` with no `after` (this also covers the renamed-or-deleted-symbol case noted in the 2026-09-25 re-verification). `CandidateRow.closed_reason` is `Option<String>` with `#[serde(default, skip_serializing_if = "Option::is_none")]`, so params written before the field load and round-trip unchanged. A `retired` row whose candidate returns re-opens like a `closed` one and has its reason cleared. `legibility_scan`'s result gains a `retired` count. `render_template.j2` and `docs/augmentations/docs-trackers-legibility-backlog.yaml` file refactored, target-gone, reason-not-recorded and retired rows under separate headings, and only the refactored table says "defects cleared".

Correction to this file's `## Fix` and `## Tests added` text: the existing test `reconcile_opens_then_auto_closes_with_delta` needed no edit (the commit removes no test line). Its scan 2 hands `reconcile` an empty `current` with a live defect kind and a re-measurable target, which still closes as `refactored`; the detector-removal case is carried by the new tests instead.

Tests added (all in `src/librarian/tools/legibility_scan/mod.rs`): `reconcile_tells_a_retired_detector_from_a_repaired_defect` (the two causes get different terminal states from byte-identical `current`), `reconcile_retires_a_row_carrying_any_retired_defect_kind`, `reconcile_closes_a_vanished_target_as_symbol_gone`, `every_producible_defect_kind_is_live_and_a_removed_one_is_not`, `reconcile_reopens_a_regressed_row_and_clears_its_reason`, `legacy_rows_without_closed_reason_load_and_round_trip_unchanged`, `render_files_retired_rows_outside_the_refactored_table`. Test names are taken from the commit diff; this bookkeeping pass did not re-run them.

What is NOT covered:

- **Cause 3 (threshold widening).** Raising `MAX_INLINE_TOKENS` still drops a marginal candidate out of `current` and closes it as `refactored`, because the row stores no threshold or detector version to compare against.
- **The live tracker (artifact `cd886c414f6751b4`) was not touched when this was written; DONE 2026-10-06, see the Update below.** Its closed rows have no `closed_reason` and will render under "reason not recorded" until retagged per row with `doc(action="update_entry", id="cd886c414f6751b4", entry_collection="candidates", entry_id=<key>, fields={...})`, never a params rewrite. The seven detector-removed rows named under `## Symptom (Effect)` should become `retired`; the twelve genuine closes (ten `src/lsp/client.rs::LspClient/*` rows, `LspManager/notify_file_changed`, `LspManager/shutdown_all`) should get `closed_reason: refactored`; the remaining closed rows need per-row judgement. The counts differ between sources in this file (19 versus 42 entries, 25 closed), so verify them at retag time.
- **The live augmentation row's `render_template`** was the old text when this was written (DONE 2026-10-06, see the Update below); it had to be re-attached with `doc(action="augment", merge=true, render_template=<new .j2>)`.
- **A new `retired` status** was added to `BacklogParams`; consumers outside the files read for the commit were not checked.

**Update 2026-10-06 (live tracker and template).** Artifact `cd886c414f6751b4` was retagged and its `render_template` re-attached. Commit `ddc595ca` carries the re-rendered body. The retag was NOT done with `update_entry`, because that action cannot address these rows: they carry `key` and no `id`, and it answers `no entry '<key>' in 'candidates'` (measured 2026-10-06). It was one `doc(action="augment", merge=true)` with `params_path` holding the full array. The array was built with `jq` from the live params, so no row was lost: 42 rows before and after, and the counts after were 18 closed/refactored, 17 open and 7 retired. This is the whole-array rewrite that the text above advised against, done because the advised route does not exist for these rows.

The tags come from the 2026-06-13 verdict in the tracker's own Verdicts section. Seven `name_collision` rows (the verdict says the detector was removed and nothing was refactored) became `retired` with `detector_removed`. Ten `LspClient` rows plus `LspManager/notify_file_changed` and `LspManager/shutdown_all` (the verdict calls them genuine trait-impl relocations) became `closed` with `refactored`. So did the six body extractions that the Verdicts record: `get_or_start`, `extract_rust_symbols`, `Symbols/call`, `ReadMarkdown/call`, `perform_full_onboarding` and `ArtifactAugment/call`.

`legibility_scan` then ran with `write=true` against the current code, and open rows went from 17 in the catalog (47 in the committed body of 2026-08-28) to 81. That is four months of new code, not a regression of this fix. Still NOT fixed: cause 3, above.

## Resume

All three causes are now handled in `reconcile` (cause 3 at commit `4be94370` on the worktree branch, not pushed). Nothing is owed in code.

## Resolution (2026-10-16)

- **SHA:** `4be94370` (`worktree-agent-a5fed38c0d80e9499`; the integrator's merge onto `experiments` gets a new SHA)
- **patch-id:** `694f8e8969715baff34289830196cd040498afae`

Cause 3. The row already stores the budget it was flagged against (`CandidateRow.measure.budget`, refreshed on every scan the row appears in), so no schema change was needed. `over_budget_bodies` flags a body only when `bytes > INLINE_MAX_RESPONSE_LEN`, i.e. `bytes / 4 > MAX_INLINE_TOKENS` (`src/tools/core/types.rs:81`). So in `reconcile` (`src/librarian/tools/legibility_scan/mod.rs`), a live-defect row whose target re-measures with `tokens > row.measure.budget` was not repaired: the budget moved. It settles as `status: retired`, `closed_reason: threshold_changed`, no `after` delta. A re-measure at or under the recorded budget still closes as `closed` / `refactored`. `still_over_recorded_budget` carries the comparison and states its one limit: for an `un_mappable_file` row the byte measure `bytes / 4` cannot express the `bytes > budget * 4` edge, so it errs toward reporting a repair there, never toward calling a repair a budget change.

Decision (main, 2026-10-16): terminal state A, `retired`. The flip to B (`status: closed` plus a new reason, filed under its own render heading) is one line in `reconcile`: change `row.status = "retired".to_string();` in the `still_over_recorded_budget` branch to `"closed"`, and add a matching section to `render_template.j2` and `docs/augmentations/docs-trackers-legibility-backlog.yaml`.

Tests added (same file): `reconcile_does_not_report_a_widened_threshold_as_a_repair` (the boundary pair, `tokens - 1` retires and `tokens` still closes as refactored; red before the fix, failed with `left: "closed" right: "retired"`) and `the_recorded_budget_comparison_matches_the_detectors_edge` (the first body `over_budget_bodies` flags measures `MAX_INLINE_TOKENS + 1`, the last unflagged one `MAX_INLINE_TOKENS`). `scripts/with-slot.sh cargo test --lib legibility_scan` 18 passed, clippy `--workspace --all-targets --features local-embed -D warnings` clean, `cargo test --test doc_tool_refs` 30 passed, the committed-sidecar test passed. The full gate was not run.

Also changed: `render_template.j2` and the sidecar yaml say "Retired (detector removed or threshold changed ...)"; the `CandidateRow.status` / `closed_reason` doc comments list the fourth reason.

Consumers of the `BacklogParams` status values, grepped 2026-10-16 across `src/`, `tests/` and `scripts/`: none outside `src/librarian/tools/legibility_scan/` and the sidecar yaml. Nothing assumes only `open` and `closed`.

Remaining, housekeeping only: re-attach the new template to artifact `cd886c414f6751b4` with `doc(action="augment", merge=true, ...)` so the live render shows the new heading. Rows closed as refactored by a past threshold change cannot be told apart after the fact.

## References

- `src/librarian/tools/legibility_scan/mod.rs:237-239`, `:242-312` (`:249`, `:274-278`, `:300-308`),
  `:565-595`
- `src/librarian/tools/legibility_scan/render_template.j2`
- `src/legibility/mod.rs:15-18`, `:129-148`, `:495-514`
- `docs/trackers/legibility-backlog.md:68-70`, `:77` (artifact `cd886c414f6751b4`)
- `docs/trackers/ledgers/adr/2026-11-23-the-legibility-scan-measures-only-language-agnostic-defects.md`, commit `919dbe5c`
- `docs/trackers/2026-09-21-kat-telemetry-findings-for-codex-sync.md:174` — the prose statement this
  file converts into a record
- Class: `docs/trackers/issue-clusters/IC-2-gate-keyed-on-unobservable-event.md`
