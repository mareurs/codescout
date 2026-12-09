---
id: c60eb46a0dad14a6
kind: spec
status: done
title: 'CLI help grammar: one help form on every codescout command'
---

# CLI help grammar: one help form on every codescout command

**Status:** approved 2026-11-23. Part A of A+C (C: valid values in every field refusal, a later spec).

## Intent

Agents learn the `codescout` CLI by asking it. The help forms that work are used a lot, and the forms that fail send agents to read `src/cli/` (21 of 37 sessions with a failure, transcript mining 2026-10-23 to 2026-11-23; the classifier has unverified false positives). One help grammar on every command removes the guesswork. The model to copy is `box`, the most used and most successful help today (`box ... help [verb]`: 97 shell successes, 130 `call:box` successes).

## Evidence (2026-10-23 to 2026-11-23, UTC)

- `usage.db` `tool_calls`: 251 help-seeking `run_command` calls in 95 sessions; `{"action":"help"}` on `call doc`: 0 successes, 2 failures outside this session.
- Transcripts of the 4 profiles (2,832 files): `X --help` and `X <verb> --help` succeed; JSON action help 0 of 3.
- Verified by hand on 2026-11-23: `codescout help index` exit 0; `codescout index help` exit 2 "unexpected argument 'help'"; `codescout doc help find` exit 0; `codescout call doc --help` prints the same text as `codescout call --help`; `codescout hot-view help` exit 2, reads `help` as a collection key; `codescout box frictions help note` exit 0.

## Goals

1. `codescout <path> help [<name>]` and `codescout <path> [<name>] --help` print the same text on every command.
2. `codescout call help` gives the `call` help (the rewrite). `codescout call doc help` lists the `doc` actions, one line each. `codescout call doc help <action>` lists that action's parameters with their descriptions and enum values.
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
- A name list of exempt commands in `main.rs`: a second source of truth that drifts from the declarations; rejected for the `disable_help_flag` signal (architecture review, 2026-11-23).

## Design

1. **Leaf-command rewrite** in `src/cli/help_grammar.rs`: a pure function over `&clap::Command` and the argv, called from `src/main.rs` before parsing (`Cli::parse_from(rewrite(&Cli::command(), args))`). Walk argv through `find_subcommand` while each token names a subcommand. If the walk ends on a command with no subcommands whose help flag is enabled (`!is_disable_help_flag_set()`), and the last token is `help`, replace it with `--help`. No rewrite when a `--` comes before `help`, or when the token before `help` is an option that takes a value (`--project help`).
   - The exemption is structural, not a name list: a command that disabled clap's help flag owns its `help` word. Today that is `box` only (`src/cli/boxes/mod.rs:82`), whose `box help` prints the core card, not `box --help`.
   - `call` is a leaf with the help flag on, so `codescout call help` becomes `codescout call --help`, which names the callable tools and gives an example.
   - A positional word between the leaf and `help` blocks the rewrite (final review, 2026-11-23): in `codescout call doc help` the `help` is the door's own word (item 2), and a `py` script reads its own arguments, so `codescout py - help` hands `help` to the script. Options and their values do not block it (`index --force help`, `call --project . help`).
   - Escapes for a real argument named `help`: `codescout hot-view -- help`, `codescout py ./help`.
2. **`codescout call <tool> help [<action>]`**: when INPUT is the bare word `help`, `call.rs` prints a text help and exits 0, with no project needed (like `--schema`). The action list is the schema's `action` enum; each action's parameters come from the `a/b/c:` labels of the property descriptions, with enum values. Required parameters are not marked (session log F-1). An unknown action exits 2 and lists the actions. JSON `{"action":"help","topic":X}` gets the same answer.
   - The label parser lives next to the schema's producer, in `librarian::tools`, as a `pub(crate)` function. It reads EVERY label segment that opens a sentence, keeping a segment only when all its tokens are action names: 6 of 64 properties have several (`kind`, `status`, `limit`, `title`, `body`, `augment`). `advertised.rs::strip_label` keeps its own first-label contract (session log F-2).
3. **`see` key**: every refusal of the `call` door carries `"see": "codescout call <tool> help [<action>]"`, naming the action when the input names one. It is added once, on the `Outcome` that `outcome_of` returns, as its own key: the tool's own `hint` (rendered by `failure_of` through `RecoverableError::to_body`) is never overwritten.

## Left to the builder

- Required parameters are not marked. The only per-action table, `artifact::tests::probe_required`, is test-only and holds probe values, not a declaration (session log F-1, [[knowledge-log-cli-help-grammar-session-log]]). The per-action help says so in one line.
- The exact line layout of the help text, kept close to `box help` output.
- The prompt surfaces: the `call` usage line in `.codescout/system-prompt.md` and the `onboarding` slice. Bump `ONBOARDING_VERSION` only if an `onboarding_prompt` slice changes.

## Done when

- A test per goal, red before the change.
- `codescout index help`, `codescout hot-view help`, `codescout call doc help`, `codescout call doc help update` run by hand and give the help text.
- `./scripts/gate.sh` green.
