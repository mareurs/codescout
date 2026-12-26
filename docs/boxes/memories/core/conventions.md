---
kind: entry
status: in-force
title: Conventions
anchors:
- CLAUDE.md sha256:e6cc951cd4d3d397f4017611fee0e68d66b390b5f1dde71cda0711b722947dc4
- docs/boxes/knowledge/adr/2026-11-23-a-tool-repairs-an-input-with-one-correct-reading-runs-it-and.md sha256:b80040f4fdc2049e637dc05b1cf83c876102b36ea5a9e74095cd4973b478c9ee
- src/tools/core/types.rs sha256:e4d1140f67bbc83d811b5b0f629f8db533bf8850be55bd09408f2b18e26966f5
- docs/PROGRESSIVE_DISCOVERABILITY.md sha256:3bb2521e9e18f622d510b0f98cccaca536326332041c9912837922f044b830e3
- src/prompts/mod.rs sha256:95e9a43bfe0da88df771361bf68060032bc93863969d70d4fe39d0e6443db239
- src/prompts/README.md sha256:9693ec72acb349e320606d04484882f09e6df68bf38a82d02c3871d6c3ca15e1
- src/prompts/source.md sha256:6dd901b115a49b62f0dda697d475806f2ebf98d28bbc37789863f75fbb72b41b
- src/prompts/builders.rs sha256:490049a96ed9dde7ccec824ff31d80152c25df568456c47b8e02a5a77f381efe
- '.codescout/system-prompt.md sha256:a92da99702f248dd76e62f4390e44958d6c39f7159487f19aeb9788081dfea9b'
- docs/RELEASE.md sha256:54afb3540d6cb8d1dda557721384ee85228fdf96a19518e4473358bda16594f7
- docs/conventions/gate-ordering.md sha256:5f85128dfb237e07e772712a9eb1c931488d724e3342a02279ea01f07a545bf0
- docs/conventions/test-env-isolation.md sha256:5891367f5d8c1866cc9b9690da68363f6f9f72f95944f03783730b66416ae316
- src/tools/output.rs sha256:6630f22cab5214e5dd95d9a7e23eb6c13af3525b3ff9f7f3db49e7fd62cadf67
- src/tools/write_report.rs sha256:94859a655e8c7423f7dcf1c5e145eaba034cc911ea779fe602896dbdacdde880
created: 2026-12-21
entry_kind: memory
log:
- '2026-12-21 in-force created codescout:986e20a8-71f3-4d22-b814-26b1e187157d'
- '2026-12-21 in-force confirmed codescout:986e20a8-71f3-4d22-b814-26b1e187157d'
- '2026-12-23 in-force confirmed codescout:9bb52739-139c-415c-b94d-93334dcc2d2c'
- '2026-12-24 in-force confirmed codescout:9bb52739-139c-415c-b94d-93334dcc2d2c'
- '2026-12-25 in-force confirmed codescout:9bb52739-139c-415c-b94d-93334dcc2d2c'
revisit_by: 2027-03-21
status_since: 2026-12-25
---

## Pre-Commit Requirements

Before a commit, run the targeted tests (`scripts/with-slot.sh cargo test …`); the full `./scripts/gate.sh` runs once per release (`docs/RELEASE.md`), and the order of its Cargo commands is load-bearing. The commands, their order and why: `codescout box knowledge/reference show the-pre-commit-gate-how-gate-sh-runs-and-why-the-order-of`. Full evidence and measurements: `docs/conventions/gate-ordering.md`.
## Error Handling

- `RecoverableError` for expected, input-driven failures → `isError: false` (sibling calls survive)
- `anyhow::bail!` for genuine tool failures → `isError: true` (fatal)
- Write tools return `json!("ok")`, which `annotate_write_path` (`src/tools/core/types.rs`) promotes to `{"status":"ok", "abs_path"|"rel_path": …}` naming the path written — never echo content back. Reserve richer responses only for genuinely new info (e.g. LSP diagnostics after a write). The writers of file content (`create_file`, `edit_file`, `edit_code` replace/insert/remove) also answer `lines` (post-write ranges) and `checked` (the checks that ran and passed), set through `tools::write_report::annotate`; a new success path of those tools must go through it.
- See `get_guide("error-handling")` for the full decision tree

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

2026-12-21: Repointed moved memory-topic citations in CLAUDE.md, docs/RELEASE.md, and src/prompts/README.md to [[...]] box links; no rule or fact in this entry changed.

2026-12-23: Audited all changed anchors (`2b196ea73` single default-features gate test lane in `CLAUDE.md`/`gate-ordering.md`/`src/prompts/mod.rs`, `1f18709ee` `annotate_write_path` before `annotate_write_root` in `src/tools/core/types.rs`, `d3d878939` harness TOC in `src/prompts/README.md`, and `24c33dd32` F-5 Option A scratch friction rule in `CLAUDE.md`/`.codescout/system-prompt.md`): every rule and invariant in this entry still holds.

2026-12-24: Re-read after strengthening `the_openers_prefer_the_memories_box_and_keep_the_box_line_under_withholding` in `src/prompts/mod.rs` (93195b018); all conventions hold.

2026-12-25: Audited `src/prompts/mod.rs` (`421b16bee`: updated `subagent_opening_body_is_a_pointer_and_keeps_always_verify` from retired `EXPLORATION PROTOCOL` to `STEP 1–4`) and `src/tools/core/types.rs` (`849ee2ee7`: added `ToolContext::caller_session_for_overlay`; `3661a76ef`: added `resolve_anchored_path` and linked-worktree `path_facts_in` dispatch in `Tool::call_content`). All conventions and invariants in this entry still hold.
