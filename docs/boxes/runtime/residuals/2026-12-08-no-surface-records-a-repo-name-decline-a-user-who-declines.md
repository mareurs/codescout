---
kind: entry
status: done
title: 'No surface records a repo-name decline: a user who declines to name the repo is nudged at every activation'
closed: 2026-12-13
created: 2026-12-08
direction: memory-and-surface
entry_kind: residual
log:
- '2026-12-08 open created codescout:0e605d6d-986a-4cca-a9c9-899cdfc9a34c'
- '2026-12-13 open -> done codescout:7b72cbf1-39c2-4d0c-844c-d4d81f0705a3'
source: four-tools-leave-final-review
status_since: 2026-12-13
---

**What is open:** Branch four-tools-leave (plan docs/superpowers/plans/2026-12-08-four-mcp-tools-leave-the-surface.md, ruling R10) deleted the `onboarding` MCP tool's repo-name dialog, and with it `remember_decline`, the only writer of the `repo_name_declined = true` marker. The marker is still read (`repo_name_declined_at`, src/tools/onboarding.rs; `activation_omits_the_note_after_a_decline` in src/config/tests.rs pins that a marker silences the activation note). `codescout onboard` has `--repo-name NAME` but no way to decline, so a project whose user does not want a repo name gets the `repo_name_unconfirmed` note at every activation.

**What would close it:** a decision. Either `codescout onboard` gains a way to record the decline (a flag, or `--repo-name` with an explicit none), or the decline goes entirely (the reader, the marker, `DECLINED_REMEMBERED_INSTRUCTION`) and the nudge is accepted.

## Closed

Ruling 2026-12-13: neither of the two options in "what would close it". No flag is added to `codescout onboard`, and the marker stays.

The marker key `repo_name_declined` is a `[project]` field that the reader honours (`repo_name_note`, `src/tools/config/mod.rs`; `repo_name_declined_at`, `src/tools/onboarding.rs`). The protected-files guard refuses a tool write only when it changes `[security]` (`src/config/protected_files.rs`), so an agent can write the key with `edit_file`. What was missing was a name for it in the text that nags. Both "confirm the repo name" instructions now end with `DECLINE_WAY_OUT`: "If the user declines, add `repo_name_declined = true` under `[project]` in .codescout/project.toml, and nobody asks again." One model, one method (IRON LAW 1), no new flag.

Done in d4861c2b2, with two tests that failed first (`the_note_names_how_to_decline_and_doing_it_silences_the_note`, `the_unconfirmed_block_names_how_to_decline`). The cost is one sentence of about 25 words in a note that appears only while a repo has no name.
