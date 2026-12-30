---
kind: entry
status: in-force
title: Conventions
anchors:
- docs/boxes/knowledge/adr/2026-11-23-a-tool-repairs-an-input-with-one-correct-reading-runs-it-and.md sha256:b80040f4fdc2049e637dc05b1cf83c876102b36ea5a9e74095cd4973b478c9ee
- docs/PROGRESSIVE_DISCOVERABILITY.md sha256:3bb2521e9e18f622d510b0f98cccaca536326332041c9912837922f044b830e3
- docs/conventions/error-handling-derivations.md sha256:b587228b078ff6854118e3eea8b1f7e50c488cef464dba1a2399dae210497855
- docs/conventions/test-env-isolation.md sha256:5891367f5d8c1866cc9b9690da68363f6f9f72f95944f03783730b66416ae316
- docs/RELEASE.md#The gate runs once per release sha256:424d01f09e458d935065cb91401092b76634f1b4bd4640643699f196ad25b528
- src/prompts/README.md#Surfaces sha256:f3f3903b6b9f08ed6678aa0446a4312406c7112d3be447470b31a02d3c3f5882
- src/prompts/mod.rs#redesign_invariants/STATIC_SLICE_CHAR_BUDGET sha256:0d6e1162eb12733b9616a87c6f93807e63e85aba58ebbef0a4d0b8f282879346
- src/prompts/mod.rs#CLIENT_INSTRUCTIONS_CHAR_LIMIT sha256:c3b50b02933bcd1e4b7ec57307f93de1716dc22129d53a533ff4125ad11ab662
- src/tools/core/types.rs#annotate_write_path sha256:3d07145a710bb4c5d6ea505b3e14258a2584559c5a29a00b723646d99373dd10
- src/tools/write_report.rs sha256:94859a655e8c7423f7dcf1c5e145eaba034cc911ea779fe602896dbdacdde880
created: 2026-12-21
entry_kind: memory
log:
- '2026-12-21 in-force created codescout:986e20a8-71f3-4d22-b814-26b1e187157d'
- '2026-12-21 in-force confirmed codescout:986e20a8-71f3-4d22-b814-26b1e187157d'
- '2026-12-23 in-force confirmed codescout:9bb52739-139c-415c-b94d-93334dcc2d2c'
- '2026-12-24 in-force confirmed codescout:9bb52739-139c-415c-b94d-93334dcc2d2c'
- '2026-12-25 in-force confirmed codescout:9bb52739-139c-415c-b94d-93334dcc2d2c'
- '2026-12-26 in-force confirmed codescout:59df1e7e-f75a-4a41-b086-16e868a5d3b5'
- '2026-12-27 in-force confirmed codescout:59df1e7e-f75a-4a41-b086-16e868a5d3b5'
- '2026-12-30 in-force confirmed codescout:2b4fdfa8-f64d-49b9-8a2d-6b2c7c98a6ab'
revisit_by: 2027-03-21
status_since: 2026-12-30
---

## Pre-Commit Requirements

Which tests run before a commit, and when the full `./scripts/gate.sh` runs: CLAUDE.md § Development Commands. The order of its Cargo commands is load-bearing. The commands, their order and why: `codescout box knowledge/reference show the-pre-commit-gate-how-gate-sh-runs-and-why-the-order-of`. Full evidence and measurements: `docs/conventions/gate-ordering.md`.
## Error Handling

- `RecoverableError` for expected, input-driven failures → `isError: false` (sibling calls survive)
- `anyhow::bail!` for genuine tool failures → `isError: true` (fatal)
- Write tools return `json!("ok")`, which `annotate_write_path` (`src/tools/core/types.rs`) promotes to `{"status":"ok", "abs_path"|"rel_path": …}` naming the path written — never echo content back. Reserve richer responses only for genuinely new info (e.g. LSP diagnostics after a write). The writers of file content (`create_file`, `edit_file`, `edit_code` replace/insert/remove) also answer `lines` (post-write ranges) and `checked` (the checks that ran and passed), set through `tools::write_report::annotate`; a new success path of those tools must go through it.
- The full decision tree: `docs/conventions/error-handling-derivations.md`

## Repair-and-Continue Input Handling

When a tool can **deterministically** infer intent from a malformed input, repair it, execute, return the result, and attach an advisory `corrections` note — do NOT return `RecoverableError`. Every `RecoverableError` forces a retry = a second LLM call; repairing saves it. Reserve `RecoverableError` for input that is genuinely missing or ambiguous.

- **Repair + note** (exactly one correct reading): synonym (`file_path`/`relative_path`/`file`→`path`, `regex`/`query`→`pattern`), mechanical shape inversion (`{op:{field,value}}`→`{field:{op:value}}`), coercible scalar.
- **Error + teaching hint** (never guess): absent input ("no implicit current file"), unknown-not-op field, uncoercible/ambiguous value.
- **Writes get a higher bar than reads:** accept an *explicit* write target; never auto-*guess* one (a wrong guess on a write is unrecoverable).
- Repair at the tool's input boundary; keep core validators strict (defense-in-depth). Notes ride only on object-shaped responses: a `json!("ok")` write that `annotate_write_path` promotes to an object (`create_file`, `edit_file`) carries the note; a `json!("ok")` answer left bare repairs silently.
- Helpers: `crate::fs::PATH_PARAM_ALIASES`, `require_str_param_or_hint`, `filter::repair_inverted_leaves`. Full rationale: ADR `docs/boxes/knowledge/adr/2026-11-23-a-tool-repairs-an-input-with-one-correct-reading-runs-it-and.md`. No prompt-surface change needed — the correction note is self-describing at the moment of the mistake.

