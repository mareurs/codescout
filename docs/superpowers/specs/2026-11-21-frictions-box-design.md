---
id: '99e350847a96cc16'
kind: spec
status: draft
title: 'Frictions box: one box for every tool friction, an inbox tier and a verified tier: design'
tags:
- frictions
- boxes
- usage
- tool-surface
topic: frictions box
---

# Frictions box: design

**Status:** draft for the operator's review, 2026-11-21. Written by session `764cde1f`.
**Source:** a conversation with the operator on 2026-11-21 (held in Romanian; the decisions are given in English below). It started from a reading of Cloudflare's Code Mode and the question of how to tell "an action is not needed" from "an action is not found" (horizon decision `2026-11-21-project-2-step-6-an-action-leaves-the-mcp-list-when-it-had`).

## Intent

Agents lose calls, work and trust to codescout tools. Today these frictions are written in four places, and the newest surfaces (box verbs, `codescout py`) leave no row in `usage.db`. The operator wants one box that holds every friction of every tool (`doc`, `memory` and all the others), with two tiers: a quick inbox that an agent fills while it works, and a verified entry. An agent must be able to log a friction with one cheap command and a little evidence. Every new tool must write logs of its frictions and errors, so that they can be debugged.

Why: decisions such as "which `doc` action comes back to the MCP list" need evidence that separates "not needed" from "not found", and a friction that nobody wrote down cannot be fixed.

## Operator decisions (2026-11-21)

- **D1.** Two tiers: a quick inbox, then a verified entry.
- **D2.** Filing costs the agent little: one short command, with the problem and a little evidence.
- **D3.** One box. The frictions are unified in it and not scattered. The trackers are cleaned up on the way.
- **D4.** Bugs (`docs/issues/`) stay separate and get their own box later. Out of scope here.
- **D5.** Scope:
  - the 16 `FR-N` records and the Watchlist section of `docs/trackers/frictions/frictions.md` move in;
  - in the session logs (`F-N`), new tool frictions go to the inbox; plan drift stays in the session logs; archived logs are not touched. This changes the `reconnaissance` skill in `claude-plugins`;
  - the `friction` entries of `albert-feedback` stay in their batches, with status `known` and a link to the box.
- **D6.** Approach A: finish the existing migration (the mapping at `.git/tracker-migration/frictions.toml`, which the operator approved for session `192a36bd`), then add the inbox on top of it.
- **D7.** Unblock `apply` by stopping every codescout process. Done on 2026-11-21; the old-catalog check passed on the second attempt.
- **D8.** Write this design now. Run the migration after the identity cutover. Meanwhile, fix bug `84b8087754e20965` so that the `albert-feedback` reader searches both folders.
- **D9.** The untracked files under `docs/trackers/ecc-integration/evidence/` are of no interest. *(My reading: move them out of the repository into an archive folder before `apply`; do not delete them.)*

## What exists (each item read or run on 2026-11-21)

- **MCP calls** write one `tool_calls` row each, through the server's recorder. `input_json` is on every row (12 of 12 tools sampled over 7 days); `output_json` only when the server runs with `--debug`. `err_family` has 69 families; `friction_target` reads 8 keys. A new MCP tool is recorded with no work of its own.
- **The door** `codescout call doc` writes `call:doc` rows (`src/cli/call.rs:151`, through `record_call` in `src/usage/door.rs:110`).
- **No row is written** for: a box verb run (`run_verb_with` in `src/cli/boxes/run_verb.rs` spawns `codescout py`), a `codescout py` run, the other CLI subcommands, a call the client refuses because the tool is not in its list, and a hook denial (it is in the transcript only). A grep of `src/cli/` for `usage::` finds only `call.rs`.
- **`CLAUDE_CODE_SESSION_ID`** is set in a `run_command` child (read with `echo`). The door reads the same variable (`src/cli/call.rs:147`).
- **Where frictions are written today:** the ledger `docs/trackers/frictions/frictions.md` (`FR-1` to `FR-16`, high-water 16, a Watchlist section, a Healthy section), its 16 evidence files and `statistics.md`; the `F-N` entries of 17 live and 26 archived session logs; the `friction` kind of `albert-feedback`.
- **The migration** (mapping above): target `docs/trackers/ledgers/frictions/`, entry kind `friction`, fields `severity`, `friction_kind` (11 values) and `tool`, statuses `open`, `fixing`, `fixed-verified`, `wontfix` and `not-a-friction`. `apply` refused on 2026-11-21 for two reasons: `frictions.md` still holds catalog facts that only `codescout cutover export` moves (that command plans the whole repository and has no per-file option; a whole export wrote 433 files, memory `artifact-identity-state`); and 12 untracked paths under `docs/trackers/ecc-integration/evidence/`. `apply` drops `entry_prefix: "FR"` and the high-water mark. `check` expects each entry's first heading to hold its `FR-N` token.
- **Bug `84b8087754e20965`:** `albert-feedback file` searches `docs/trackers/ledgers/frictions/`, which does not exist yet: 0 rows by its selector against 18 in `docs/trackers/frictions/`.
- **What measuring frictions taught** (memory `infra/friction-measurement`): a count is not a friction (`2026-08-15-tool-usage-investigation:TU-7`); recovery is the signal; of the detectors tried, only S-A (a run of errors in one session with no success between them) held up.

