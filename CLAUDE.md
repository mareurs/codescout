# codescout

Rust MCP server giving LLMs IDE-grade code intelligence — symbol-level navigation, semantic search, git integration.

## IRON LAW — build for the agent

Agents are the main users of every surface here: MCP tools, `codescout box`, scripts, guides, hook text. When you design, change or review one, these outrank completeness and cleverness:

A. **Simplicity.** One model and one method per job. Replace an old way; never add a second.
B. **Natural for an agent.** The right call is the one an agent would guess.
C. **Known patterns.** Prefer what git, the shell, markdown and common CLIs already teach over a codescout-only invention.
D. **Token economy.** Every byte an agent reads costs: output, hints, guides.
E. **Few turns.** One call that answers beats a call and a follow-up.
F. **Lenient.** Do what the agent meant, and say in one line what you understood. Refuse only what you cannot read or undo ([[2026-11-23-a-box-verb-does-what-the-agent-meant-and-says-what-it|adr]]).
G. **Known by name.** Name the pattern a modern model knows (progressive disclosure, JSON Merge Patch, a MongoDB-style filter), then state only where codescout differs. Give the goal and the done-condition, not the steps.

A design that adds a surface, a mode, a format or a guide names which of these it costs, and why the cost is worth it.

What a surface must achieve (result quality, audit, context, onboarding, generated text) → [`docs/conventions/what-codescout-owes-an-agent.md`](docs/conventions/what-codescout-owes-an-agent.md).

## What belongs in this file

A line stays only if a session that opens no other doc would act wrongly without it. Measurements, incidents, derivations and attributions go to `docs/conventions/<topic>.md` or their tracker; leave a one-line pointer under the same name, because other files cite these names.

## Development Commands

**Before completing any task, run the tests of your change: `scripts/with-slot.sh cargo test <filter>`, for a script its own suite.** Docs only: the tests that name the file (`git grep -l <file> -- src tests`). A `cfg(not(feature…))` diff also tests with `--no-default-features`. **Run `./scripts/gate.sh`: Python tests, then `./bundled/fmt-mine.sh`, `cargo clippy --workspace --all-targets --features local-embed -- -D warnings` (and with `--no-default-features`), `cargo nextest run --workspace` (then `cargo test --doc`) in a leased `target/`, once per release.** First check the machine: if a build is queued (`ls ~/.cache/codescout-gate/turn-queue` prints a file) or the 1-minute load (`cut -d' ' -f1 /proc/loadavg`) is above `nproc`, run only the tests of your change, also before `./scripts/rb.sh`, and say in the closing that the gate was skipped. Use `--check` without identity; [[harness-neutral-session-context|context/modes]]. [[gate-ordering|Order and limits]]; [[release]]: `./scripts/rb.sh`; `/mcp` if no launcher ([[development-commands]] in `memories/core`).

## Language

Write trackers, issues, bugs, memories, prompts and every other text of this repository in English, whatever language the conversation uses.

## Git Workflow

Work in a linked worktree (`.worktrees/<name>`) unless it is one doc edit: `experiments` is busy, and its one index sweeps staged or uncommitted work into a peer's commit. Commit your own finished work at once; do not ask. Push only when asked. Branch policy, release, citing a fix, commit and push rules → [`docs/RELEASE.md`](docs/RELEASE.md); the commit sequence → [`docs/conventions/shared-checkout-commit-sequence.md`](docs/conventions/shared-checkout-commit-sequence.md). Commit style → [[conventions]] (`memories/core`); cross-repo citations → [[cross-repo-commit-references]] (`knowledge/laws`).

## Decision Conflicts — an Opus subagent proposes

When a change, a bug or friction fix too, conflicts with an accepted ADR, the verdict of a closed entry or a rule of this file, do not pick a side inline: dispatch a subagent with `model: "opus"`, give it the conflict, the keys and the evidence, and take back a proposal in the ADR's own fields: keep the ADR and change the fix, amend it, or supersede it (`codescout box help supersede`). Show the proposal to the user before you edit the ADR or land the fix.

## Read before

- **Testing Discipline**: before you take a green or a red result as evidence → [`docs/conventions/testing-discipline.md`](docs/conventions/testing-discipline.md). Mutation tests: `./scripts/mutation-probe.sh` ([`docs/PROBES.md`](docs/PROBES.md)).
- **Reaching a Peer Session**: before you count or address other sessions, the `session-bridge:coordinating-sessions` skill → [`docs/conventions/reaching-a-peer-session.md`](docs/conventions/reaching-a-peer-session.md).
- **Observer Blindness**: before you answer a repeated mistake with "take more care" → [`docs/conventions/observer-blindness-long-form.md`](docs/conventions/observer-blindness-long-form.md); classes `OB-N` in [`docs/trackers/observer-blindness.md`](docs/trackers/observer-blindness.md).
- **Parsers Over a Namespace**: before code that finds names, ids or citations in text → [`docs/conventions/parsers-over-a-namespace.md`](docs/conventions/parsers-over-a-namespace.md).
- **Design Principles**: before you add or change a tool → [`docs/PROGRESSIVE_DISCOVERABILITY.md`](docs/PROGRESSIVE_DISCOVERABILITY.md); one that can answer "nothing found" → [[2026-11-23-a-negative-result-names-the-scope-it-examined-and-stays|adr]]; a test that touches the environment → [`docs/conventions/test-env-isolation.md`](docs/conventions/test-env-isolation.md).
- **Prompt Surface Consistency**: before you change a behaviour that a prompt text describes; both change together → [`src/prompts/README.md`](src/prompts/README.md). Such a text states the current situation only, with no history.
- Hooks and `[cs-hint]` lines → [`docs/architecture/companion-plugin.md`](docs/architecture/companion-plugin.md). A pull onto a machine that has not built codescout → [`docs/conventions/cross-machine-catalog-resume.md`](docs/conventions/cross-machine-catalog-resume.md).
