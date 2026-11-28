---
kind: entry
status: done
title: 'BL-72: Raise `max_per_artifact` to 2 and the page limit to 10 — the largest measured retrieval win available,'
closed: 2026-11-26
created: 2026-11-26
entry_kind: task
log:
- '2026-11-26 done created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-11-26
---

**Old id:** BL-72
**Task:** Raise `max_per_artifact` from 1 to 2 — DONE `998f64d3`, measured +2/12 (4/12 → 6/12, MRR 0.2708 → 0.3194). The 'page limit 5→10' half of this task's original title was a CATEGORY ERROR and is withdrawn: that 5 is the benchmark harness's `--limit`, not a product default (`default_limit() = 50`) — see [[bug-fix-session-log:F-115]].
**Status:** done
**Phase:** 1
**Next:** MEASURED, NOT PROPOSED. Simulated over raw kNN with `cap=1 limit=5` reproducing the shipped 3/12 EXACTLY as a positive control (without which the other rows are worthless): cap=1 limit=5 -> 3/12 · cap=1 limit=10 -> 5/12 · cap=2 limit=5 -> 5/12 · **cap=2 limit=10 -> 7/12** · cap=3 limit=10 -> 6/12 · cap=inf limit=10 -> 5/12. cap=2 is a genuine OPTIMUM and both directions are worse, which is the non-obvious part: uncapping lets one artifact flood the page and crowd out others, so 'let more chunks through' is not monotonically better and the cap is load-bearing rather than a legacy artifact. MECHANISM: in a ledger the preamble/index section is a broad-spectrum attractor — it summarises every entry, so it beats each specific entry on any query about that file. With cap=1 it always wins, and the specific entry never reaches the page. AE-5's target chunk sits at raw kNN rank 3 and is discarded. BLOCKER, and the reason this is queued rather than done: src/librarian/tools/find.rs:800-805 carries a standing warning that both side maps are keyed by artifact id and whoever raises the cap owns restructuring them — a page holding two chunks of one artifact breaks the keying assumption. That is real work with its own guards, not a constant change. DO NOT take the measurement as licence to edit the two constants. WHAT THIS DOES NOT FIX: at the best policy the residual 5 misses are 1 unscorable (AE-9 wants [[ic-16-assertion-that-cannot-fail:IC-16]], which has no `## IC-16 —` heading — issue-clusters.md defines IC entries as Index rows plus per-class files, so the scorer's regex can never match), 2 mis-specified ground truth (AE-11/AE-12 point at 256- and 372-byte evidence stubs rather than the prose answering the query; for AE-11 the correct FILE already ranks 1), and 2 genuine ranking losses (AE-4, AE-7). Re-point or retire those three BEFORE quoting any number from this suite again, or a policy change will be credited with fixing cases it cannot reach. || ADDENDUM 2026-09-04 (f796c857): the AE-9 third of that instruction is DISCHARGED and the noticing of it is now MECHANISED, which is the part worth having. [[ic-16-assertion-that-cannot-fail:IC-16]] turned out to be defined after all — the ledger was split into per-cluster files and the suite still pointed at the old path, so the case was charged to retrieval rather than to its own ground truth. Repointed; it now hits, taking the suite 3/12 -> 4/12 and file-level 6/12 -> 7/12 at cap=1 limit=5. The harness gained a `defines_entry` pre-flight that classifies such a case `unscorable`, names it on stderr with the resulting cap on hits@5, and counts it on stdout beside the score — so the next ledger split cannot silently depress a number again, and this row's warning no longer depends on anyone reading it. It also now emits five miss classes per case; on the CURRENT corpus at cap=1 limit=5 they read hit=4 preamble=3 wrong_file=5, with ZERO `wrong_entry`. That sharpens this row's own mechanism claim rather than restating it: all three near-misses return the right file (twice at rank 1) with a chunk mapping to NO entry token, i.e. the preamble, exactly as predicted — the attractor is the whole intra-file loss here, not merely the largest part of it. AE-11/AE-12 remain mis-specified in the subtler way `defines_entry` CANNOT catch: the heading exists, it is just a byte-sized evidence stub rather than the prose that answers the query, so a structural check passes and the case still cannot score. That half of the instruction stands. CAVEAT on comparing any of these numbers: the catalog is live and shared — `artifact_chunk` moved 35,508 -> 35,533 rows inside one turn as peers reindexed, and two runs twenty minutes apart gave 2/12 and 3/12 while three back-to-back runs agreed exactly. Pin a comparison to one run window or record the chunk-row count beside the score.

### BL-72 — Raise `max_per_artifact` to 2 and the page limit to 10 — the largest measured retrieval win available, blocked on the side maps

