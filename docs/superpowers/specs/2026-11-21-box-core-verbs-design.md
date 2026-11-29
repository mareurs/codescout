---
kind: spec
status: active
title: 'Box core: the verbs every box has, built into the binary: design'
tags:
- boxes
- tool-surface
- cli
topic: box core verbs
anchors:
- src/cli/boxes/core.rs#CORE sha256:907a2ec469d186ce642cf9ce96f781f8f6c5ca3e22ce870f3c85f9b9e3c0abff
- src/cli/boxes/core.rs#never_runs_a_script sha256:54c19756c24037029c405b476cda18e43b38b194826009f88430f128cb963d67
- src/cli/boxes/core.rs#first_box_call sha256:f17009b0363575090692ef69e8a430c56e3887eac8001adc46cf76dbd2d0901b
- src/memory/intent/boxes.rs#open_box sha256:7aaff76566d5257664c6706a623ab7c4f5ece6d65f3036d9a51e96b3270fec55
---

# Box core: the verbs every box has, built into the binary

**Status:** approved by the operator on 2026-11-21 ("da, e ok"). Written by session `150acfa9`.
**Source:** a conversation with the operator on 2026-11-21 (held in Romanian; the decisions are given in English below). It followed a surface audit of the repository and a mining pass over three days of transcripts (frictions box entries of 2026-11-21 by session `150acfa9`).

## Intent

The document system is too large for what agents do with it. `doc` and `librarian` are 52% of the MCP tool surface (29,779 of 57,558 characters) and 5.4% of the calls (`scripts/probe_tool_surface.py`, 2026-10-22 to 2026-11-21, 174,858 MCP calls). The box is the part that works: a folder, a readme, one file per entry, a few verbs.

The operator wants every box to have the same small set of operations, the **core**. A box adds only what is its own, on top of the core. An agent learns the core once, at its first box call, and no readme teaches it again.

Why: today the core exists three times, in three doors, and no box has all of it.

## Operator decisions (2026-11-21)

1. Every box has a core of operations plus its own. The box adds information only on top of the core.
2. The core is taught at the first box call.
3. The core lives in the binary, as built-in verbs of `codescout box <key> <verb>` (approach A below).
4. Python functions move to Rust where that is possible. Python stays as the optional route for a custom implementation.

## What exists (read 2026-11-21 at `experiments` `9be2ae999` and later)

- **In the binary.** `codescout box <key>` prints the readme body, the hot view and the verbs (`open_box`, `src/cli/boxes/open.rs`). `check` is the one built-in verb: `run_a_verb` (`src/cli/boxes/mod.rs`) sends it to `check::check_box` before it looks for a script.
- **In the MCP tool `memory`.** `box_add`, `box_edit`, `box_now`, `box_close`, `box_list`, `box_query` (`src/memory/intent/boxes.rs`). Each takes the `doc` tool and a `ToolContext`, so each goes through the catalog. `box_add` does not commit, and its doc comment says so.
- **In copied scripts.** `.codescout/scripts/residuals/add.py` and `.codescout/scripts/horizon/add.py` are the same verb twice. `albert-feedback/file.py` and `frictions/note.py` repeat its input check, its title check and its create call, and add their own steps.
- **No shared place.** `names::verbs` (`src/cli/boxes/names.rs`) lists only `.codescout/scripts/<key>/*.py`. The boxes `context-migration` and `work-streams` have no verb at all; their readme sends the writer to `memory(action=…, box=…)`.
- **The teaching moment exists for the door.** `attach_door_guide` (`src/cli/call.rs`) adds a guide section to the first `codescout call doc` of each shape in a Claude Code session, through `GuideLedger` and `CLAUDE_CODE_SESSION_ID`.
- **The raw-text input grammar exists on a branch.** `src/cli/text_fields.rs` on `feat/door-text-20261121` (session `65d9443f`, tasks 1 to 4 of 6 done, not landed): `TextArg`, `check_stdin_use`, `read_source`, `field_pointer`, `apply_text`, `find_control_escape`, `guard_refusal`, `parse_error_hint`, all `pub(crate)`. The same branch changes the three `add`/`file` verbs to call a new Python `codescout.read_input()`.
- **What broke on 2026-11-21.** `memory(action="list"|"edit", box="frictions")` was refused for every session: a catalog row of a moved file still held the key `frictions` (frictions entry `2026-11-21-memory-box-frictions-refuses-every-action-a-vanished-catalog`). `codescout box frictions`, the hot view and `check` read the folder and kept working.
- **Ideas already in `horizon` that this design decides or uses:** `2026-11-18-one-shared-add-verb-for-every-box`, `2026-11-18-the-root-box-is-the-runtime-box-with-verbs-from-the-binary`, `2026-11-18-a-box-template-is-a-readme-schema-and-a-list-of-verb-names`, `2026-11-20-the-doors-repair-an-input-that-has-one-sensible-reading-code`.

