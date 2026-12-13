---
kind: entry
status: current
title: The onboarding agent reads onboarding_prompt, in the response of a one-project onboarding
created: 2026-12-13
entry_kind: surface
log:
- '2026-12-13 current created codescout:7b72cbf1-39c2-4d0c-844c-d4d81f0705a3'
reader: an agent that onboards a project
status_since: 2026-12-13
anchors:
- src/prompts/mod.rs#build_onboarding_prompt sha256:d6795a3d95aa20789308084b10414d828705ebbad2b2baa46489407ce50b9bd0
- src/prompts/source.md#Memories sha256:2cfd3409209f7b9a2f9afe4a2d8d0f4d0236c8d924d0109e5b4b92e4203cb943
- src/prompts/source.md#Ask the user sha256:91082105b3cc9f2913eb788785f78dca8517bc0d4de1d2389a3cd6ee438fa851
- src/prompts/source.md#What the response carries sha256:9f89e253632b86b9443deb0160f76476333cd31949f45c2f477e8583d37eb628
- src/prompts/source.md#Finish sha256:4772a296b9fa35d1fdd092c49e1a35dba7103de9862053a76253daf1b4096864
---

**When:** once, when a project is onboarded: `perform_full_onboarding` builds it and puts it in its response (`src/tools/onboarding.rs:1530-1545`). A workspace of more than one project gets `workspace_onboarding_prompt.md` instead (`src/prompts/mod.rs:1041-1045`).
**Fed by:** the `onboarding_prompt` slice of `src/prompts/source.md` (lines 33-80), cut out at build time into `RAW_ONBOARDING_PROMPT` (`src/prompts/mod.rs:998`), then `build_onboarding_prompt` (`src/prompts/mod.rs:1038`) appends the gathered data: languages, top-level structure, key files, CI files, entry points, test directories and the index state. The response also carries `repo_name`, `embedding_choice`, `gitignore_commit` and `gitignore_note`.
**Holds / Must not hold:** holds the two memories to write (`development-commands`, `gotchas`), what to ask the user, what the response fields mean and the finish steps. Must not name a flag that `codescout onboard` does not accept, nor a removed onboarding parameter (guarded by `server::tests::no_prompt_surface_names_a_removed_onboarding_parameter`). Must not tell the agent to write `.codescout/system-prompt.md` unless the user gave rules.