**Status:** open. **Valid:** dated 2026-09-04

Found while debugging why the artifact-entry benchmark scored 3/12
(`docs/trackers/archive/retrieval-benchmark.md`, 2026-09-04 entry). The page policy, not
the embedder or the grain, is the single largest recoverable loss.

**Measured by simulation over raw kNN**, with the shipped policy reproduced
exactly as a positive control — without that row the others are worthless,
because a simulator that disagrees with the harness is measuring its own
re-implementation:

| policy | entry-level hits@5 |
|---|---|
| cap=1 limit=5 **(shipped)** | **3/12** ← reproduces the real harness exactly |
| cap=1 limit=10 | 5/12 |
| cap=2 limit=5 | 5/12 |
| **cap=2 limit=10** | **7/12** |
| cap=3 limit=10 | 6/12 |
| cap=∞ limit=10 | 5/12 |

**`cap=2` is an optimum and both directions are worse.** That is the
non-obvious result and the reason this is not "raise the cap": uncapping lets a
single artifact flood the page and crowd out other documents, so *more chunks per
artifact* is not monotonically better. The cap is load-bearing, not a legacy
artifact — which also means the two 5/12 rows reach their score by different
routes (`cap=1 limit=10` gains AE-8 and AE-10 through page depth; `cap=2 limit=5`
gains AE-3 and AE-5 through per-artifact allowance), so the two levers are
independent and both are needed for 7/12.

**Mechanism.** In a ledger the preamble/index section is a *broad-spectrum
attractor*: it summarises every entry, so it matches any query about that file
moderately well and beats each specific entry. At `max_per_artifact = 1` it
always wins, and the entry the query is actually about never reaches the page.
AE-5's target chunk sits at raw kNN **rank 3** — comfortably inside any top-5
page — and is discarded in favour of a preamble chunk that resolves to no entry
at all. This is a structural interaction between chunking and deduplication:
chunk grain creates per-entry vectors, and the cap then collapses each document
back to the representative that matches *broadly* rather than *specifically*.

**Why this is queued rather than done.** `src/librarian/tools/find.rs:800-805`
carries a standing warning that both side maps are keyed by artifact id, and that
whoever raises the cap owns restructuring them. A page holding two chunks of one
artifact breaks that keying assumption. The measurement licenses the *direction*,
not an edit to two constants — and the restructuring needs its own guards, since
nothing currently tests a page containing two chunks of the same artifact.

**What it does NOT fix, stated so a future run does not credit it wrongly.** At
`cap=2 limit=10` the residual five misses are:

- **AE-9 — ~~unscorable~~ STALE GROUND TRUTH. Corrected 2026-09-04 (`f796c857`).**
  The claim this bullet used to make — that `issue-clusters.md` defines `IC`
  entries only as Index rows plus per-class files, so *"the scorer's regex can
  never match it, at any policy"* — is **false**, and false in the direction that
  stops the next person looking. The per-class file carries a real heading:
  `docs/trackers/issue-clusters/IC-16-assertion-that-cannot-fail.md:14` reads
  `## IC-16 — an assertion that cannot fail is zero coverage wearing a passing
  test's clothes`. The suite was simply still pointing at the pre-split path.
  Repointed; the case now **hits** at the shipped `cap=1 limit=5`. *"Structurally
  impossible"* and *"aimed at the wrong file"* are indistinguishable from the
  score and have opposite costs — the first retires a case, the second is a
  one-line fix worth a full point.
- **AE-11, AE-12 — mis-specified ground truth.** Both point at 256- and
  372-byte *evidence stubs* (a tool-call dump and a config table) rather than the
  prose that answers the query. For AE-11 the correct FILE already ranks 1, so
  retrieval is arguably right and the suite is wrong.
- **AE-4, AE-7 — genuine ranking losses.** AE-7 is the odd one: near-verbatim
  overlap with its query, embedded, and still below rank 300, with the flattest
  similarity spread of the twelve (0.0647 vs a 0.1479 mean).

**Re-point or retire those three before quoting this suite again**, or a policy
change will be measured against cases it structurally cannot reach.

**Two hypotheses rejected on the way**, recorded so they are not re-run: the
targets all *do* have vectors (checked against Qdrant, 11/11 scorable), and the
embedder is *not* flat on prose — its rank1−rank500 spread on artifact prose is
**0.1479** against **0.1384** on `code_chunks`, the domain it was benchmarked for.

**Addendum 2026-09-04 — the mechanism claim above is now stronger, and one
residual is discharged** (`f796c857`).

