---
kind: entry
status: fixed
title: 'The workspace onboarding ships two flows that disagree: the printed steps and onboarding-prompt.md'
closed: 2026-12-27
created: 2026-12-26
entry_kind: bug
log:
- '2026-12-26 open created codescout:59df1e7e-f75a-4a41-b086-16e868a5d3b5'
- '2026-12-27 open -> landed codescout:9bb52739-139c-415c-b94d-93334dcc2d2c'
- '2026-12-27 landed -> fixed codescout:9bb52739-139c-415c-b94d-93334dcc2d2c'
severity: med
status_since: 2026-12-27
---

Seen 2026-12-26 in a real first run: a Sonnet subagent ran `codescout onboard` (binary of 32b1d3af8) in a sample workspace of a Rust crate and a Python service.

The response gives 3 or 4 steps (`build_workspace_instructions`), with one prompt file per project and one synthesis file. It also gives `prompt_path`, the file of `src/prompts/workspace_onboarding_prompt.md`, which says "this file is the complete flow" and has 6 phases. The two disagree:

- Memories per project: 3 in the project files; "6/6" in the final summary of the main file, whose Phase 4 aborts on fewer.
- A "root" project: the main file says "Do NOT spawn a root exploration subagent"; the steps list the root as a project, and its file says "Do NOT explore sibling projects" for a root that contains them.
- Length of a workspace memory: 40-80 lines in the template, 15-30 in the synthesis file.
- The final summary asks for "System prompt v<old> → v<new>"; nothing has a version.
- The main file names `memory-templates.md`, `onboarding_prompt.md` and `workspace_onboarding_prompt.md`; an agent in another repository cannot read them.

**Interim:** branch fix/onboard-workspace-first-run makes the steps say that they are the flow and that the main file is reference.

**Fix to decide:** keep one flow. The steps and their files are the shorter one; then the draft of the system prompt and the gathered data move to the synthesis file, and the main file with its segments in `context-engineering/composition` goes.

## Now

Fixed in `07cc8ce6a` and `d018ee2c0` (merged into `experiments` at `feb1a32aa`).

- Consolidated workspace onboarding onto one coherent flow: the printed steps (`build_workspace_instructions`), per-project prompt files (`onboarding-project-<id>.md`), and the workspace synthesis file (`onboarding-workspace-synthesis.md`), removing `src/prompts/workspace_onboarding_prompt.md`, `src/prompts/memory-templates.md`, their 31 exclusive composition fragment files (marked `dropped` along with 8 exclusive feature entries), and `prompt_path`/`sections` from workspace responses.
- Resolved all 5 contradictions: per-project prompts write 3 memories with explicit homes for commands (`project-overview`), domain terms (`project-overview`/`architecture`), and gotchas (`conventions`), matching `build_synthesis_prompt`; containing/root projects exclude listed nested member subdirectories while keeping their own source subdirectories; single consistent length guidance; no fake version string; zero codescout-repo-internal file names.
- Fenced `## System Prompt Draft` inside `onboarding-workspace-synthesis.md` (`fence_markdown_block`) so `read_file(..., heading="## System Prompt Draft")` resolves the complete draft without stopping at its H1, separated `## Optional: FEATURES.md`, surfaced each project's protected memories before writing in its own per-project prompt, and updated live docs (`onboarding-improvements.md`, `repo-architecture.md`, `module-structure-of-src...`, `context-map`).
- Verified: `676/676` targeted lib tests, `65/65` integration tests (`cli_onboard`, `prompt_text_in_the_box`, `doc_tool_refs`, `packaged_includes`, `build_rs_reads_its_own_tree`, `tool_reachability`), `49/49` Python composition tests (+ 17 subtests), `cargo clippy --lib --bins --tests` and `--no-default-features --lib --bins` (0 warnings), `rustfmt --check` clean, and `../claude-plugins` confirmed to have 0 references to removed fields.

## Fix provenance

- **SHA:** `07cc8ce6aeb62b732f584ac08c36f2e914a4a56f` (`experiments`)
- **patch-id:** `7507876b079aaec3eb187c3d5c236ac4be408efe`
- **SHA:** `d018ee2c0c8ddff576723b94075436441c5e1eab` (`experiments`)
- **patch-id:** `c3f6da6175b5c0fb4aa158946b5f6c9337e9becf`
