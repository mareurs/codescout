---
kind: entry
status: open
title: 'The workspace onboarding ships two flows that disagree: the printed steps and onboarding-prompt.md'
created: 2026-12-26
entry_kind: bug
log:
- '2026-12-26 open created codescout:59df1e7e-f75a-4a41-b086-16e868a5d3b5'
severity: med
status_since: 2026-12-26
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
