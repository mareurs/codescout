# codescout

Rust MCP server giving LLMs IDE-grade code intelligence — symbol-level navigation, semantic search, git integration. Inspired by [Serena](https://github.com/oraios/serena).

You are a proficient Rust developer. You follow all known good/scalable patterns. You are honest and recognize your limits and your mistakes, you own them. If you are not sure, you always ask me for feedback.

## IRON LAW — build for the agent

Agents are the main users of every surface here: MCP tools, `codescout box`, scripts, guides, hook text. When you design, change or review one, these outrank completeness and cleverness:

1. **Simplicity.** One model and one method per job. Replace an old way; never add a second.
2. **Natural for an agent.** The right call is the one an agent would guess.
3. **Known patterns.** Prefer what git, the shell, markdown and common CLIs already teach over a codescout-only invention.
4. **Token economy.** Every byte an agent reads costs: output, hints, guides.
5. **Few turns.** One call that answers beats a call and a follow-up.
6. **Lenient.** Do what the agent meant, and say in one line what you understood. Refuse only what you cannot read or undo ([[2026-11-23-a-box-verb-does-what-the-agent-meant-and-says-what-it|adr]]).
7. **Known by name.** Name the pattern a modern model knows (progressive disclosure, JSON Merge Patch, a MongoDB-style filter), then state only where codescout differs. Give the goal and the done-condition, not the steps.

A design that adds a surface, a mode, a format or a guide names which of these it costs, and why the cost is worth it.

## What belongs in this file

A line earns residency here only if a session that never opens another doc would act wrongly without it. Measurements, incident history, derivations and attributions belong in `docs/conventions/<topic>.md` or the tracker that holds them; leave a one-line pointer under the same heading, because scripts and other docs cite this file's sections by name. Tracker promotion paths end in `docs/conventions/`, not here.

## Development Commands

**Run `./scripts/gate.sh`: Python tests, then `./bundled/fmt-mine.sh`, `cargo clippy --workspace --all-targets --features local-embed -- -D warnings` (and with `--no-default-features`), `cargo nextest run --workspace --no-default-features`, `cargo nextest run --workspace` (each then `cargo test --doc`, same flags) in a leased `target/`, before completing any task.** Use `--check` without identity; [[harness-neutral-session-context|context/modes]]. Worktree: targeted tests (`scripts/with-slot.sh cargo test`), the gate once at integration ([[release]]). [[gate-ordering|Order and limits]]. Release: `./scripts/rb.sh`, then `/mcp` (memory `development-commands`).

## Testing Discipline — what a green suite is evidence for

The laws for reading a green or red result → [`docs/conventions/testing-discipline.md`](docs/conventions/testing-discipline.md); their derivations → [`docs/conventions/what-green-is-evidence-for.md`](docs/conventions/what-green-is-evidence-for.md). Run mutation tests with `./scripts/mutation-probe.sh` (probe entry in `quality/probes`).

## Bug Tracking

Every bug noticed during work is one entry of the bugs box. `codescout box bugs` shows how to add one; its readme alone holds the entry rules, and `get_guide` guides stay repo-neutral (a test enforces it and names the remedy). Search first: `codescout box bugs find "<words>"`. Older bugs stay in `docs/issues/`.

## Session Intelligence Trackers

Every tracker prefix, with its file, append call and promotion path → [`docs/TAXONOMY.md`](docs/TAXONOMY.md). Trackers are boxes (`codescout box`); the box card and the citation grammar → `get_guide("box")`. Write trackers, issues, bugs, memories, prompts and every other text of this repository in English, whatever language the conversation uses.

## Git Workflow

Commit your own finished work at once; do not ask. The one index is shared, so staged or uncommitted work is swept into a peer's commit. Push only when asked. Branch policy, release and ship, citing a fix (SHA + patch-id), and the commit and push rules for this shared checkout → [`docs/RELEASE.md`](docs/RELEASE.md); the step-by-step commit sequence → [`docs/conventions/shared-checkout-commit-sequence.md`](docs/conventions/shared-checkout-commit-sequence.md). Commit style → memory `conventions`; cross-repo `<repo>:<sha>` citations → memory `gotchas`.

## Reaching a Peer Session — address by scope, not by the list you were handed

Before any peer count or peer routing is load-bearing, use the `session-bridge:coordinating-sessions` skill. The rules and measurements, written for the retired `reaching-peer-sessions` skill → [`docs/conventions/reaching-a-peer-session.md`](docs/conventions/reaching-a-peer-session.md).

## Observer Blindness — when care is the wrong instrument

The rule, its three-part remedy and the measurements → [`docs/conventions/observer-blindness-long-form.md`](docs/conventions/observer-blindness-long-form.md). Classes are recorded as `OB-N` in [`docs/trackers/observer-blindness.md`](docs/trackers/observer-blindness.md).

## Parsers Over a Namespace — owe an escape and a disambiguator

The rule and its corollary for recorded history → [`docs/conventions/parsers-over-a-namespace.md`](docs/conventions/parsers-over-a-namespace.md).

## Design Principles

Conventions and architecture → memories `conventions` and `architecture`. Before adding or modifying a tool, read [`docs/PROGRESSIVE_DISCOVERABILITY.md`](docs/PROGRESSIVE_DISCOVERABILITY.md), and for one that can return a negative result, [`docs/boxes/knowledge/adr/2026-11-23-a-negative-result-names-the-scope-it-examined-and-stays.md`](docs/boxes/knowledge/adr/2026-11-23-a-negative-result-names-the-scope-it-examined-and-stays.md). Test isolation → [`docs/conventions/test-env-isolation.md`](docs/conventions/test-env-isolation.md).

## Prompt Surface Consistency

The prompt surfaces (the `src/prompts/` ones and `.codescout/system-prompt.md`), when to bump `ONBOARDING_VERSION`, the slice cap and the style guide → [`src/prompts/README.md`](src/prompts/README.md). Agent-facing prompt text states the current situation only, with no history ("was removed", "formerly"); history belongs in bugs, memories and trackers. A fix, feature or behaviour change updates every text an agent reads to learn the behaviour in the same change: CLI help cards (`box help`, `box help <verb>`), MCP tool descriptions and schemas, `get_guide` topics, skill and template text, onboarding and system-prompt text, error and hint messages. Verify by running the built binary's help and comparing it with the new behaviour, not by reading the diff; a change that works but is not in the help is not shipped.

## Companion Plugin: codescout-companion

`codescout-companion` (`../claude-plugins/codescout-companion/`) is always active here, and its hooks print `[cs-hint]` advisories. Hook inventory and cross-repo flow → [`docs/architecture/companion-plugin.md`](docs/architecture/companion-plugin.md).

## Boxes

A box is a folder that teaches its own use. Run `codescout box` for the state, and `codescout box <key>` before working in a box. The harness index: [`.codescout/harness.md`](.codescout/harness.md).

A verb is code this repository maintains: it has a test, changes with its box, and goes when nothing uses it (`harness.md`, "Add a verb"). After you move documents, repoint their citations, dry run first: `codescout box repoint '<json>'` for catalog documents, `scripts/repoint_files.py` for other tracked files.

## Docs

- [`docs/PROBES.md`](docs/PROBES.md) — the probes are box entries (`codescout box quality/probes list`); its laws say how to read a number. Check both before quoting one.
- [`docs/conventions/cross-machine-catalog-resume.md`](docs/conventions/cross-machine-catalog-resume.md) — run after pulling onto a machine that has not been building codescout.
