---
kind: entry
status: promoted
title: 'Third today: the falsifier was in my own § E1, three sections below the claim it refutes'
closed: 2026-12-17
created: 2026-09-14
entry_kind: friction
log:
- '2026-12-17 open -> promoted codescout:28c74d07-82b2-4a16-82e4-2beddb82a7ad'
status_since: 2026-12-17
---

## F-12 — Third today: the falsifier was in my own § E1, three sections below the claim it refutes

**Valid:** dated 2026-09-14

**Observed:** third instance today of one shape, and this entry exists for the **consolidation**
rather than the instance — `F-8` and `F-11` are already here and were filed as unrelated.

My own bug file (`5b9e544f1882f56e`) framed the discrimination as classification: § Reproduction
contrasts *"`type: "generic"` → stderr in full"* with *"`type: "test"` → no stderr key"*. That is
true only **conditional on the summarizer being entered at all**, and the gate is
`needs_summary` — `(stdout.len() + stderr.len()) / 4 > MAX_INLINE_TOKENS`
(`src/tools/command_summary.rs:218`), i.e. combined output > 10_000 bytes. Classification chooses
*which* summarizer runs once that gate is crossed; it is not the gate.

**I named the gate myself, in the same file, three sections down.** § E1 reads: *"With `-- true`
**(no buffering)** the identical script returned its verdict inline."* The parenthetical is
correct and it is the explanatory variable — spent as an aside about the setup, while the
framing three sections above rested on something else. Corrected by sessionId `9403d62d`, who
also supplied the bound my own overreach needed: a narrowly filtered `cargo test --lib` stays
under the threshold and returns inline with stderr intact, so *"every `cargo test`"* was wrong
and *"every workspace-scale run"* is right.

**THE CONSOLIDATION BELOW IS RETRACTED — it grouped three mechanisms under one claim, and the
class already existed.** Both corrections from sessionId `9403d62d`, verified here before
accepting. Kept rather than deleted because the retraction is the entry's whole value now.

**Retraction 1 — only this entry is the class.** As filed:

| | the falsifier | where it was |
|---|---|---|
| `F-8` | the phrase spanned a wrapped line | `CLAUDE.md:215-216`, on screen |
| `F-11` | `2>&1` relabelled the stream | a comment 4 lines above the command |
| this | the gate is volume, not type | **my own § E1**, three sections below my framing |

Only the third row is *artifact-vs-itself*. `F-11`'s comment was **correct and consistent with
the code** — nothing contradicted anything; an explanatory variable went unconsulted. `F-8` is a
reading error, where no second part of the artifact disagreed with a first. My binding claim —
*"nothing forced a cross-read between two parts of one artifact"* — is true of all three only
because it is broad enough to be true of most mistakes, **which is the tell**. That is this
repo's own rule about slugs being claim-shaped and never topic-shaped, failing on an entry I
wrote while citing the ledger that states it.

**Retraction 2 — this is a CONFIRMATION of an existing class, not a candidate for a new one.**
`OB-12` (*a section that falsifies a sibling emits no signal, and the falsifying author is the
blind party*) and `OB-26` (*a bug file's § Summary asserts the mechanism its § Root cause
hedges, and running the reproduction is what licenses it*) both exist. `OB-26` is this almost
line for line, and **its § Who can see it predicted this exchange before it happened**: *"the
party who tries to FIX from the stated mechanism. Not a more careful reader — a reader with a
different job."* That is `9403d62d`, writing the fix from my stated mechanism, refuting it
within a day — which is also `OB-26`'s own measured pattern (*"each surfaced within a day"*).
So this is a **fourth instance, next day, different filer, predicted observer**, and it belongs
as a row on `OB-26` rather than as a new class. Per `CLAUDE.md` § *Testing Discipline*, a
confirming re-derivation gets published: it is a **denominator**, never a catch.

**Retraction 3, and it is the cheap one both of us missed.** Neither party grepped
`observer-blindness.md` before deriving a class from three instances. `CLAUDE.md` § *Observer
Blindness* position 3 says to grep `tests/`, `scripts/` and the docs for a population's name
before any campaign over it — **and a class is a campaign**. The duplicate was found only when
`9403d62d` went looking for one. Shared, not theirs.

**What survives as a mechanism note:** nothing in this repo reads two sections of one file
against each other — `audit_doc_refs` checks citations against the filesystem, `doctor` checks
records against the catalog, both artifact-vs-world. `OB-26` already names the better remedy and
it is template, not vigilance: § *Summary* states symptom and blast radius, and any mechanism
claim lives in § *Root cause* beside its confidence marker.

**Rests on:** `command_summary.rs:218` read at `13a36537`; the `F-8`/`F-11` rows as filed.

**Severity:** med — no wrong artifact shipped. Each was caught, two by a peer, within hours.

**Status:** mitigated — retracted in place above, with the surviving claim narrowed to this entry
alone and routed to `OB-26` as a confirming instance. The row on that tracker is the remaining
work.

**Index row:** | F-12 | 2026-09-14 | med | self-friction | mitigated | Third today: the falsifier was in my own § E1, three sections below the claim it refutes |

## Closed

**Promoted to:** docs/trackers/observer-blindness.md