## Goals

- **G1.** One box, `frictions`, a lifecycle ledger at `docs/trackers/ledgers/frictions/`. It is the only place where a tool friction is written.
- **G2. Inbox tier.** `codescout box frictions note` files one entry in one call from a title and a tool name. The verb adds the evidence itself: the last failed rows of the caller's session in `usage.db`, and up to three possible duplicates among the frictions and the open bugs.
- **G3. Verified tier.** `codescout box frictions promote <key>` moves an entry from `inbox` to `open` when the body meets the evidence rules of the ledger (the query or script, the window in UTC, the corpus, and at least five sampled rows with their recovery). The key does not change. The entry gets the next `FR-N`.
- **G4. Read while working.** `codescout box frictions recent` prints the failed calls and the S-A runs of the caller's session, or of a window, and marks the rows that an entry already cites. It files nothing.
- **G5. Every surface logs.** A box verb run and a `codescout py` run each write one `tool_calls` row, with the exit code and, when it failed, the error text. A new verb or script is then logged with no work of its own, as a new MCP tool is today.
- **G6.** `FR-N` citations still resolve after the migration.
- **G7.** The `reconnaissance` skill sends a tool friction to the inbox instead of a session-log `F-N`.

## Non-goals

- The bug box (D4).
- Automatic filing by a detector. `recent` shows the candidates and the agent decides. *(My call; revisit after the inbox has a month of data.)*
- Capturing client refusals and hook denials. They need transcript mining; this design records them as a known blind spot.
- Running the identity cutover.
- Migrating the archived session logs.

## Anti-goals

These make the work a failure even if it runs.

- A second write path. Verbs write only through `codescout.doc.*` (`.codescout/harness.md`, "Add a verb").
- An inbox that fills with notes that carry no evidence, or a report that ranks frictions by count (TU-7).
- A row write that slows a verb or changes its exit code. As with the door, a failed row write is reported and dropped.
- Two rows for one box verb run (the box row and the `py` row of the same process).
- A path or a secret copied into an entry: `note` scrubs its text and the error text it attaches, as `albert-feedback file` does (the checkout root becomes `<project>`; a path under `/home/`, `/Users/` or `/tmp/` is refused).

## Approaches

- **A. Finish the existing migration, then add the inbox (chosen, D6).** It reuses an approved mapping and fixes bug `84b8087754e20965` by creating the folder the reader expects. Cost: it waits for the identity cutover.
- **B. Create the box now and move the 16 records by hand** through `doc(create)` and `doc(move)`. The tracker migration spec prescribes this manual path for `frictions/`. Rejected because it redoes an approved mapping, and it was not checked that the manual path avoids the cutover requirement.
- **C. Build only the inbox now and migrate later.** Rejected because it keeps frictions in two places, against D3.

## The design

### 1. The collection

The approved mapping, with these additions to its schema:

- Status `inbox` (class `open`), the status `note` sets. Status `duplicate` (class `terminal`); the entry names the entry it duplicates.
- Field `fr` (scalar): the `FR-N` token of a verified entry. The 16 migrated entries keep theirs; `promote` gives the next one.
- Field `session` (scalar): the session id that filed the note.
- The hot view shows `inbox` and `open` entries.

The 16 evidence files and `statistics.md` stay in `docs/trackers/frictions/` for now (an operator decision given to session `192a36bd`). Their links to `index.md`, broken by the rename, are fixed in the same change.

### 2. The verbs (`.codescout/scripts/frictions/`)

