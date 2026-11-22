# Model-facing text under `CODESCOUT_GUARDS` — Implementation Plan

> **For agentic workers:** use superpowers:subagent-driven-development. One task.

**Goal:** Every model-facing text that says a `run_command` gate "blocks" something says the true thing for the default mode.

**Source:** residual `docs/trackers/streams/residuals/2026-11-21-codescout-guards-follow-ups-of-7ef24477e-the-model-facing.md`, point 1. Points 2 (move IL-3 under the switch) and 3 (`/mcp` restart) are operator decisions and are **not** part of this plan.

**Facts verified by the controller on 2026-11-22 (re-read them; do not trust this paragraph):**

- `GuardMode::from_env_value` (`src/util/path_security.rs`): unset, empty and `permissive` give `Permissive`; `strict` gives `Strict`; any other value gives `Strict` with a warning. The type's `Default` is `Strict` on purpose; the permissive default belongs to the edge (`ServerEnv::from_env`, `src/server.rs`).
- The switch covers three gates since d8c29a25d (the plan was written against the base before it, where it covered two): the built-in dangerous-command patterns (`rm -r`, `git reset --hard`, `dd if=` …), the shell-access-to-source-files block (`cat src/x.rs` → `shell access to source files is blocked`, `src/tools/run_command/inner.rs`) and the IL-3 pipe refusal (`pipe_refusal`, call site in `src/tools/run_command/mod.rs`).
- The switch does **not** cover the commit-message backtick gate, the door shell-expansion gate and the `pgrep -f` wait-loop gate. Those stay active in both modes. Patterns listed in `security.shell_dangerous_patterns` also hold in both modes, except under `profile = "root"`, where `is_dangerous_command` returns first.
- Live check: `sed -n '1,2p' src/lib.rs` through `run_command` ran without a refusal in the default mode.

## Task 1: Correct the model-facing text

**Files (read each before editing; the list is where the controller found a claim, not proof it is complete):**

- `src/prompts/source.md:12` — `cat/sed/awk on source: blocked, use read_file.`
- `src/prompts/guides/iron-laws-detail.md` — the read-mode paragraph near line 184 ("Read-mode for source code is blocked …") and the lines near 171–197.
- `src/tools/run_command/mod.rs` — `RunCommand::long_docs` ("## Dangerous commands … are blocked").
- `src/prompts/mod.rs` — the `refusal_predicate` arms `il3_shell_on_source` (near line 1015) and its neighbours; decide whether each still describes a refusal that can occur (it can, under `strict`) or states a default that is false.
- Any other prompt surface that states either gate as always on. Search `src/prompts/`, `src/tools/`, `.codescout/system-prompt.md`, `CLAUDE.md` and `docs/` (living docs only; leave dated bug files, memories and trackers alone, they are history).

**Requirements:**

1. After the change, no model-facing text says the source-file block or the dangerous-command patterns are always on. Each says what holds in the default mode, and what holds under `CODESCOUT_GUARDS=strict`, in the fewest words the surface allows.
2. Text that is true in both modes stays as it is. The commit-message backtick gate, the door shell-expansion gate and the `pgrep -f` gate are always on; no edit may make that false. The IL-3 pipe refusal is Strict-only since d8c29a25d.
3. Agent-facing prompt text states the current situation only. It has no history ("no longer", "was removed", "formerly"). `src/prompts/README.md` holds the style guide, the slice cap and the rule for `ONBOARDING_VERSION`; read it first and follow it. Bump `ONBOARDING_VERSION` only if the README's rule says the edited surface needs it, and say which rule applies in the report.
4. The four prompt surfaces rule: if an edit touches the Iron Laws, check that the surfaces that repeat them (the two `source.md` slices, `builders.rs`, `.codescout/system-prompt.md`) still agree.
5. Do not change code behaviour. Do not touch the strict-mode refusal strings (`inner.rs`, `path_security.rs`); tests pin them.
6. Existing tests that pin the old text change with the text. Add a test only where a guard against drift is cheap (for example: a test that fails if `source.md` says the block is unconditional again); do not add a test that compares a string with its own literal.

**Verification:** targeted tests only (linked worktree): `scripts/with-slot.sh cargo test --lib prompts` and the tests of `src/tools/run_command` and `src/util/path_security.rs`, `claude_md_stays_within_its_byte_budget` if `CLAUDE.md` changes. The gate runs once at integration, after a rebase onto the current `experiments`.

**Commit:** one commit, subject at most 72 characters, body names residual point 1.