## MCP Entry Point

`call_content()` is the MCP entry point — it routes a large result to the `@tool_*` output buffer.
Do NOT call `call()` directly from `ServerHandler`; it bypasses buffer routing.

## Progressive Disclosure

Every tool defaults to compact/exploring output. Full bodies only with `detail_level: "full"`.
A write tool answers with an acknowledgement or operation metadata, and never echoes the file contents.
Overflow → actionable hint + `by_file` distribution map, never truncated garbage.
See `docs/PROGRESSIVE_DISCOVERABILITY.md` before adding or modifying any tool.

## Agent-Agnostic Design

codescout serves multiple agents (Claude Code, GitHub Copilot, Cursor and any MCP-capable agent, as the README says). The server must be **self-contained** — its gate logic, error messages, and instructions must guide any MCP client to the right tool without relying on external hooks:

- Error hints name codescout tools (`edit_code`, `grep`), never host tools (`Edit`, `Write`) — the LLM must never be nudged to sidestep codescout via native file editing.
- The companion plugin (`codescout-companion`) adds Claude-Code-specific enforcement (PreToolUse hooks), but the server itself must not depend on it.
- Project workflows, standards, and artifacts live in the repo (`docs/…`, `CLAUDE.md`), NOT in `claude-plugins/`. Plugin content is a thin UX wrapper over repo-resident source of truth — a non-CC client must never be locked out. When in doubt: would a Copilot user lose access? Then it belongs in the repo.

## Environment-Agnostic Tuning — never ship a measured constant as a default

A number we measured is an observation about our setup, never a default for a user's model, hardware or corpus. Prefer a scale-free form. When a constant is unavoidable, default it to inert and make the active value opt-in. Label every measured value with what it was measured on. The three classes of constant, the calibration probe and the worked examples: `codescout box knowledge/reference show environment-agnostic-tuning-never-ship-a-measured-constant`.

## Testing Patterns

Never write a test that mutates the environment: `EnvGuard` and `#[serial]` are banned (`docs/conventions/test-env-isolation.md`). Read the env once at the edge into a struct, and test the decision as a pure function. The cache-invalidation sandwich, the exemplars and the fixture rule: `codescout box knowledge/reference show testing-patterns-the-cache-invalidation-sandwich-no-env`.

## Prompt Surface Consistency

Any tool rename, addition, or behavior change requires updating all the prompt surfaces: the `server_instructions` and `onboarding_prompt` slices of `src/prompts/source.md`, `build_system_prompt_draft()`, and `.codescout/system-prompt.md` (`src/prompts/README.md` § Surfaces).
The build-time test `prompt_surfaces_reference_only_real_tools` catches stale tool names; `claude_md_contains_no_deprecated_tool_names` guards `CLAUDE.md`.
No surface carries a version: the `onboarding_prompt` slice is returned fresh by each `codescout onboard` run.
The static slice cap is **1900 characters** (`STATIC_SLICE_CHAR_BUDGET`), below the measured 2048-**char** client cliff (`CLIENT_INSTRUCTIONS_CHAR_LIMIT`, `src/prompts/mod.rs`). Count characters, not bytes — the old rule said "2200 bytes", which was both the wrong unit and above the cliff it existed to protect, and stayed green for months. Never raise it; move content to a `get_guide(topic)` **and wire the topic's trigger**. Full operational detail (verify-slice hazard) + the writing style guide live in `src/prompts/README.md`.


## Bug Tracking

Every noticed bug is one entry of the bugs box: `codescout box bugs` shows the open view and how to add one, and `codescout box bugs find "<words>"` searches first; the box readme holds the entry rules. Bugs filed before 2026-11-22 stay files in `docs/issues/`.

## Commit Style

Conventional commits: `feat`, `fix`, `docs`, `chore`, `refactor`, `test`.
Subject: imperative, ≤72 chars.
**Pass the body through `git commit -F <file>`, never an inline `-m`.** Backticks inside a double-quoted `-m` are live **command substitution** — and this project's style puts backticks on every branch, tool, path, and memory topic it names. Measured 2026-08-07 (F-16): `` `conventions` `` in a `-m` body ran `conventions`, printed `command not found`, and interpolated the empty result, so the word vanished from the message while `git commit` exited 0 and the push went out. The same construct would *execute* any command a message quotes for documentation. Write the message to a scratchpad file and `-F` it; the body is then never shell-interpreted. Cherry-pick to master after all checks pass + MCP verify.
Full release + ship procedures: `docs/RELEASE.md`. SHA-citation and cross-repo-prefix discipline: `codescout box laws show cherry-pick-sha-discipline` and `codescout box laws show cross-repo-commit-references`.

## Reaffirmed

2026-12-26: Checked against 8b8bec805. Changed: the pointer to the error-handling guide, which `get_guide` no longer serves. Anchors name symbols and sections, not whole files.

2026-12-30: the text on when the full gate runs is now a pointer to CLAUDE.md § Development Commands, the one place of that rule.
