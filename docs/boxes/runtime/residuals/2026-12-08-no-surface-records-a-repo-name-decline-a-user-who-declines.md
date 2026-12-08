---
kind: entry
status: open
title: 'No surface records a repo-name decline: a user who declines to name the repo is nudged at every activation'
created: 2026-12-08
direction: memory-and-surface
entry_kind: residual
log:
- '2026-12-08 open created codescout:0e605d6d-986a-4cca-a9c9-899cdfc9a34c'
source: four-tools-leave-final-review
status_since: 2026-12-08
---

**What is open:** Branch four-tools-leave (plan docs/superpowers/plans/2026-12-08-four-mcp-tools-leave-the-surface.md, ruling R10) deleted the `onboarding` MCP tool's repo-name dialog, and with it `remember_decline`, the only writer of the `repo_name_declined = true` marker. The marker is still read (`repo_name_declined_at`, src/tools/onboarding.rs; `activation_omits_the_note_after_a_decline` in src/config/tests.rs pins that a marker silences the activation note). `codescout onboard` has `--repo-name NAME` but no way to decline, so a project whose user does not want a repo name gets the `repo_name_unconfirmed` note at every activation.

**What would close it:** a decision. Either `codescout onboard` gains a way to record the decline (a flag, or `--repo-name` with an explicit none), or the decline goes entirely (the reader, the marker, `DECLINED_REMEMBERED_INSTRUCTION`) and the nudge is accepted.
