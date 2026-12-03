---
kind: entry
status: fixed
title: 'The onboarding prompt states facts the code contradicts: model scope, opt.id, the recommended option, read_only activation'
anchors:
- src/prompts/source.md sha256:50d7f4ba7c764f0adcabb045c1554d9cd74048cfa3e37e6a5f84a391e7fd5b59
closed: 2026-12-03
created: 2026-12-01
entry_kind: bug
log:
- '2026-12-01 open created codescout:648b7f33-a105-4903-aafc-63966f8241ed'
- '2026-12-01 open -> landed codescout:anonymous'
- '2026-12-03 landed -> fixed codescout:648b7f33-a105-4903-aafc-63966f8241ed'
severity: medium
status_since: 2026-12-03
---

**Summary:** The onboarding and refresh prompts state things the code contradicts, so the subagent follows false instructions.

**Symptom (HEAD f52d89b11, verified by reading; the menu fields, the option order and the 136 lines also by a live run):**
- Phase 0 says the embedding model "is used by memory storage / recall only" and code search is configured through environment variables. `merge_embed_config` (`src/retrieval/config.rs:692`) reads `[embeddings].model` for code search too.
- The Phase 0 menu prints `{opt.id}`. The options JSON has `target` and `label`, and no `id`.
- Phase 0 says "Press Enter to accept [1]" as the recommended option. In a remote-only build option 1 is not the recommended one (see [[2026-12-01-onboarding-writes-a-hosted-embedding-model-nobody-chose]]).
- Preamble, epilogue and refresh prompt order `workspace(action="activate", path=".", read_only=false)`. The tool schema says `read_only` is "ignored; every activation is read-write", and `docs/architecture/companion-plugin.md` says to never brief a subagent to activate, because it changes shared state.
- A single-project prompt carries the 136-line "Workspace-Scope Memories" section.

**Reproduction:** `onboarding({})` in a fresh repository, read `.codescout/tmp/onboarding-prompt.md`.

**Root cause:** the slice has tests for tool names and headings, and none for claims about behaviour.

**Evidence:** quoted above.

**Fix:** not done; part of the onboarding refactor. The bump of `ONBOARDING_VERSION` follows.

**Resume:** fix the text with the refactor.

## Fix provenance

- **SHA:** `936debda1adcfc48c438a1173e066324b9fbaaf2` (`experiments`)
- **patch-id:** `600a423380a4e596e50fd7408dfdccaf047e91be`

## Closed

Fixed in `936debda1`. Checked 2026-12-03: no `opt.id`, "Press Enter" or `read_only` switch in the prompts; the commit added tests for these claims. No live onboarding run.
