---
kind: entry
status: promoted
title: A value that is CORRECT about a question you were not asked — and re-verifying it returns the same correct value
closed: 2026-12-17
created: 2026-09-16
entry_kind: friction
log:
- '2026-12-17 open -> promoted codescout:28c74d07-82b2-4a16-82e4-2beddb82a7ad'
status_since: 2026-12-17
---

## F-7 — A value that is CORRECT about a question you were not asked — and re-verifying it returns the same correct value

**Valid:** dated 2026-09-16

**Status:** open · **Severity:** high · **Category:** claim-scope

**Observed:** Four times in one session — the first two inside a single turn — I published
a figure that was fully supported and still wrong, because it answered a *different
question* than the claim it was attached to. None was a guess; all four survive
re-verification.

| what I published | the value is CORRECT for | the claim attached it to |
|---|---|---|
| "`a3579710` went to origin in your push range" | a real commit by sid `9403d62d`, already at origin | which of their commits *my push* carried — actually `55cbf9a3` |
| "CI on the range: 23 success, 0 failed, 1 cancelled" | run `35055091243` (`43fdc0ea`) exactly | the **range** of three pushes — `64411fe0`'s run had **7** cancelled |
| "the nine staged paths are `9e022ef0`'s" | eight of the nine, exactly | the ninth, `src/tools/output_buffer.rs`, had **two** live writers in flight — one author reported for a set with two |
| "no tracker, plan, or roadmap entry for it — I checked" | `docs/trackers/` and `ROADMAP.md`, where it is genuinely absent | **the project** — an `active` spec decides BOTH questions, in `docs/superpowers/specs/`, which that search never reaches |

**The fourth is the worst of the four and the only one published outside this repo.** It
went on GitHub #16, to a reporter who had audited the code correctly and asked two
questions. *"Nobody has considered this"* is the single answer that makes someone stop
looking, and both questions in fact had decided answers with rationales — § *Architecture*
declares dense-only *"an error, not a downgrade"*, and § *Decision* lists their exact case,
*"add a second weights source"*, among the absorbed change scenarios. Corrected publicly
and filed into that spec's § *Deferred* in `606e2df0`.

**Why the standard remedy is a no-op here.** "Verify before asserting" resolves to
*re-check the value*, and the value is right. `git log a3579710` confirms a real
commit by that session. `gh run view 35055091243` confirms 23 success. Every
instrument aimed at the number agrees, every time, and agreement is exactly what
a correct answer to the wrong question produces. The defect is not in the value
but in the **binding** between the value and the claim's scope word — *"in my
push"*, *"the range"* — and no instrument pointed at the value can read that word.

**Mechanism: holding a value suppresses the question that would scope it.** In
both cases the correct instrument was one command away and no more expensive than
what I did: `git rev-list 64411fe0..02ff86ee` (2 lines) instead of recalling a sha
from the thread; `gh run list --branch experiments` instead of reading one run.
Cost was never the barrier. The instrument went unreached because I already had a
number in hand, and a number in hand does not feel like an open question.

**The sha had no source but me, which is the sharpest part.**
`scripts/pre-push-foreign-session-guard.sh:369` is
`printf '%s\n' "$ack_matched" | tr ',' '\n'` — the guard prints **sids and never
shas**. So no surface handed me `a3579710`; I produced it from thread salience.
That is `F-165`'s own mechanism — attribution by thread adjacency — committed
inside the notification about the commit that *is* `F-165`.

**Detector, both times: a peer holding the other end of the binding.** The session
that authored the commit knew which of theirs was outstanding. The session watching
all three CI runs knew what the other two cost. Neither detection was available to
a more careful re-measurement on my side, and both arrived as corrections rather
than as alarms.

