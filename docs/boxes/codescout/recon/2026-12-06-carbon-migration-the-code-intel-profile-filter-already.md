---
kind: entry
status: done
title: 'carbon-migration: the code-intel profile filter already exists as start --only-tool; the instructions ignore it'
closed: 2026-12-24
created: 2026-12-06
entry_kind: friction
log:
- '2026-12-06 open created codescout:e3a26c2d-0ae0-44fb-8117-42e084102d9f'
- '2026-12-24 open -> done codescout:f89fb351-d513-4860-a36f-08913d1233cd'
status_since: 2026-12-24
---

**What happened:** Decision A ([[2026-12-05-v2-order-answer-the-product-question-with-a-code-intel]]) says to build `--profile code-intel` as a tool-registration filter and that "it does not exist today". The grep behind that claim searched for the string `code-intel`. The filter exists under other names: `codescout start --only-tool <name>` / `--exclude-tool <name>` (`src/main.rs:49-55`), applied by `CodeScoutServer::select_tools` (`src/server.rs:653`) to both the advertised and the callable registry, with a refusal of unknown names (test `start_tool_selection_applies_to_both_the_advertised_and_callable_registry`). Measured on the installed binary on 2026-12-06: `--only-tool` with `symbols`, `references`, `symbol_at`, `call_graph`, `edit_code`, `search_by_description` advertises 6 tools, 10,409 bytes (the full list: 18 tools, 27,824 bytes). The gap: `initialize` still returns the static `SERVER_INSTRUCTIONS` (`src/prompts/mod.rs:44`), which names `read_file`, `edit_file`, `run_command`, `grep`, `memory` and `get_guide`, so a filtered server tells the agent to use tools it does not have.

**What I did:** Did not add a `--profile` flag (a second way to select tools). Reported the existing flags and the instructions gap to the operator before any code.

**Worth keeping:** A "does not exist" claim from a grep for the feature's planned name proves only that the name is absent; search for the behaviour (here: the tool vector's filter) before deciding to build.

## Closed

The work it describes has ended. Instructions now drop text that names withheld tools; the search rule is [[2026-12-06-carbon-migration-before-deciding-to-build-a-feature-search]]. (src/prompts/withhold.rs:41 withhold_prose)
