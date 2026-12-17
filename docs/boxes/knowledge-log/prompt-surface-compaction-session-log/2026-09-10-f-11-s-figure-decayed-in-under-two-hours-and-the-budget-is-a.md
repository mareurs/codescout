---
kind: entry
status: promoted
title: F-11's figure decayed in under two hours, and the budget is a ratchet rather than the post-collapse ceiling I called it
closed: 2026-12-17
created: 2026-09-10
entry_kind: friction
log:
- '2026-12-17 open -> promoted codescout:28c74d07-82b2-4a16-82e4-2beddb82a7ad'
status_since: 2026-12-17
---

## F-12 — F-11's figure decayed in under two hours, and the budget is a ratchet rather than the post-collapse ceiling I called it

**Observed:** `F-11` was written 2026-09-09 with `TOTAL 57296` and the line *"budget 57296,
headroom 0"*. Re-measured after a rebuild the following morning — **under two hours of working
time later** — the surface is **56485**. Nothing went red. Both instruments simply returned the
new value and agreed with each other, exactly as they had agreed on the old one.

**Cause — `2735df73`, corrected 2026-09-10 after this entry was written.** The −811 chars are
**entirely in `schema`** (49479 → 48668); `desc` (7060) and `annot` (757) are unchanged to the byte.
That localisation was right and the SHA was wrong: the cause is `2735df73`, *"fix(schemas): drop
the API-illegal top-level `anyOf` from seven tools"*, which also performed the ratchet
(`TOOL_SURFACE_CHAR_BUDGET` 57296 → 56485) this entry is named for — so the commit that moved the
number is itself an instance of the finding. Reported by `b0b9bc40`, its author, and verified here.

**The 811 bytes were never padding.** A top-level `oneOf`/`allOf`/`anyOf` is rejected by the
Anthropic Messages API, so Claude Code drops the whole tool client-side rather than 400 the
request: seven path-taking tools were **unreachable for eight days behind four green schema
gates**. The write-up is
`docs/issues/archive/2026-09-10-seven-tools-carried-an-api-illegal-top-level-anyof-and-were-dropped-client-side.md`
(patch-id `f306405970ed6ad23a5b494e6e560acef34f8cd8`). Read alongside `F-11`: a surface *shrinking*
is not evidence of trimming, and this shrink bought seven tools back.

**How the mis-attribution happened, which is worth more than the correction.** Two mechanisms, and
only the first was outside my reach. **(1)** On a shared checkout the author's edits were sitting
**uncommitted in the working tree** when the binaries were built (09:56/09:58); `cargo test`
compiled them while `git log` showed only committed history, and `2735df73` was not committed until
**10:07:38**. Field-localisation plus the newest plausible commit subject is a sound-looking
inference that **cannot see another session's dirty tree**. **(2)** The half that was mine: a later
command in the same session listed the unpushed set and `2735df73` appeared in my own output, with
a subject naming schemas explicitly. I had formed the attribution before that evidence existed and
**did not revisit it when it arrived** — the reading was correct when made and I never re-derived
it. My first theory for (1) was that the pathspec `src/**/*.rs` had been too narrow; that is
**falsified** — it matches `2735df73`'s files.

**So the rule this entry now carries:** on a shared checkout, a measurement taken from a BUILD and
an attribution taken from `git log` are readings of two different trees, and **neither output
carries the tree it read** (that sharper form is `b0b9bc40`'s; mine said only that nothing in
either output says so, which names the absence without naming what is absent).

**This is an instance of an existing law, not a new one — and it is the case where that law's
remedy fails.** `CLAUDE.md` § *Testing Discipline* already requires a count to arrive with its
**instant** and its **tree**, names the mechanism as *"a sweep in flight makes the worktree and
HEAD disagree"*, and prescribes `git grep <pattern> HEAD` because naming the tree is cheaper than
stamping the moment. Here the two disagreeing readers are not two sessions but one session's two
instruments — the build read the worktree, `git log` read HEAD — and **the prescribed remedy is
unavailable**: pinning to `HEAD` cannot name the tree that was measured, because the bytes
measured were uncommitted and in `HEAD` nowhere. The tree half is the one a stamp cannot buy, and
a build of a dirty tree is where it cannot be bought at all.

Attribute from the diff, or ask the author — or, at minimum, re-derive the attribution at write
time rather than at measure time, which is the only one of the three that was available to me
here and the one I skipped.

**The correction to `F-11`, which is the part worth keeping.** `F-11` reported *"budget 57296,
headroom 0"* and glossed it as a design choice: *"the ceiling was set to the post-collapse total,
so the next parameter added to any tool reds the gate."* The gate now reads **`budget 56485,
headroom 0`**. The ceiling was not set once at the collapse — it is a **RATCHET**, re-set to the
new total whenever the surface shrinks, so `headroom 0` is the standing invariant rather than a
transient state anyone should read as news. The *form* of `F-11`'s claim survives (the next
addition still reds the gate); the reasoning under it was wrong, and a reader who took the
"post-collapse ceiling" framing would expect the number to hold and be surprised twice — once by
the decay, once by the budget having followed it down.

**`W-18` re-verified and HELD, including its premise.** Release and debug are identical again —
21 tools, 56485, matching on all six dimensions — so build-invariance survived a rebuild that
moved the surface. Its premise was re-checked rather than assumed: the live `target/release`
binary still carries `server-stack` and `local-embed` (72 and 7 matching strings), despite
shrinking **64.6 MB → 4.6 MB**. **The cause of that size change was NOT determined and is not
claimed here** — only that it is not a loss of the two features `W-18` depends on.

**What this establishes about the class, and it is the reason for the entry.** `F-11` carried two
independently-derived instruments agreeing to the byte, and that agreement bought **nothing**
against decay. Agreement is *synchronic* — it says two readers of the same surface concur at one
instant. Decay is *diachronic*. When the surface moved, both instruments moved with it and agreed
just as strongly on the new number, so the very property that made the figure trustworthy is the
property that guarantees its staleness is silent. **A corroborated number is not a durable one**,
and this ledger now holds a measured interval for how fast: under two hours, one commit, no alarm.

**What this does not establish.** Not that `F-11` should be edited — it is a dated observation and
its `**Valid:**` field is doing its job. Not that the ratchet is wrong; re-setting a ceiling to a
new floor is a defensible design and this entry takes no position on it. **The original
attribution of the 811 chars to `b057cc6d` was WRONG and is corrected above** — the hedge this
paragraph carried (*"strong, but not the same as having diffed the schema before and after"*) was
load-bearing and is the only reason the claim was not stated flatly.

**Valid:** dated 2026-09-10

**Rests on:** `scripts/probe_tool_surface.py` and `src/server.rs`'s `tool_surface_report_lengths`,
both re-run 2026-09-10 against both binaries; `2735df73` for the cause and for the ratchet, with
its bug file and patch-id above (`b057cc6d` appears here only as the SHA this entry originally and
wrongly named);
`prompt-surface-compaction-session-log:F-11` for the superseded figure and the corrected gloss;
`prompt-surface-compaction-session-log:W-18` for the build-invariance claim this re-confirms.

**Index row:** | F-12 | 2026-09-10 | med | prompt-surface | open | `F-11`'s 57296 decayed to 56485 in under two hours with no alarm — two agreeing instruments protect a number synchronically and not against decay; and the budget is a RATCHET re-set to each new total, not the post-collapse ceiling `F-11` called it |

## Closed

**Promoted to:** docs/conventions/testing-discipline.md
