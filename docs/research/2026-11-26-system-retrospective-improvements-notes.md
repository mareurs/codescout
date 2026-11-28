---
id: '6f5ec09c63aef864'
kind: research
status: reference
title: System retrospective 2026-09 — why, report summary and history of the improvement tasks
tags:
- retrospective
- improvements
---

# System retrospective 2026-09

The reasoning behind the box `system-retrospective-improvements`. It was the prose of the tracker of the same name, whose 17 tasks moved into the box on 2026-11-26. The tasks are `SRI-N` entries of the box: `codescout box system-retrospective-improvements`.

## Why this initiative exists

Birds-eye retrospective (2026-09-01) synthesized from three sweeps: the session-intelligence trackers (9 OB classes, 17 IC clusters, 79 SDD rulings at ~12% wrong-rate), the bug corpus (531 files: 36 open / 495 archived, ~93% of archived genuinely fixed), and an architecture assessment (~56K LOC tools vs ~56.5K LOC librarian). Six improvement tasks fell out of it; this tracker owns them.

## Report summary (knowledge)

**The system is two products in one binary.** System A = code intelligence (`src/tools/`, ~56K LOC): LSP + tree-sitter navigation, hybrid semantic search, progressive disclosure. System B = the librarian (~56.5K LOC): artifact catalog, trackers, epistemics engine. They are now the same size; System B's hazards are different in kind and deserve their own discipline.