## Goals

- One set of verbs, the same in every box, with no script and no Python environment.
- A box readme holds only what the box adds.
- The core is taught once per session, at the first `codescout box` call, in at most 800 bytes.
- A read of a box works when the catalog is wrong.
- Every core verb answers `--help`.

## Non-goals

- The identity of documents and the catalog (plans E4 to E8 of the identity stream).
- Removing `memory(box=…)` or `doc` from MCP. The horizon rule stands: measure, then remove.
- A command that makes a new box from a template. It will use the core; it is its own design.
- Moving the box-specific verbs of `frictions`, `residuals` and `albert-feedback` to Rust. See "Open for the operator".

## Anti-goals

- A core verb that behaves in one way in one box and in another way in another box.
- A readme that teaches a core verb again.
- A core verb that needs Python, or that a script can replace under the same name.

## Approaches

- **A. Built-in verbs in the binary (picked by the operator).** The dispatcher knows the core names, as it knows `check` today. The Rust functions exist. One build repairs every repository. Cost: a change of the core needs a build.
- **B. A shared folder of Python verbs with a fallback in the dispatcher.** A change is a commit. Cost: the core needs the Python environment in every repository, and "a verb writes only through the door" stays a convention that a test guards.
- **C. The core stays in `memory(box=…)` on MCP and the command line calls it.** Cost: two doors remain, and the core depends on a running server.

## Design

### 1. The core verbs

| Call | What it does |
|---|---|
| `codescout box <key>` | Opens the box: the core line, the box's own verbs, statuses, kinds and fields, the hot view, then the readme body. |
| `… add` | Files one entry. Refuses a live entry with the same normalised title and names it. Prints the new key. |
| `… list` | The live entries, one line each: key, status, title. `--status <s>` filters, `--all` adds the archived. |
| `… show <entry>` | The entry's status line and its `## Now` section. `--full` prints the whole entry, `--section <heading>` one section. |
| `… find <text>` | Entries whose title or body holds the text. `--meaning` asks the semantic index. |
| `… now <entry>` | Replaces the `## Now` section with the text given; adds the section when the entry has none. |
| `… edit <entry>` | Replaces one occurrence of `old` with `new` in the entry. |
| `… close <entry> <status>` | Moves the entry to a terminal status of the box, with the reason. |
| `… check` | As today. |
| `… help [verb]` | The core card, or the help of one verb. `<verb> --help` gives the same text. |

`<entry>` is the entry's key, a fragment of the key or the title when exactly one live entry matches. With two or more matches the verb refuses and lists them.

### 2. Dispatch and names

`run_a_verb` tries the core names first, then `.codescout/scripts/<key>/<verb>.py`. The core names are reserved: a script with a core name is not run, `codescout box <key>` lists it as shadowed, and `check` reports it. A box that needs more than the core gives its verb another name (`note`, `file`, `admit`).

`<verb> --help` for a script verb prints the module docstring of the script. Today it prints the help of `box`.

### 3. Input

`add`, `now` and `edit` take their text through the grammar of `src/cli/text_fields.rs`: one JSON object as the first argument or on stdin, `--text <field> <source>` for a raw body, `--encoded` for JSON that a program made. `add` also takes `--title` and `--kind`, so the common call needs no JSON:

```
codescout box horizon add --kind idea --title "…" --text body - <<'EOF'
…
EOF
```

`kind` may be left out when the box declares one entry kind. Refusals keep the form of a box verb: `NOT DONE — <reason>`, exit 2.

### 4. Reads from the folder, writes through the door

- `list`, `show`, `find` without `--meaning`, and the open view read the folder through `load_collection` (`src/librarian/lifecycle/collection.rs`), as the hot view does. They need no catalog and no server.
- `add`, `now`, `edit` and `close` call the functions of `src/memory/intent/boxes.rs` on a context from `cli::open_ctx`. So the command line and `memory(box=…)` run one implementation.
- `open_box` in `src/memory/intent/boxes.rs` reads the box's declaration from its readme file, not from a catalog lookup of the key. This removes the failure of 2026-11-21 for every box write. The builder verifies first where that lookup happens.

### 5. Commit

`add` commits the entry it created when the readme says `commit: new-entries`, by the step the script verbs use (`run_verb::run_and_commit`). `now`, `edit` and `close` change a tracked file; they print the one `git commit … -- <path>` line to run, as `admit` does today.

