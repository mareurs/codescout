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

**File a friction at once.** A retry, a workaround or a refusal that names no fix: `codescout box scratch add --kind friction --title "<line>" --text body -` (promoted to `quality/frictions`).

## What belongs in this file

A line stays only if a session that opens no other doc would act wrongly without it. Measurements, incidents, derivations and attributions go to `docs/conventions/<topic>.md` or their tracker; leave a one-line pointer under the same heading, because other files cite these sections by name.

## Development Commands

**Before completing any task, run the tests of your change: `scripts/with-slot.sh cargo test <filter>`, for a script its own suite.** Docs only: the tests that name the file (`git grep -l <file> -- src tests`). A `cfg(not(feature…))` diff also tests with `--no-default-features`. **Run `./scripts/gate.sh`: Python tests, then `./bundled/fmt-mine.sh`, `cargo clippy --workspace --all-targets --features local-embed -- -D warnings` (and with `--no-default-features`), `cargo nextest run --workspace` (then `cargo test --doc`) in a leased `target/`, once per release.** Use `--check` without identity; [[harness-neutral-session-context|context/modes]]. [[gate-ordering|Order and limits]]; [[release]]: `./scripts/rb.sh`; `/mcp` if no launcher ([[development-commands]] in `memories/core`).

## Testing Discipline — what a green suite is evidence for

The laws for reading a green or red result → [`docs/conventions/testing-discipline.md`](docs/conventions/testing-discipline.md); their derivations → `docs/conventions/what-green-is-evidence-for.md`. Run mutation tests with `./scripts/mutation-probe.sh` (probes: [`docs/PROBES.md`](docs/PROBES.md), entries in `quality/probes`).

## Language

Write trackers, issues, bugs, memories, prompts and every other text of this repository in English, whatever language the conversation uses.

## Git Workflow

Work in a linked worktree (`.worktrees/<name>`) unless it is one doc edit: `experiments` is busy, and its one index sweeps staged or uncommitted work into a peer's commit. Commit your own finished work at once; do not ask. Push only when asked. Branch policy, release, citing a fix, commit and push rules → [`docs/RELEASE.md`](docs/RELEASE.md); the commit sequence → [`docs/conventions/shared-checkout-commit-sequence.md`](docs/conventions/shared-checkout-commit-sequence.md). Commit style → [[conventions]] (`memories/core`); cross-repo citations → [[cross-repo-commit-references]] (`knowledge/laws`).

## Reaching a Peer Session — address by scope, not by the list you were handed

Before any peer count or peer routing is load-bearing, use the `session-bridge:coordinating-sessions` skill. The rules and measurements → [`docs/conventions/reaching-a-peer-session.md`](docs/conventions/reaching-a-peer-session.md).

## Observer Blindness — when care is the wrong instrument

The rule, its three-part remedy and the measurements → `docs/conventions/observer-blindness-long-form.md`. Classes are recorded as `OB-N` in [`docs/trackers/observer-blindness.md`](docs/trackers/observer-blindness.md).

## Parsers Over a Namespace — owe an escape and a disambiguator

The rule and its corollary for recorded history → [`docs/conventions/parsers-over-a-namespace.md`](docs/conventions/parsers-over-a-namespace.md).

## Design Principles

Before adding or modifying a tool, read [`docs/PROGRESSIVE_DISCOVERABILITY.md`](docs/PROGRESSIVE_DISCOVERABILITY.md), and for one that can return a negative result, [`docs/boxes/knowledge/adr/2026-11-23-a-negative-result-names-the-scope-it-examined-and-stays.md`](docs/boxes/knowledge/adr/2026-11-23-a-negative-result-names-the-scope-it-examined-and-stays.md). Test isolation → [`docs/conventions/test-env-isolation.md`](docs/conventions/test-env-isolation.md).

## Decision Conflicts — an Opus subagent proposes

A bug or friction fix, or any change that needs a decision, first runs `codescout box find --meaning "<words>"; codescout box knowledge/adr find --meaning "<words>"` for its area (a closed bug or friction can hold the verdict; in a linked worktree add `--project <main checkout>` after `box`: only that one has the index). When the change conflicts with an accepted ADR or a rule of this file, do not pick a side inline: dispatch a subagent with `model: "opus"`, give it the conflict, the ADR keys and the evidence, and take back a proposal: keep the ADR and change the fix, amend it, or supersede it (`codescout box help supersede`), in the ADR's own fields. Show the proposal to the user before you edit the ADR or land the fix.

## Prompt Surface Consistency

The prompt surfaces (the `src/prompts/` ones and `.codescout/system-prompt.md`) and the rule that a behaviour change updates them in the same change → [`src/prompts/README.md`](src/prompts/README.md). Agent-facing prompt text states the current situation only, with no history ("was removed", "formerly"); history belongs in bugs, memories and trackers.

## Docs

- [`docs/architecture/companion-plugin.md`](docs/architecture/companion-plugin.md) — hook inventory and cross-repo flow of `codescout-companion`, whose hooks print `[cs-hint]` advisories.
- [`docs/conventions/cross-machine-catalog-resume.md`](docs/conventions/cross-machine-catalog-resume.md) — run after pulling onto a machine that has not been building codescout.