- **`note`.** Input: JSON on stdin, or arguments, with `title` and `tool` required and `body`, `friction_kind` (default `other`) and `severity` optional. It reads `CLAUDE_CODE_SESSION_ID`, then opens `usage.db` read-only and takes the last 5 rows of that root session (the part of `cc_session_id` before `/`) from the last 30 minutes whose outcome is not a success. It appends them under `## Evidence (auto)` with their id, tool, `err_family`, `called_at` and a cut `error_msg`. It scrubs, searches for duplicates as `albert-feedback file` does, files the entry with status `inbox`, and prints the key, the candidates and the number of rows attached. With no session id or no rows it still files, and says so.
- **`promote <key>`.** It checks that the body has the parts the ledger rules ask for, sets `open`, and sets `fr` to one more than the highest `fr` in the collection. A refusal names each missing part.
- **`recent [--since <UTC>] [--all-sessions]`.** Read-only. It groups the failed rows by tool and `err_family`, lists the S-A runs, and marks a row that an entry already cites.
- **`check`** (the reserved one, through `check.py`): the collection's own findings, plus `fr` values that are not unique.

### 3. A usage row for box verbs and `codescout py` (Rust)

- One row per `codescout box <key> <verb>` run. `tool_name` is `box:<key>/<verb>`; the outcome comes from the exit code; `latency_ms`, `cc_session_id` from the environment, `input_json` holds the arguments (not stdin). When the exit code is not 0, `error_msg` holds the end of stderr.
- One row per `codescout py <script>` run that a box did not start. `tool_name` is `py:<script file name>`.
- A box run writes the box row only. The `py` process it starts knows it from an environment variable and writes no row of its own. The `call:doc` rows of the calls inside stay as they are.
- The row goes through the door's write path (the lean write), so it costs what a door row costs.
- Every reader of `tool_calls` that counts MCP calls must leave out the new prefixes. The audit of the seven readers for `call:doc` (`2026-11-19-seven-readers-of-usage-db-would-count-call-doc-rows-as-mcp`) is the model.

### 4. `FR-N` after the migration

The mapping keeps `FR-N` in each entry's first heading, and `check` tests it. The field `fr` makes it queryable. Whether a citation written as `frictions:FR-3` or a bare `FR-3` still resolves after the source file is gone is not checked; see "To verify".

### 5. The `reconnaissance` skill (`claude-plugins`)

A friction with a tool (a codescout tool, a hook or a verb) goes to `codescout box frictions note`. Plan drift and wins stay in the session log. The companion legality suite reads the callable schema, so the skill text must pass it.

### 6. `albert-feedback`

Its reader searches the collection once it exists. Until then it searches both folders (D8). A `known` entry cites the friction key.

### 7. Teaching

The box readme teaches the box. One line in `.codescout/system-prompt.md` names `codescout box frictions note`; that surface has its own cap (`src/prompts/README.md`), and the builder measures it.

### 8. Order

1. Fix bug `84b8087754e20965` (now, D8).
2. The usage rows for box verbs and `codescout py` (does not wait for the migration).
3. `note`, `recent` and `promote`, built and tested against a fixture collection.
4. After the identity cutover: move the `ecc-integration` files out, run `apply` with the mapping and the schema additions, run `check`, commit.
5. Install the verbs in the real collection; fix the evidence-file links; repoint `docs/TAXONOMY.md` row 130 and the other citations.
6. The `reconnaissance` skill change.

## Testing requirements

- `note` attaches only rows of its own root session; scrubs the title, the body and the attached error text; refuses a missing `tool`; lists candidates; creates one commit through the box.
- The usage row: one row per verb run; no second `py` row; a failed row write leaves the verb's exit code unchanged; each reader that counts MCP calls leaves the new prefixes out.
- `promote` refuses a body without the evidence parts, and two promotions cannot get the same `fr`.
- The guards are checked with `./scripts/mutation-probe.sh`.

## Left to the builder

- How the box captures the end of stderr (tee or a pipe) without changing what the agent sees.
- The number of rows and the window of `note` (5 rows and 30 minutes are my proposal).
- The exact types of the new fields, if the lifecycle schema has no list type.
- The list of `tool_calls` readers to change.

## To verify when the plan is written

- Whether the harness rule lets a verb open `usage.db` read-only (`tests/test_box_verbs_write_only_through_the_door.py`; `measure-usage.py` reads it today).
- How `FR-N` citations resolve after `apply` deletes `frictions.md`.
- Whether `apply` and `check` accept the schema additions in the mapping, or whether they must be added after the migration.
- When the identity cutover runs, and who runs it.

## The calls I made (the operator can reject any of them)

- One collection with statuses as the tiers, not two collections, so that a promotion keeps the key.
- `note` attaches the evidence itself.
- The row for box and `py` runs is written in Rust, not by the Python module, because the module must open no file for writing.
- No automatic filing by a detector in this version.
- The reading of D9 (move the `ecc-integration` files, do not delete them).