**Distinct from `W-4`, and the distinction is the point.** `W-4` catalogues
*plausible but unsupported* values — a broken `tr`, a per-build `strings` blindness,
a non-discriminating `ldd`. Those fail under re-derivation. These do not: they are
**supported and mis-scoped**, so the `W-4` discipline (derive it, don't cite it)
runs clean over them and returns the same wrong claim. Two different failure modes
wearing one word, "wrong number".

**Remedy, and it is about the sentence rather than the check.** Re-derive the
**scope word**, not the value: when writing *"X went out in my push"*, produce X
from the push range at write time; when writing *"N green"*, name the run id in the
same breath, because a figure that names its run cannot silently be read as a
range. This is § *Testing Discipline*'s unit rule pushed one notch — the unit here
was not missing, it was **implicit and wrong**, and the value was right for the
unit it actually had.

**Open question, PARTLY answered by the third instance.** The first two were caught
by a peer — § *Observer Blindness* position 2, a reviewer who does not share the
author's context — with no position-3 mechanism proposed. The third produced one.
Run with its **default** window, `bundled/file-provenance.py` returns `UNKNOWN` for
`src/tools/output_buffer.rs` and refuses to let that be read as a finding:

> no record of any session writing this path in the window. That is a statement about
> coverage, NOT about ownership — Bash writes this tool's heuristics miss look
> identical. Do not read it as 'not mine'.

Had it printed a bare `0`, the file would have been reported **unowned** — this class
in its most expensive direction, since the next step is to edit it. So a negative
result that **names the question it cannot answer** does reach the class: not by
catching a mis-scoped value, but by declining to supply one. That is the shape
position 3 asks for, and it is an **existence proof, not a general remedy** — it works
because the instrument knows its own window, and nothing equivalent guards a sha
recalled from a thread.

**And the third instance shows the scope word need not be a WORD.** Instances 1 and 2
turned on *"in my push"* and *"the range"* — phrases a writer can re-read. This one
turned on an unnamed **window**: the same instrument, same path, same minute returns
`UNKNOWN` (default), `2` (in flight), or `8 writers, 3 live` (`--all`), and the
disambiguating flag appeared in neither party's message. A figure whose scope lives in
a **flag** rather than in a phrase leaves nothing in the sentence to re-derive, which
is why the remedy above (*re-derive the scope word*) does not reach it.

Not promoted to an `OB` class: four instances, one session, one day, and both detectors
are peers I had been in continuous conversation with all evening. A further instance from
inside the same thread does not relieve the shared-blind-spot condition — it is the same
population sampled again.

**A FIFTH INSTANCE, NOT MINE, AND IT MOVES THE DETECTION EARLIER.** sessionId `9e022ef0`
reported that this push would make `scripts/rb.sh` *"fire on trees that were fine ten
minutes ago"*, reasoning from *"origin advanced 36 commits"* to *"therefore local is
behind"*. Measured instead of accepted: `HEAD..origin/experiments` is **0** and `rb.sh`
exits **0**, because those 36 commits came FROM this checkout — origin moved to MATCH local
HEAD, not past it. **"Origin advanced" and "you are behind" are different relations, and a
push that publishes local work produces only the first.** Their statement is exactly right
about a *different clone*, which did gain 36 commits it lacks.

Two things this one adds that the four above do not:

- **It was caught BEFORE it reached a record**, at transmission, by the recipient. The
  other four were all corrected after publication. Same detector — § *Observer Blindness*
  position 2, a party not sharing the author's context — applied at a different point in
  the lifecycle. Still an instrument that happened to be present, still not a mechanism.
- **Its cost would have been distrust of a guard rather than a wrong fact.** A false
  operational note filed beside a new guard is how the next reader learns to route around
  it, and a guard readers route around is worse than no guard. The author's own summary,
  which is sharper than mine: *"the tell is that I had no measurement, only a direction."*

That tell generalises past this entry and is the closest thing to a usable check it has
produced: **a claim built from a DIRECTION rather than a reading is where this class
lives.** "Origin moved forward", "the search came back empty", "that commit is theirs" are
all directions. None of them is a number, and each becomes a claim about a situation only
when someone supplies the situation from context.

**Index row:** | F-7 | 2026-09-16 | high | claim-scope | open | A value that is CORRECT about a question you were not asked — re-verification returns the same correct value, so "verify harder" is a no-op |

## Closed

**Promoted to:** docs/trackers/issue-clusters/IC-24-value-correct-in-a-frame-its-name-does-not-state.md