### 6. Teaching

The **core card** is one fixed text in the binary, at most 800 bytes: the verbs of the table above with one line each, the three input forms, and the meaning of exit 2. The first `codescout box` call of a session prints it first, before any box text, so that it stays inside the inline budget of `run_command`. The session is `CLAUDE_CODE_SESSION_ID`, recorded through `GuideLedger`. Every later open prints one line in its place: `core: add list show find now edit close check help`. With no session id the card is never printed unasked and the one line always is. `codescout box help` prints the card at any time.

### 7. What a box adds

- **Declarations**, in the readme frontmatter as today: statuses, entry kinds, fields, `hot_cap`, `stale_after`, `commit`, `exit_when`. The open view prints them in a compact form, so the readme body does not list them again.
- **Rules**, in the readme body: what counts as an entry of this box and what an entry must hold. `check` reports a readme body above 2,000 bytes. Today the bodies are 1.5 to 4 KB, and `frictions` is 11.4 KB.
- **Verbs of its own**, optional, in Python, under `.codescout/scripts/<key>/`. The Python helper gets `codescout.box.add`, `now`, `edit` and `close`, which run the core, so a custom verb adds its step and does not copy the core.

### 8. What moves from Python to Rust

- `.codescout/scripts/residuals/add.py` and `.codescout/scripts/horizon/add.py` are removed with their tests when the core `add` passes the cases those tests hold.
- `albert-feedback/file.py` and `frictions/note.py` keep their own steps and call the core for the rest. Their owners make that change (`note.py` and its siblings were written on 2026-11-21 by session `764cde1f`).

### 9. Usage rows

Each core verb run writes one row to `usage.db`, as the door does for `call:doc`, with the box key, the verb, the outcome and the error text of a refusal. The frictions box design requires this of every new tool. The builder reads how the door records before choosing the row name.

## Order and dependencies

1. `feat/door-text-20261121` lands on `experiments` first. The core uses `src/cli/text_fields.rs` and removes two files that branch changes.
2. Reads: `list`, `show`, `find`, `help`, the new open view and the core card.
3. Writes: `add`, `now`, `edit`, `close`, the file-based `open_box`, the usage rows.
4. Removal of the two `add.py` copies; the `codescout.box.*` helpers.
5. Teaching pass: the six readmes lose what the core now says, `.codescout/harness.md` and `.codescout/system-prompt.md` name the core, `check` gets the readme budget and the shadowed-verb finding.

## Calls made by the writer, not by the operator

- The list of core verbs and the names `show`, `find`, `list`.
- Reserved core names with no override.
- `--title` and `--kind` flags on `add`.
- Reads from the folder, writes through the door.
- The 800-byte card and the 2,000-byte readme budget.
- `now`, `edit` and `close` print the commit line and do not commit.

## Answers of the operator (2026-11-21)

The writer asked three questions and gave a recommendation for each. The operator answered "da, e ok" to the design and the recommendations, and added one sentence on the second question.

1. **The box-specific verbs** (`frictions`: `note`, `recent`, `admit`, `check.py`; `residuals/measure-usage`; `albert-feedback/file`) stay in Python, as custom implementations.
2. **The second door.** The operator: "as intra direct in el sa il testez live" (I would go straight into it and test it live), and "o sa facem push dupa ce stabilizam sistemul" (we push after the system is stable). So the core lands on `experiments` as soon as it passes the gate and is used live from then on; no 14-day measurement comes first, and nothing is pushed until the operator says the system is stable. **The writer's reading, not the operator's words:** `memory(box=…)` leaves the MCP surface in the same wave that makes the core's writes live. Confirm this before that wave.
3. **A commit for a changed entry** is not in this design: `now`, `edit` and `close` print the commit line.

## What would show it is wrong

- Sessions that have the core still write entries with `edit_file` on the entry file or with `codescout call doc`, at the rate of today.
- A box needs a core verb to behave in its own way, so the reserved names are overridden in practice.
- The card is printed and the first write still fails on its input form at the rate of today.

## Not verified

- Where `open_box` in `src/memory/intent/boxes.rs` resolves the key through the catalog. The refusal text of 2026-11-21 opens with `` `id`: ``, which points at a `doc` call with the key as `id`; the body of `open_box` was not read.
- Whether `find_entry` can take a key in place of a title.
- Whether `cli::open_ctx` builds a context on which the `memory` intent functions run. `CALLABLE_TOOLS` in `src/cli/call.rs` holds only `doc`, and its comment asks for a check before another tool joins.
- The final signatures in `src/cli/text_fields.rs`. They were read on the branch at `b9d004fae`; its owner expects the final review may still change them.
