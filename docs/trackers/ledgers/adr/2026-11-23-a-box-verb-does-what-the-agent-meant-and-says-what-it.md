---
kind: entry
status: accepted
title: A box verb does what the agent meant and says what it understood; it refuses only for input it cannot read or a write it cannot undo
confidence: high
created: 2026-11-23
entry_kind: decision
log:
- '2026-11-23 accepted created codescout:bdaf3063-bde1-42ae-a2a6-feea17ba84c3'
source: operator, 2026-11-23, in the session that closed the box residuals
status_since: 2026-11-23
---

**Decision:** A `codescout box` verb that can tell what the agent meant does it, and says in one `note:` line what it understood. It refuses (exit 2, nothing written) in two cases only: it cannot tell what was meant (an input it needs is absent, or two readings are equally likely), or a write would be wrong and could not be undone if its reading were wrong. On a read, an argument it does not know, an argument given twice, a flag that belongs to another mode and a value out of range are not reasons to stop: the verb ignores or fixes them, answers, and notes what it did. A read that finds nothing answers with the scope it searched and exits 0; it is not a refusal.

**Scope:** The arguments and states of the core verbs of every box (`list`, `show`, `find`, `add`, `edit`, `close`, `now`, `reaffirm`, `supersede`, `promote`, `end`, `check`, `timeline`, `decisions`), the key-less root verbs, `new` and `flush`. It extends [[2026-11-23-a-tool-repairs-an-input-with-one-correct-reading-runs-it-and]], which holds for the MCP tools and keeps an unknown or ambiguous input as an error; the design `docs/superpowers/specs/2026-11-20-flexible-doors-design.md` left the box verbs out of its step one. Not covered: a refusal that protects data (a write over another session's staged paths, a path outside the repository, a closed entry changed in the wrong way), and the structural refusals of the dispatcher.

**Context:** Operator, 2026-11-23: "we must be super lenient on simple things; we should embrace non-determinism, and the harness should help and not force when it can". Every refusal makes the agent retry, and the retry is a second full inference ([[2026-11-23-a-tool-repairs-an-input-with-one-correct-reading-runs-it-and]], Context). The review of the box core left a list of refusals that stop a call whose meaning was clear: `find --limit 3 retries` (a limit the text search does not use), `find --meaning=retries` (the query in the form of a flag), `show a b`, `list foo`, `--tag` given twice. A fix of the last of them (`e952f169c`) made the refusal longer, and the operator pointed out that the refusal should not exist.

**Alternatives considered:**
- A better hint on each refusal (what `e952f169c` did for `find`). Lost: the agent still pays the retry.
- A `--lenient` flag or a strict mode. Lost: a second way to do one job, and an agent does not know to pass it.
- Leniency only for the cases measured in `usage.db`. Lost: the box CLI is new and its rows are few; the principle is cheaper to state once than to measure per verb.

**Consequences:** Now easier: one call answers; the `note:` line teaches the right form at the moment of the mistake. Now harder: a test that pinned a refusal pins an answer and a note instead; every render path (text and `--json`) carries the notes; a repair must be deterministic, or "save a call" becomes "do the wrong thing" (the bar for a write is higher than for a read, as in the decision this one extends). Exit codes keep their contract: 2 is a refusal and nothing was written; 1 is a failure after a write.

**Revisit-when:** A usage row or a session shows an agent that acted on a wrong reading of a repaired input: tighten that case to a refusal and name it here.

**Unanchored:** the verbs are being changed phase by phase (reads first, then writes, then the root verbs); the anchors are added when the last phase lands.
