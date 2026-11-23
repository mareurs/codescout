---
id: c60eb46a0dad14a6
kind: spec
status: draft
title: 'CLI help grammar: one help form on every codescout command'
---

# CLI help grammar: one help form on every codescout command

**Status:** draft, waiting for approval. Part A of A+C (C: valid values in every field refusal, a later spec).

## Intent

Agents learn the `codescout` CLI by asking it. The help forms that work are used a lot, and the forms that fail send agents to read `src/cli/` (21 of 37 sessions with a failure, transcript mining 2026-10-23 to 2026-11-23; the classifier has unverified false positives). One help grammar on every command removes the guesswork. The model to copy is `box`, the most used and most successful help today (`box ... help [verb]`: 97 shell successes, 130 `call:box` successes).

## Evidence (2026-10-23 to 2026-11-23, UTC)

- `usage.db` `tool_calls`: 251 help-seeking `run_command` calls in 95 sessions; `{"action":"help"}` on `call doc`: 0 successes, 2 failures outside this session.
- Transcripts of the 4 profiles (2,832 files): `X --help` and `X <verb> --help` succeed; JSON action help 0 of 3.
- Verified by hand on 2026-11-23: `codescout help index` exit 0; `codescout index help` exit 2 "unexpected argument 'help'"; `codescout doc help find` exit 0; `codescout call doc --help` prints the same text as `codescout call --help`; `codescout hot-view help` exit 2, reads `help` as a collection key; `codescout box frictions help note` exit 0.

## Goals

1. `codescout <path> help [<name>]` and `codescout <path> [<name>] --help` print the same text on every command.
2. `codescout call doc help` lists the `doc` actions, one line each. `codescout call doc help <action>` lists that action's parameters with their descriptions and enum values.
3. Every refusal of `codescout call` names the help command that answers it.

## Non-goals

- No `help` action in the `doc` tool schema. MCP clients read the schema; the help is a CLI concern. `advertised.rs` and its "9 of 18" stay as they are.
- No change to the `box` parser: it already has this grammar.
- No PATH fix for the 8 exit-127 failures (a different problem).
- No valid-values work in field refusals: that is part C.

## Anti-goals

- A help text written by hand that can drift from the schema.
- A rewrite that steals a real argument. `help` must stay reachable as a value.

## Approaches

- **A (chosen): one grammar, one central place.** An argv rewrite before `Cli::parse()` for clap leaf commands, plus a text help in `call.rs` built from the callable schema.
- B: only `call doc help [action]`. Leaves the leaf-command and `hot-view` gaps open.
- Per-command `help` arguments in each clap struct: spreads one rule over 19 commands.

## Design

1. **Leaf-command rewrite** (`src/main.rs`, a pure function with tests). Walk argv through `Cli::command()` while each token names a subcommand. If the walk ends on a command with no subcommands, the next token is `help`, and it is the last token, replace it with `--help`. `box` and `call` are skipped (they own `help`). A `--` before `help` stops the rewrite, so `codescout hot-view -- help` still reads a collection named `help` (the escape the namespace rule owes).
2. **`codescout call help`** lists the callable tools and the form `codescout call <tool> help [<action>]`.
3. **`codescout call <tool> help [<action>]`**: when INPUT is the bare word `help`, `call.rs` prints a text help and exits 0, with no project needed (like `--schema`). The action list comes from the schema's `action` enum; each action's parameters come from the `a/b/c:` labels in the property descriptions, read by a small `pub(crate)` label parser that `advertised.rs::strip_label` also uses (today the parse is two inline lines there). An unknown action exits 2 and lists the actions. JSON `{"action":"help","topic":X}` gets the same answer.
4. **`see:` line**: every refusal of `codescout call` (unknown action, not valid JSON, unknown field) carries the hint `see: codescout call <tool> help [<action>]`, naming the action when the input names one.

## Left to the builder

- Required parameters are not marked. The only per-action table, `artifact::tests::probe_required`, is test-only and holds probe values, not a declaration (session log F-1, b9c8460f83b0117b). The per-action help says so in one line.
- The exact line layout of the help text, kept close to `box help` output.
- The prompt surfaces: the `call` usage line in `.codescout/system-prompt.md` and the `onboarding` slice. Bump `ONBOARDING_VERSION` only if an `onboarding_prompt` slice changes.

## Done when

- A test per goal, red before the change.
- `codescout index help`, `codescout hot-view help`, `codescout call doc help`, `codescout call doc help update` run by hand and give the help text.
- `./scripts/gate.sh` green.
