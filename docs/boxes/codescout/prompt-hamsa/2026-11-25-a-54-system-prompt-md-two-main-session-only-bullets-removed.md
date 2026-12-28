---
kind: entry
status: open
title: 'A-54: system-prompt.md: two main-session-only bullets removed from the file injected into subagents'
created: 2026-11-25
entry_kind: audit
log:
- '2026-11-25 open created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-11-25
---

**Old id:** A-54

## A-54 — system-prompt.md: two main-session-only bullets removed from the file injected into subagents

**Valid:** dated 2026-11-21

**Symptom:** none observed. Move 4 of [[2026-11-25-a-52-server-instructions-the-line-subagents-inherit-these:A-52]] asked who `.codescout/system-prompt.md` reaches; the audit read the hook that injects it.

**Verified at the bytes:**

1. `subagent-guidance.mjs` appends the file verbatim (`d.CS_SYSTEM_PROMPT`) after the exploration protocol and the CODESCOUT RULES reminder.
2. In three subagent transcripts of this session the line "Subagents MUST restore the home project" occurs 3 times each, and the marker "Contents of .../CLAUDE.md" occurs 2 times each (its position was not checked). These transcripts predate commit `9d7ba63f6`, so they hold the older file; the `doc` bullet occurs 0 times in them.
3. Whether the main session receives the file is NOT verified. The server's Project Status block says "status trimmed: custom instructions".
4. The 30-minute rule is stated in `src/prompts/guides/progressive-disclosure.md` with the re-arm step. The live-binary line is only partly stated elsewhere: CLAUDE.md says "Release: `./scripts/rb.sh`, then `/mcp`", not that a dev build leaves the binary stale.

**Read-as-stranger gap:** to a subagent, the two bullets name actions it cannot take. It cannot run `/mcp`, and the hook says no end wake reaches it.

**Move:** deleted both bullets (commit `2acea844a`, 2 lines). `cargo test --lib prompt_surfaces`: 5 passed. The anchors of `architecture`, `conventions` and `gotchas` hold this path's new hash only. A first `memory(action="reviewed")` call re-hashed EVERY anchored path of those topics (`src/server.rs`, `source.md`, `types.rs`, `agent/mod.rs`, `CLAUDE.md`, `anchors.rs`, `RELEASE.md`, `onboarding.rs`), which claims a review that did not happen. The three files were restored from HEAD and only this path's hash line was set, so the staleness signal of the other paths stays.

**Eval status:** absent (N=0). No observation window is scheduled. Deletion burden (P-4): after 10 or more subagent sessions on this text, none shows a background-job poll past the watcher limit or a dev build expected to change the live binary. The limit was 30 minutes when this was written; it is 120 minutes since codescout-companion 1.30.8 (2026-12-28).

**Prediction:** subagent behaviour does not change. A subagent transcript that polls or sleeps on a background job, or expects a dev build to refresh the live binary, falsifies it.

**Confidence:** low (N=0). The gain is small (2 of 9 Project Rules bullets).

**Outcome:** empty.