The harness gained a per-case ground-truth pre-flight and five miss classes, so
the *"re-point or retire before quoting"* instruction two paragraphs up no longer
depends on anyone reading it: a case whose expected entry is not defined at its
expected path is classed `unscorable`, named on stderr with the resulting cap on
`hits@5`, and counted on stdout beside the score. Repointing AE-9 took the suite
**3/12 → 4/12** and file-level **6/12 → 7/12** at the shipped policy.

The classes also sharpen this entry's own mechanism claim rather than restating
it. On the current corpus at `cap=1 limit=5` they read **hit=4, preamble=3,
wrong_file=5 — and `wrong_entry=0`.** All three intra-file misses return the
right file, twice at rank 1, with a chunk whose line maps to *no entry token at
all*. So the preamble attractor is not the largest part of the intra-file loss,
it is **the whole of it**; there is no ordinary within-document ranking failure
left to explain.

AE-11 and AE-12 stay mis-specified in the subtler way the new check **cannot**
catch — the heading exists, it is just a byte-sized evidence stub rather than the
prose answering the query, so a structural check passes and the case still cannot
score. That half of the instruction stands.

**And a caveat on comparing any number here:** the catalog is live and shared.
`artifact_chunk` moved 35,508 → 35,533 rows inside a single turn as peer sessions
reindexed, and two runs twenty minutes apart returned 2/12 and 3/12 while three
back-to-back runs agreed exactly. Pin a comparison to one run window, or record
the chunk-row count beside the score.


**DONE 2026-09-04 (`998f64d3`, patch-id `5eb59d0d5ac2ffed`) — the cap half. The
limit half was a category error and is withdrawn.**

Measured on the artifact suite at harness `limit=5`, corpus 35,561 chunk rows:

| | hits@5 | file-hits@5 | MRR | classes |
|---|---|---|---|---|
| `cap=1` | 4/12 | 7/12 | 0.2708 | hit=4 **preamble=3** wrong_file=5 |
| `cap=2` | **6/12** | 7/12 | **0.3194** | hit=6 **preamble=1** wrong_file=5 |

**The class breakdown is the evidence, not the scalar.** `preamble` went 3 → 1 and
`hit` 4 → 6 while `wrong_file` and `file-hits@5` held **exactly** constant — the
same files were being found all along and the cap was showing the wrong chunk of
them. That is the signature this entry's mechanism paragraph predicts, and corpus
drift between the two runs (28 chunk rows, one artifact) cannot produce it. The
one surviving `preamble` case is an artifact whose target entry is its third-best
chunk or lower; `cap=3` would reach it and is worse overall, which is what makes
`cap=2` an optimum rather than a step on a ramp.

**The blocker, resolved.** `distance_by_id` and `chunk_by_id` are gone, replaced by
`PageItem` — one record per HIT, carrying its own distance and matched chunk.
Carrying them ON the record rather than beside it also survives the
worktree-overlay `retain` by construction, where a parallel `Vec` would desync one
refactor later. `overlay_ids` and `augmentation_by_id` stay artifact-keyed
deliberately: two chunks of one ledger genuinely share those. Guarded by
`two_chunks_of_one_artifact_keep_their_own_matched_span`, observed RED against the
pre-fix code with both items reporting `start_line: 5` / `W-1`.

**Two stale surfaces the RED exposed, both of which would have shipped**, and
neither is reachable from the code being changed: `hints.cap_suppressed_hint`
still told callers *"this page is ONE chunk per artifact, so a single artifact
answering the query several times appears once"* — the exact text a caller reads
when deciding whether a page is complete — and `doc`'s `semantic` parameter
description made the same promise to every agent. Both rewritten;
`TOOL_SURFACE_CHAR_BUDGET` raised 56_513 → 56_574 with its log entry, 24 of the 85
gross paid back by compression. **A behaviour change owes a sweep of every surface
that DESCRIBES the behaviour, and those surfaces are found by grepping the claim,
not by following the call graph.**

**Withdrawn: "and the page limit to 10".** There is no such product setting.
`find.rs` has `default_limit() = 50` and `MAX_LIMIT = 500`; the `5` and `10` in the
sweep above are `scripts/run-artifact-bench.py`'s hardcoded `--limit 5`, a
measurement choice that makes the benchmark strict. The row annotated *"reproduces
the real harness exactly"* is true and reads as *"reproduces the shipped
configuration"*, which it does not — the shipped page is ten times larger. Recorded
as `F-115`: when a sweep shares a word with a product constant, name the file and
symbol beside each axis, because a table's column header is exactly where the
distinction is invisible and exactly where a reader forms the intent to change
something.