**Validated strengths:**
- Context economy at one choke point — `OutputGuard` + `@ref` buffers + `RecoverableError`/`isError:false` routing in the single dispatch pipeline (`src/server.rs`); every tool inherits it. Demonstrably works on its own author.
- Process designed so compliance disarms traps — the gate reorder (lean lane third, default last) converted "be careful" into "following instructions leaves nothing armed" ([[observer-blindness:OB-2]]'s mechanism, the template for the rest).
- Capture discipline compounds — the August step change (299 bug files, 56% of corpus) is what made [[ic-6-addressing-without-an-escape-hatch:IC-6]] findable: the largest class (27 instances) sat at n=2 until the archive was counted.
- Agent-agnostic self-containment — enforcement in server, UX in plugin, boundary actively defended.
- Measurement beat intuition every time tried (A/B'd prompt candidate lost p≈0.47; `--workspace` swap verified by set-difference).

**The systematic failure signature:** ~62% of bugs are silent-failure shaped; the dominant species returns a **plausible value instead of an error**. Top clusters: addressing-without-an-escape-hatch (27), declared-not-wired (19), gate-keyed-on-unobservable-event (16), capped-result-presented-as-complete (16), accepted-parameter-silently-dropped (15), shared-resource-carries-no-owner (15). Archetype: `find` silently dropping `rel_path` and returning `count: 50` — the default page size wearing the costume of a match total. Second-order: **silences regenerate under repair** (the `update_entry` no-op success was introduced inside the fix for an earlier silent-write bug). Root context: an MCP server's consumer is an LLM, which always accepts a plausible number — the human-squinting feedback loop that normally kills silent failures is structurally absent, so the error-model bar must be higher.

**Biggest structural liability:** machine-local, silent-by-design state. Catalog, `cites` edges, augmentations, Qdrant index all live outside git; one measured pull lost 21/23 memories and 697/1117 edges with no error. `id = sha256(abs_path)` makes every file move a potential orphaning event. The vanished-rows bug (`docs/boxes/quality/bugs/2026-11-22-sdd-ledger-directory-and-this-work-stream-s-catalog-rows.md`, zombie) is root-cause-*undeterminable* because the catalog keeps no write audit trail. Discoverability gap: 380 hand-maintained `edit_file` calls on tracker tables while `entry_collection`/`state_at` sit near 0.1% usage.

**Meta-insight (converged on independently by OB, I-N, and the SDD ruling log):** for a whole family of defect classes the observer is disqualified by construction; only standing mechanisms that fire when nobody is worried actually catch them. Knowing the class prevented none of the instances. The ~12% SDD wrong-ruling rate — from a controller actively applying the lessons — calibrates how far vigilance can be trusted.

## History

### 2026-09-01 — Tracker created
Seeded from the birds-eye retrospective (3-agent sweep: trackers, bug corpus, architecture). [[2026-11-25-sri-1-catalog-append-only-audit-trail-wal-of-mutations:SRI-1]] selected as the starting task.

### 2026-09-01 — SRI-1 design approved; SRI-7 split out
Brainstorming settled [[2026-11-25-sri-1-catalog-append-only-audit-trail-wal-of-mutations:SRI-1]]'s three axes (any-writer triggers / full-on-delete+diff-on-update / keep-forever) and produced `docs/superpowers/specs/2026-09-01-catalog-audit-trail-design.md`. The git-sharing question raised during review became [[2026-11-25-sri-7-committed-audit-shards-phase-2-of-sri-1:SRI-7]] (committed audit shards), phased after [[2026-11-25-sri-1-catalog-append-only-audit-trail-wal-of-mutations:SRI-1]] with the row format made export-ready up front.


### 2026-09-01 — SRI-8..SRI-12 added from the tool-surface measurement

Measured the `tools/list` surface off the live wire (26 tools, 54,583 chars = 47,156 schema + 7,427 desc; budget 56,519, headroom 1,936), reconciled against `server::tests::tool_surface_report_lengths`. Found it **under budget but mis-allocated**: `graft` advertised without its two required params ([[2026-11-25-sri-8-advertise-graft-s-required-params:SRI-8]]), no guard in that direction ([[2026-11-25-sri-9-action-schema-guard-required-params-must-be-advertised:SRI-9]]), and `missing_required_param` the #2 error family at 41 (SRI-11/SRI-12).

Three candidate tasks were **dropped as already adjudicated**, which is why this cohort is five and not eight: `library`'s zero calls is open experiment `prompt-surface-compaction-session-log:F-3`, re-running on/after 2026-09-02; narrowing `pinnable()` / trimming the injected `workspace` param was **rejected** in `0e0316e9036d7f16` ("a bursty capability, not a dead one"); and per-tool schema caps were rejected there too ("per-item caps do not bound a sum").

[[2026-11-25-sri-10-correct-the-tool-surface-budget-spec-s-instance-count:SRI-10]] exists because the measurement **corrected the premise of a deferred decision in both directions at once** — see its section.


### 2026-09-01 — SRI-8 and SRI-9 shipped; SRI-10's premise established

[[2026-11-25-sri-9-action-schema-guard-required-params-must-be-advertised:SRI-9]] written **first**, deliberately: it went red on `["graft:from_id", "graft:into_id"]` against the unfixed schema, so the deliberate break was earned from a real defect rather than staged by mutating a passing test. [[2026-11-25-sri-8-advertise-graft-s-required-params:SRI-8]] then made it green. Guard wired at all four `param_probe` sites (`artifact`, `librarian`, `artifact_event`, `artifact_refresh`) — one kill proves one site.

The guard adds **no third list**. `Spec::required` already states each action's required params, and `sweep` depends on that table being complete (its base call must survive deserialisation), so the two representations already existed and the assertion just makes them agree. Its own blind spot — an action absent from `required` contributes nothing and is passed over silently — is recorded at the function's doc comment, not only in the bug file.

Surface cost +393 chars (54,583 → 54,976; headroom 1,936 → 1,543): an **addition**, carried under P-3 by the measured deficit (1 attempt / 1 failure, plus `missing_required_param` ×41). Gate green: clippy clean, lean 3408/0, default 4984/0. Fix `6894b67d` on `experiments`, patch-id `3cb9bc68a685c46252388dc21a3dd8d7beff9098`. Bug archived as `2fbb59c9b84a0dcf`, tagged `cluster/declared-not-wired` through the catalog.

[[2026-11-25-sri-10-correct-the-tool-surface-budget-spec-s-instance-count:SRI-10]]'s investigation is **done and its finding is the opposite of what was expected**: chasing whether `graft` was the third instance that trips the `schemars` rule-of-three showed the spec's second instance does not qualify. `query`/`title_contains`/`preview` are neither advertised nor accepted — no `Args` under `src/librarian/tools/` has those fields — so they are [[ic-15-accepted-parameter-silently-dropped:IC-15]] silent-drop ([[2026-11-25-sri-2-unknown-field-rejection-as-a-workspace-wide-invariant:SRI-2]]'s class), not this one. Net **2 confirmed, 1 live; the trigger has NOT fired.** Writing that correction into the spec is what remains of [[2026-11-25-sri-10-correct-the-tool-surface-budget-spec-s-instance-count:SRI-10]].


### 2026-09-01 — SRI-8..SRI-12 closed out, and two of the five were scoped on a stale premise

Final: **[[2026-11-25-sri-8-advertise-graft-s-required-params:SRI-8]], [[2026-11-25-sri-9-action-schema-guard-required-params-must-be-advertised:SRI-9]], [[2026-11-25-sri-10-correct-the-tool-surface-budget-spec-s-instance-count:SRI-10]], [[2026-11-25-sri-11-fix-the-bare-missing-param-error-then-cut-the-prose:SRI-11]] done; [[2026-11-25-sri-12-artifact-event-legibility:SRI-12]] dropped.** Commits `6894b67d` (fix + guard),
`2e14e92a` (bug file + tasks), `1468c4b5` (probe + three stale counts), `0e48ef50` ([[2026-11-25-sri-11-fix-the-bare-missing-param-error-then-cut-the-prose:SRI-11]]).

**The result worth keeping is not any of the fixes — it is that 2 of 5 tasks rested on a
number that had already been fixed.** Both were error aggregates over `usage.db`'s 29-day
retention window, and both windows *straddled the fix commit*:

| task | headline number | reality |
|---|---|---|
| [[2026-11-25-sri-11-fix-the-bare-missing-param-error-then-cut-the-prose:SRI-11]] | `missing field 'patch'` ×11, largest single cause in its family | all 11 predate `60df0d76` (2026-08-27 18:46); **zero after** |
| [[2026-11-25-sri-12-artifact-event-legibility:SRI-12]] | `artifact_event` 26.1% error rate, worst on the surface | spans **two** fixes (`6ba720bc` 2026-08-16, plus the `with_hint` messages on 08-27); since 08-27, **12 calls / 0 errors** |

This defect class is nastier than a wrong query, because **the number is real and the query is
correct.** Nothing in `SELECT err_family, count(*)` hints that half the population is
historical. It survives review for the same reason the attribution errors that evening did —
it is assembled entirely from true parts.

**The check is one clause and it is now the probe's fourth documented trap:** group any error
aggregate by `date(called_at)` before scoping work on it. *A count that stops on a date is a
fixed bug.* [[2026-11-25-sri-11-fix-the-bare-missing-param-error-then-cut-the-prose:SRI-11]] survived as a real but **different** task once re-derived past the fix
timestamp (9 of 15 live failures were bare serde messages from the remaining bare-`?` sites);
[[2026-11-25-sri-12-artifact-event-legibility:SRI-12]] did not survive at all.

Note what did **not** save us: [[2026-11-25-sri-11-fix-the-bare-missing-param-error-then-cut-the-prose:SRI-11]] and [[2026-11-25-sri-12-artifact-event-legibility:SRI-12]] were the two tasks with the *most* quantitative
backing in the original plan. The measurement is what made them look strongest, and the
measurement is what was wrong.

### 2026-09-01 — SRI-1 landed on experiments
Catalog audit trail merged: 9 commits, fast-forward to `10972335` (patch-id `e2076003a9cd7cb3bedee3ff1e2ee7c944bed0bf` for the head commit; the branch was rebased twice mid-run, so cite by patch-id). Final gate on the merged tree: clippy clean, lean 0 failures, default 0 failures across 27 binaries (exit codes 0/0/0, `FAILED|panicked` grep = 0). SDD run: 5 tasks, 3 fix rounds + 1 final fix wave, 15 rulings (0 wrong so far) appended to `docs/trackers/archive/sdd-ruling-log-2026-11-24.md`. Two Opus reviews produced the load-bearing findings (non-atomic trigger install; prune-ignores-filters). Follow-ups owed and filed as bugs: audit-growth-via-augmentation-params, audit-trigger-can-abort-writer. Phase 2 (committed shards) = [[2026-11-25-sri-7-committed-audit-shards-phase-2-of-sri-1:SRI-7]].
