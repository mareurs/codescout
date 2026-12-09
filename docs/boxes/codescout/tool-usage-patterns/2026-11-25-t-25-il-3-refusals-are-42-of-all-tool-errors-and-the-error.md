---
kind: entry
status: recorded
title: 'T-25: IL-3 refusals are 42% of all tool errors, and the error text is not the gap'
closed: 2026-11-25
created: 2026-11-25
entry_kind: observation
log:
- '2026-11-25 recorded created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-11-25
---

**Old id:** T-25
**Tool:** run_command
**Verdict:** wrong-tool
**Session:** 8a62140a
**Summary:** Measured on .codescout/usage.db over the 30 hours to 2026-08-19T19:00Z: 5087 calls, 175 errors (3.44%), of which il3_pipe_to_trimmer 50 and il3_shell_on_source 24 — 74 of 175 errors, 42%, from one gate — against a prior-30h baseline of 5441 calls and 218 errors (4.01%), so a falling rate and a steady state rather than a regression. The refusal text is close to an exemplary RecoverableError and needs no improvement; the tell is repetition — 5 pipe refusals and 4 shell-on-source refusals were a repeat of an identical (tool, err_family) failure within five minutes, 9 of the 20 repeat-failures in the window, i.e. under-informed at compose time, not at read time. CORRECTION 2026-08-20: the volume is right, the word 'friction' is wrong. A detector-validation pass over 840 matched errors (74.5% of the 30-day corpus, joined to transcripts by exact (tool_name, input_json) equality) found EVERY Iron-Law gate below the 27.0% corpus base rate — il2_structural_edit 4.3% (0.16x), il3_shell_on_source 13.4% (0.50x), il1_read_overlaps_symbol 18.3% (0.68x), il3_pipe_to_trimmer 19.1% (0.71x) — while err_family IS NULL ran 53.2% (1.97x) and read_markdown_overflow_threshold 58.3%; median calls-to-recovery across the corpus is 1. tool-usage-investigation:TU-7 (2026-08-15) had already recorded that ranking error families by count is the wrong move, with an explicit do-not-re-litigate note, and 2026-08-16-iron-law-gate-firing-audit had replicated it — a well-written negative result did not survive four days, and the 2026-08-20 pass re-derived it from scratch across five agents at ~150k tokens. Live datapoint for [[capability-proposals:CAP-7]] (the decay was a stale *warning*, which no freshness check would flag). Also: 72.7% of calls and 68.3% of errors originate in dispatched subagents filed under the parent's cc_session_id, with Iron-Law violations concentrating 75-88% there, and 30.9% of rows carry a possibly-wrong cc_session_id, so every per-session figure is a parent/subagent blend.
**Prompt gap:** Iron Law 3's always-loaded form covers the canonical `cargo test | grep FAIL` but not the two shapes agents actually reach for: (1) `<long-running thing> 2>&1 | tail -5`, where the intent is bounding output size rather than filtering, so the rule as written does not read as applying; (2) `git log --oneline | head`, where --oneline looks like a limiter and is not. Both appear only in get_guide('iron-laws-detail'), which is not loaded at the moment a command is composed. SURVIVES: fix (1) — have the gate echo the corrected form of the command it just rejected, targeting the repeat-within-5-minutes path at no prompt-budget cost. WITHDRAWN: fix (2) — do not spend 1900-char slice budget aiming at the corpus's healthiest class. Do NOT read any of this as an argument to loosen the gate; both IL-3 conditions fired correctly on all 74 occasions. The real dispatch-side fix is Iron Law 6 briefing, since subagents never receive the parent's injected guides.

### T-25 — IL-3 refusals are 42% of all tool errors, and the error text is not the gap

**Tool:** `run_command` · **Verdict:** wrong-tool · **Session:** `8a62140a`

**Measured** on `.codescout/usage.db`, the 30 hours to 2026-08-19T19:00Z:

