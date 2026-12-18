---
kind: entry
status: wontfix
title: No skill teaches an agent what the boxes are, which templates exist, and how to list, open and read the hot view
tags:
- box-skill
- hooks
closed: 2026-12-18
created: 2026-11-28
entry_kind: friction
friction_kind: discoverability
log:
- '2026-11-28 inbox created codescout:b1974e03-2885-488c-90f1-3dca296e4b17'
- '2026-12-18 inbox -> wontfix codescout:53442150-b8fe-42da-8e11-5db8672645c2'
severity: low
status_since: 2026-12-18
tool: codescout box
---

**Observed:** In a downstream repository (extended-crawler), the user asked "do we have a box for ADR". Neither the user nor the agent knew which boxes codescout offers. The agent needed five calls (`workspace activate`, `tree docs/boxes`, `tree` glob for adr, `codescout box`, `ToolSearch` for the deferred codescout tools) to answer "no". To make one, it then read the codescout repository itself: its `knowledge/adr` collection, its design spec and its template. Nothing a session loads says what a box is, which boxes and templates exist (`constitution`, `issues`, `runtime`, `worklog` built in; `adr` only as a repository template in codescout), or how to list, open and read a hot view.

**Expected:** A skill that teaches an agent the box model: what a box, a collection and a template are; how to reach them (`codescout box`, `codescout box <key>`, `list`, `show`, `find`); how to read the hot view; and how to make one (`codescout box new <template> <box>/<collection>`, with the template folder `.codescout/box/templates/<name>/` and the `.gitignore` trap on `.codescout/*`).

**Gap today:** `get_guide("box")` exists, but the agent did not call it, and the SessionStart text names only a hot view and a pointer. The `adr` template is not built in, so a downstream repository cannot make an ADR box without copying a file from the codescout checkout.

**Suggested fix (not decided):** a box skill, loaded by the companion hook or named in the SessionStart banner. Possibly also the `adr` template as a built-in.

**Recovery sample:** this one session only (2026-11-28). It is an observation, not a measurement. It stays in `inbox` until a measurement exists.

**Measured 2026-12-16, this repository, last 14 days (Claude Code transcripts of four profiles and `usage.db`):**

- Use is not low. Interactive sessions with 20 or more tool calls (n=68): a `codescout box` call in 93%, `find` 78%, index view opened 74%, `get_guide("box")` 13%.
- The operator typed "box" in 58 of 81 interactive sessions. In the other 23 (short ones), 26% made a box call other than scratch.
- Subagents (n=1456): 56% call a box, 3% open the index view.
- No surface read (server Project map, SessionStart block, `get_guide("box")`, CLAUDE.md) lists every box with what it takes. The index view did, but dropped whole boxes at its byte cap: [[2026-12-16-codescout-box-the-index-view-drops-whole-boxes-at-its-4000]].
- Not measured: whether agents pick the right box, Codex and agy sessions, the subagent start text.

A skill is not supported by this: the guide an agent can already load was asked for in 9 of 81 sessions.

## Closed

Triage 2026-12-18: the entry's own 2026-12-16 measurement (93% of interactive sessions call box) concludes that a skill is not supported; adr is a built-in template now (box help new).
