---
kind: entry
status: current
title: The onboarding agent reads onboarding_prompt, in the response of a one-project onboarding
anchors:
- src/prompts/mod.rs#build_onboarding_prompt sha256:fc9009c98b57e8043b3c9a348da5a17f146b007d0f5964a43aa9537a0452b465
- src/prompts/source.md sha256:6dd901b115a49b62f0dda697d475806f2ebf98d28bbc37789863f75fbb72b41b
created: 2026-12-13
entry_kind: surface
log:
- '2026-12-13 current created codescout:7b72cbf1-39c2-4d0c-844c-d4d81f0705a3'
- '2026-12-13 current confirmed codescout:7b72cbf1-39c2-4d0c-844c-d4d81f0705a3'
- '2026-12-13 current confirmed codescout:475155e2-5664-42bc-ae5e-c201e7800a13'
- '2026-12-14 edited:ships codescout:5096a360-12a5-4ffd-b225-3ed00704000f'
- '2026-12-27 current confirmed codescout:9bb52739-139c-415c-b94d-93334dcc2d2c'
reader: an agent that onboards a project
ships: all
status_since: 2026-12-27
---

**When:** once, when a project is onboarded: `perform_full_onboarding` builds it (`src/tools/onboarding.rs`) and puts it in the `instructions` field of its response, which `codescout onboard` prints on stdout (`src/cli/onboard.rs`). A workspace of more than one project uses the single workspace flow built by `src/prompts/builders.rs` (printed dispatch steps, per-project prompt files, and `onboarding-workspace-synthesis.md`).
**Fed by:** the `onboarding_prompt` slice of `src/prompts/source.md` (its `@seg` marker lines are stripped at build time), cut out at build time into `RAW_ONBOARDING_PROMPT` (`src/prompts/mod.rs`), then `build_onboarding_prompt` (`src/prompts/mod.rs`) appends the gathered data: languages, top-level structure, key files, CI files, entry points, test directories and the index state. The response also carries `repo_name`, `embedding_choice`, `gitignore_commit` and `gitignore_note`.
**Holds / Must not hold:** holds the two memories to write (`development-commands`, `gotchas`), what to ask the user, what the response fields mean and the finish steps. Must not name a flag that `codescout onboard` does not accept, nor a removed onboarding parameter (guarded by `server::tests::no_prompt_surface_names_a_removed_onboarding_parameter`). Must not tell the agent to write `.codescout/system-prompt.md` unless the user gave rules.

## Reaffirmed

2026-12-13: 2026-12-13: Anchored at the whole `src/prompts/source.md`, because the onboarding preamble and `## Gathered Project Data` sit under no heading that an anchor names, and `RAW_ONBOARDING_PROMPT` is an `include_str!` const.

2026-12-13: re-hashed: @seg markers added, text unchanged

2026-12-13: Re-read after 16 server_instructions segments of source.md moved into the box (Task 8, byte-neutral): no segment of the onboarding_prompt slice moved, so its text and this entry are unchanged; only the whole-file hash changed.

2026-12-27: Workspace onboarding now uses the single flow in builders.rs; workspace_onboarding_prompt.md removed.