| | last 30h | prior 30h |
|---|---:|---:|
| calls | 5087 | 5441 |
| errors | 175 (3.44%) | 218 (4.01%) |
| `il3_pipe_to_trimmer` | 50 | 47 |
| `il3_shell_on_source` | 24 | 44 |
| next-largest family (`librarian_managed_artifact`) | 17 | 23 |

**74 of 175 errors — 42% — come from one gate.** The overall error rate is *falling*
(3.44% against a stable ~4.0% baseline), so this is the steady state, not a regression.

**Why it is not an error-text problem.** The IL-3 refusal is close to an exemplary
`RecoverableError`: it names the `@cmd_*` buffer workflow, lists the allowed bounded-LHS
commands, enumerates the unbounded producers, and adds the subtle case — that `git` is
unbounded only *without* an output limiter, and that `--oneline` is not one. Nothing about
that text needs improving.

The tell is repetition. **5 of the pipe refusals and 4 of the shell-on-source refusals are
a repeat of an identical `(tool, err_family)` failure within five minutes** — 9 of the 20
repeat-failures in the whole window. An agent that read the remediation and still
re-composed the same shape is not under-informed at *read* time; it was under-informed at
*compose* time. The author of this entry hit the gate twice in this session while holding
the full Iron Law text in context.

**The specific gap.** Iron Law 3's always-loaded form is one line plus a parenthetical:
*"NEVER pipe unbounded run_command → run bare, query @cmd_* buffer"*. It covers the
canonical `cargo test | grep FAIL`. It does **not** cover the two shapes agents actually
reach for:

1. `<long-running thing> 2>&1 | tail -5` — the intent is bounding *output size*, not
   filtering, and the rule as written does not read as applying.
2. `git log --oneline | head` — `--oneline` looks like a limiter and is not.

Both appear only in `get_guide("iron-laws-detail")`, which is not loaded at the moment a
command is being composed.

**Two candidate fixes, in preference order:**

1. **Cheap and testable — make the gate echo the rewrite.** Have the refusal lead with the
   corrected form of *the command it just rejected*, not the general rule. This targets the
   repeat-within-5-minutes path directly and costs nothing in the prompt budget.
2. **Surface the two wrong shapes by example in the `source.md` slice.** ~120 characters
   against the 1900-char cap, aimed at 42% of all tool errors. Competes for slice budget,
   so it should be landed *after* (1) and measured against the same `usage.db` query —
   otherwise the two changes cannot be told apart.

**Do not** read this as an argument to loosen the gate. Both IL-3 conditions fired
correctly on every one of the 74 occasions, including against the author of this entry.

---

#### Correction 2026-08-20 — the volume is right, the word "friction" is wrong

This entry counted error **rows** and reported them as **friction** — and the project had
already recorded that this is the wrong move, **twice, before this entry was written.**

> `2026-08-15-tool-usage-investigation:TU-7`, 2026-08-15: *"Ranking error families by count
> puts `il3_pipe_to_trimmer` (262) near the top. It is **healthy**... So frequency is not the
> signal — recovery is."* Its augmentation prompt states it was *"recorded specifically so it
> is not re-litigated by someone ranking error families by count."*

`2026-08-16-iron-law-gate-firing-audit` then replicated [[2026-08-15-tool-usage-investigation:TU-7]] (96% recovery / 3% immediate
repeat) and its own read contract repeats the warning. T-25 was written 2026-08-19 and did
exactly the thing both documents exist to prevent. The 2026-08-20 pass below then re-derived
[[2026-08-15-tool-usage-investigation:TU-7]]'s conclusion from scratch, across five dispatched agents, at roughly 150k tokens —
spending real budget to rediscover a negative result that was on disk, indexed, and
citable the whole time.

**That is the finding worth keeping from this correction**, more than the numbers: a
well-written negative result with an explicit do-not-re-litigate note did not survive four
days. It is a live datapoint for `capability-proposals:CAP-7` (make record decay detectable
so corrections travel) — the decay here was not a stale *fact*, it was a stale *warning*,
which no freshness check would flag. Anyone ranking `err_family` by count should be routed
to [[2026-08-15-tool-usage-investigation:TU-7]] before they publish.

What the 2026-08-20 pass adds beyond [[2026-08-15-tool-usage-investigation:TU-7]] is scale and a base rate: a detector-validation
pass over **840 matched errors — 74.5% of the 30-day error corpus**, joined to transcripts
by exact `(tool_name, input_json)` equality, measuring what actually happened after each
one. Friction rate by family, against a **27.0% corpus base rate**:

| err_family | n | friction rate | lift |
|---|---:|---:|---:|
| `il2_structural_edit` | 47 | 4.3% | **0.16x** |
| `il3_shell_on_source` | 119 | 13.4% | **0.50x** |
| `il1_read_overlaps_symbol` | 82 | 18.3% | 0.68x |
| `il3_pipe_to_trimmer` | 188 | 19.1% | **0.71x** |
| **`err_family IS NULL`** | 62 | **53.2%** | **1.97x** |
| `read_markdown_overflow_threshold` | 12 | 58.3% | 2.16x |

**Every Iron-Law gate is below base rate.** Median calls-to-recovery across the whole
corpus is **1**. So the gates are simultaneously the highest-volume *and* the healthiest
errors here, and the 96%-comply / 47%-re-offend split this entry treats as a tension reads
more dully: re-offence is real, frequent, and largely harmless. (The friction label is that
pass's own construct — retry of the same mistake, or >=3 calls to recover, or no recovery
within 25 calls. Absolute rates move with the threshold; the ordering does not.)

**Who commits them is not who this entry assumed.** 72.7% of calls and 68.3% of errors in
`usage.db` originate in dispatched **subagents**, filed under the parent's `cc_session_id`
with no column to separate them — and Iron-Law violations concentrate **75-88%** in those
subagents, which never receive the parent's injected guides. That is a *dispatch-briefing*
fix (Iron Law 6, measured), not a `source.md` slice edit.

**And this entry's own denominator is suspect.** 30.9% of rows (8,980/29,103) carry a
possibly-wrong `cc_session_id`, so every per-session figure above is a parent/subagent
blend. Filed as
`docs/issues/archive/2026-08-20-telemetry-session-id-frozen-while-the-ledger-re-keys-per-call.md`.

**What survives:** fix (1) — have the gate echo the rewritten command — is still cheap,
still costs no slice budget, and still targets the repeat-within-5-minutes path. **What is
withdrawn:** fix (2). Do not spend 1900-char slice budget aiming at the corpus's healthiest
class. The priority queue for *new* gate authoring is `err_family IS NULL`, whose largest
member is the worktree/activate write block at 22 hits — see [[2026-11-25-t-26-grepping-transcripts-for-friction-is-a-wrong-tool:T-26]] and
`docs/issues/archive/2026-08-20-largest-unclassified-error-is-the-worktree-activate-write-block.md`
(fixed in `4c7608ee`: 69 of 73 classified — though note the NULL bucket turned out **not** to
be high-friction either, so this was taxonomy hygiene rather than the priority queue this
entry called it).

#### Confirmation 2026-09-28 — six repeats in one session, each recovered in one call

Session `82cff72e` hit `il3_pipe_to_trimmer` six times. Three were `git diff … | grep`, then `file-provenance.py … | head`, `pytest … | tail -1` and `git diff -U0 … | grep | grep -v`. The last two came while a task to record this very habit was open. Every refusal echoed the corrected form of the command it rejected, so fix (1) above has landed. Every one recovered on the next call, by running bare or by redirecting to a file under the job's tmp directory.

This is a denominator, not a new gap. It matches [[2026-08-15-tool-usage-investigation:TU-7]]'s reading (frequent, harmless re-offence) and this entry's diagnosis that the shape is recomposed at compose time, after the rule has been read. It earns no T-N row under § *Scope and methodology*: a pipe shape is a composition mistake with the right tool, not a tool-selection gap.
