---
id: '71e610dda7edf0f1'
kind: spec
status: draft
title: 'The default box: the root box keeps entries in a runtime ledger: design'
anchors:
- src/cli/boxes/root.rs#root_form sha256:c38c666f20690c87d2f4cea009311912570e7207996401981312a51249d77ec9
- src/cli/boxes/root.rs#candidates sha256:218d6eb893ab5e242610a12077f7c182fabf0737dcb2cc1c93f1e4d725b76988
- src/cli/boxes/new.rs#RESERVED_KEYS sha256:426b38ec979ecff1bf7cb590efe9396479e1c0e611d279e8e640c040e7a5e91d
- src/cli/boxes/core.rs#ROOT_HELP sha256:dcfe3dbe9d325e3d62b06ec409b67b920487a7cd9c329dab887c815cde3b61e8
---

# The default box: design

**Status:** approved by the operator on 2026-11-22 ("ok, go"), after the builder check. Written 2026-11-22 from a conversation with the operator. Builder check done the same day (see the last section).
**Rests on:** box core part 2 (the write verbs; branch `feat/box-core-part-2-20261121`), the plan for `promote` and `end` (`docs/superpowers/plans/2026-11-22-box-promote-and-end.md`, not executed), and the batched-commits design (`docs/superpowers/specs/2026-11-22-box-batched-commits-design.md`, draft; branch `feat/box-batched-commits-20261122`).
**Continues:** horizon entry `2026-11-18-the-root-box-is-the-runtime-box-with-verbs-from-the-binary`.

## Intent

The operator wants one long-lived box where an agent puts anything that belongs to no other box. The box is also the entry point to the other boxes, it keeps the leftovers that no other box takes, and it holds scripts and lessons. It is a test bed: the operator wants to see new boxes grow out of it.

**Why.** Today the things a session learns or leaves open go to stores that are lost or misused (evidence below). Three boxes (`residuals`, `horizon`, `frictions` with its inbox) were each made by hand as a reaction to one case of content with no home. The operator wants one default place, and a way for the next box to emerge from use instead of from a new conversation.

**Success, in the operator's words:** "worked if new boxes emerge and open entries get closed and I (the agent) can rely on it to find the way around efficiently."

## Operator decisions (2026-11-22)

1. The root box gets entries. Plain `codescout box` opens it. The core should support entries by default (option A; option B, a separate ledger that the root view only points to, was rejected).
2. Emergence is started mostly by the agent, also by the user, and also by tracker hygiene or other processes.
3. The entries live in a ledger folder that the root box owns (way 1). Entries under `.codescout/` (way 2) were rejected.
4. A `script` entry is a record, not a utility (option A): the box commits it like any other entry. Only a root verb in `.codescout/scripts/` goes through the normal reviewed commit. This narrows the rule of the horizon entry above ("utility code goes through the normal commit and review") to code the box runs.

## Evidence

### Transcripts (mined 2026-11-22)

Instrument: Python scripts over every Claude Code transcript of this repository modified since 2026-11-10 in the profiles `.claude`, `.claude-kat` and `.claude-stef` (85 top-level sessions, about 1,700 subagent transcripts, session starts 2026-10-27 to 2026-11-22), deduplicated by tool-use id. The scripts are in the session scratchpad and are not committed. Blind spots: writes made inside Python verbs or `codescout py` scripts; Codex threads; 86 doc writes whose id did not map to a path; the end-of-session check matches by time, not by content; phrase lists cover English and part of Romanian.

| Store | Write calls | Durable |
|---|---:|---|
| SDD `.superpowers/sdd/*/progress.md` and task reports | 1,428 | no, gitignored; at least 5 messages call it "the only copy" of deferred findings |
| session scratchpad | 1,404 | no; 316 of 618 distinct script paths there are gone |
| `docs/issues/` | 1,013 | yes; non-bugs land there too (an idea filed as `kind: bug`, session `9d9c8f29`) |
| `.codescout/memories/` edited directly / through `memory()` | 327 / 92 | yes; mostly `*-state` and `research/*` topics used as work logs |
| flat trackers `docs/trackers/*.md` | 324 | yes |
| all boxes | 245 | yes; `residuals` 92, `albert-feedback` 60, `horizon` 37, `frictions` 34 |

- 40 of 85 sessions list open items in their last ten messages; in 29 of those 40, no durable write follows the list.
- 55 lessons named in assistant text; 35 writes reached stable reference topics, some only after the operator asked.
- "no tracker fits", "where should this go" and similar: 13 hits in 9 sessions.
- Box calls: 273 in 15 sessions (2026-11-18 to 2026-11-22), 6 refusals. Box inputs are usually staged as JSON files in the scratchpad first.
- The titles in `residuals` and `horizon` span bugs, questions, lessons, process frictions and plan gaps: `residuals` already works as a catch-all, while its readme scopes it to one refactoring.

### The repository (read 2026-11-22 at `experiments` `9654e7d7f`)

- **The root box has no entries.** It is `.codescout/` with the index `.codescout/harness.md` (`ROOT_INDEX`, `src/cli/boxes/open.rs`). `codescout box` prints `root verbs: none`.
- **The first word after `box` is always a key.** `BoxArgs { key, verb, args }` (`src/cli/boxes/mod.rs:54`). `codescout box frobnicate` answers `NOT SHOWN — no collection "frobnicate" has a readme …`. So a root script verb `.codescout/scripts/<verb>.py` cannot be run through `codescout box` today (memory `research/box-core-part-1-deferred-20261121`: "`box help <verb>` describes root-box scripts that `box` cannot run").
- **Reserved keys:** `RESERVED_KEYS = ["help", "new", "scratch"]` (`src/cli/boxes/new.rs:22`).
- **The root view is 6,424 bytes, and 5,930 of them are `harness.md` printed whole** (measured with `codescout box | wc -c` on 2026-11-22, card already shown). The inline budget is 9,000 bytes (`INLINE_BYTE_BUDGET`). `box frictions` opens at 14,413 bytes on a first call. `open_root` also prints `os:`, `memory topics:`, `box missing:` warnings and lines for collections that cannot be loaded (`src/cli/boxes/open.rs:383-497`). On the first box call of a session, `with_core` puts the core card (792 of its 800 bytes on part 2) in front.
- **`place()` maps only `docs/trackers/<lifecycle>/<key>/`** (`src/librarian/lifecycle/layout.rs:108`). A ledger folder there needs no change to the lifecycle layer.
- **`tags` cannot be a declared field.** `frontmatter::RESERVED_KEYS` holds `"tags"` (`src/librarian/frontmatter.rs:61`); `parse_schema` refuses it as `FieldNameReserved`. A declared field of type `List` under another name is accepted (`FieldType::{Scalar, Enum, List}`, `src/librarian/lifecycle/schema.rs:54`). Part 2's `add` takes declared fields through its JSON key `fields` (`entry_of`, `src/cli/boxes/write.rs:311` on the part-2 branch).
- **The schema has no required field.** A rule that every entry carries a value is a readme rule plus a `check` finding.
- **`residuals` cannot be the default box.** It is a stream with an `exit_when` tied to the ledger refactoring, and its `direction` enum has four values. Horizon entry `2026-11-18-where-do-the-residuals-of-identity-e4-to-e8-live` records one line of work that had no value to file under. It has 7 open entries of 51 files and the kind `finding`, which `runtime` does not declare.
- **`codescout box help` prints the core card and `ROOT_HELP`, never `harness.md`** (`help_text`, `src/cli/boxes/core.rs:152-158`).
- **A second write route exists:** `memory(action=add|edit|now|close|list, box=…)` (`src/memory/intent/boxes.rs`).
- **A built-in template file has a document key.** `src/cli/boxes/templates/runtime.md` would take the key `runtime`, which the box takes too. The exclude of `src/cli/boxes/templates` from the key space exists only on the unmerged branch `feat/bugs-box-phase-1-20261122` (`.codescout/key-space.toml`, its line 56).
- **The session-start hot view** (`../claude-plugins/codescout-companion/hooks/hot-view.mjs`) shows each collection whose readme declares `hot_cap`, at most `MAX_COLLECTIONS = 8`. Six declare it today.
- **Tracker hygiene** (`../claude-plugins/codescout-companion/skills/tracker-hygiene/SKILL.md`) runs detectors D1 to D11, a human-gated triage one finding at a time, and a trust table by which a detector graduates to batch approval.
- **`frictions` already has the two-step shape:** `note` files an `inbox` entry cheaply; `admit` moves it to `open` once it meets the rules.

## Goals, non-goals, anti-goals

**Goals**

- Plain `codescout box` opens one view that orients an agent: the root's open entries, every box with one line that says what goes in it, and the box candidates.
- An agent files anything with no other home by one key-less command, `codescout box add`, at a cost close to a scratchpad write.
- The leftovers of other boxes have a home when those boxes end.
- A new box can grow out of the default box, started by the agent, the user, tracker hygiene or another process, and each growth can be counted.
- The box measures itself against the three tests of success.

**Non-goals**

- Moving existing flat trackers, `docs/issues/`, or memory topics into the box.
- The session scratch box (outside git). It stays as designed in the lifetimes spec, for intermediate files that no later session needs.
- Boxes for subjects in other repositories (horizon entry `2026-11-18-a-home-repository-for-subjects-that-cross-repositories`).
- Creating a box without a decision by an agent or a person.
- A key-less default in the MCP `memory` tool.

**Anti-goals** (failure even if every command works)

- The box becomes a second `reconnaissance-patterns.md` (8,849 lines, 140 entries, 92 open): open entries grow every week and few close.
- The root view overflows its cap, so every orientation costs a buffer read.
- An entry nobody decided about is deleted, closed or moved by a mechanism.
- A second description of a box appears beside its readme (a registry of boxes, a routing table to keep in step).
- The root becomes a drawer of unrelated scripts.

## Approaches

**1. The root box owns one ledger folder, `docs/trackers/ledgers/runtime/`** (chosen by the operator). `harness.md` stays the index; the entries are a normal ledger. Gives: the lifecycle layer, the catalog, the `doc` door, `promote`, `end` and batched commits work unchanged. Costs: the root box spans two folders, and the same entries answer to two names (`codescout box` and `codescout box runtime`; D2 says what differs).

**2. The entries live under `.codescout/`.** Rejected: `place()` maps only `docs/trackers/<lifecycle>/<key>/`, `.codescout` is not a valid key, and `.codescout/memories` is excluded from the key space. It changes the lifecycle layer, the key space and every reader of `place()` for a cosmetic gain.

**3. A separate ledger that the root view points to.** Rejected by operator decision 1: two entry points.

A fourth `Lifecycle::Root` variant was not considered further: the lifecycle spec rejects a new variant without data.

## Decisions

### D1 — The root box owns the singleton ledger `runtime`

**Decision:** the entries of the root box are the ledger `docs/trackers/ledgers/runtime/`. It is made from a built-in singleton template `runtime` (`lifetime: ledger`, `singleton: true`), so the key is the template name. The binary knows the root ledger by this fixed key.

- The key `runtime` is the writer's call, from the operator's own word of 2026-11-18. The operator may rename it before the plan.
- The template is built in, not a repository template: every repository has a root box, so the core supporting entries by default is the second instance that rule D6 of the lifetimes spec asks for.
- No configuration names another key. A repository that wants another name is not served in this version.
- The key space excludes `src/cli/boxes/templates`. If `feat/bugs-box-phase-1-20261122` has not merged first, the plan adds that exclude itself.

**Context:** operator decisions 1 and 3; `place()` accepts the folder as it is.
**Alternatives considered:** a key named in `harness.md` frontmatter or `repo.toml` (rejected: a second place that must agree with the folder, an anti-goal); `inbox` as the key (rejected: it reads as temporary, and the box never ends).
**Consequences:** now easier: every existing box mechanism works on the root's entries. Now harder: `runtime` becomes a key with a meaning to the binary.
**Change scenarios absorbed:** a repository adopts the box with one `codescout box new runtime`; the root view changes and the entries do not move.
**Revisit-when:** a second repository needs another name for the root ledger.
**Confidence:** high.

### D2 — Key-less verbs act on the root

**Decision:** `codescout box <verb> [args]`, where `<verb>` is a core verb or a root script, acts on the root box.

- The core verb names (`add`, `check`, `close`, `edit`, `end`, `find`, `help`, `list`, `now`, `promote`, `show`, and any later core verb) join `RESERVED_KEYS`. `codescout box new` refuses them as keys.
- A root script `.codescout/scripts/<verb>.py` runs as `codescout box <verb>`, as a root verb: it needs no ledger, gets no box variables and no state folder, and nothing it creates is committed by the box (the call is the shipped root-verb path of `experiments`, commit `7492eb556`; the usage row key is `null`). `codescout box runtime <verb>` runs the same file as a verb of the root ledger: it gets the box variables and the state folder, and the box commit step commits the entries it creates. The scripts of the box `runtime` are the root scripts: no folder `.codescout/scripts/runtime/` exists, and `check` reports one if it appears. Only a core verb name that is not `help` moves a key-less call to `runtime`.
- A word that is neither a reserved name nor a root script is read as a key, as today.
- A root script with the name of an existing collection key is never run; `check` reports it as shadowed.

**The two names differ only in reach:**

| Call | Key-less (`codescout box …`) | `codescout box runtime …` |
|---|---|---|
| open | the root view (D3) | the normal box view of the ledger |
| `add`, `now`, `edit`, `close`, `promote` | the ledger `runtime` | the same |
| `find` | every live box; each hit names its box | the ledger only |
| `check` | the ledger's findings, the candidates (D5), the root-script checks | the ledger's findings only |
| `list`, `show` | the ledger | the same |
| usage row key | `null` | `"runtime"` |

**Context:** today the first word is always a key (`BoxArgs`), so a root verb cannot run.
**Alternatives considered:** only `codescout box runtime <verb>` (rejected: the operator wants the root to hold entries by default, and an extra word on every write is the cost that sends agents to the scratchpad); a `--root` flag (rejected: the same extra cost, and a flag no other verb has).
**Consequences:** now easier: `codescout box add` is the shortest write in the system. Now harder: every core verb name is a reserved key; the parse has one more branch.
**Change scenarios absorbed:** a new core verb is added and only the reserved list grows; a root script is promoted from a scratchpad script with no new path rule.
**Revisit-when:** an existing collection key collides with a new core verb name.
**Confidence:** medium. The cross-box `find` may cost more than a per-box search on a large repository; not measured.

**Teaching.** The core card is at 792 of its 800 bytes, so the key-less form is taught in `ROOT_HELP` and in `.codescout/system-prompt.md`, not in the card.

### D3 — The root view is short and routes

**Decision:** plain `codescout box` prints, in this order:

1. The first paragraph of `harness.md` only, and one line that names the file `.codescout/harness.md` for the rest. `box help` does not grow.
2. The hot view of `runtime`, at most 8 lines (the ledger's own view keeps `hot_cap: 12`).
3. Every live box, one line each: key, lifetime, hot count, and the first sentence of its readme body. The readme stays the one description; no routing table exists.
4. The box candidates of D5, at most three, with a count of the rest.
5. The lines that other plans add to this view: `can end:` and `stuck:` (the `promote` and `end` plan), the count of writes that wait for a batched commit (the batched-commits design).
6. The root verbs, the templates, the warnings of today (`box missing:`, collections that cannot be loaded or have unread files), and one state line that folds repository, branch, head, dirty paths, codescout version, Python environment, `os:` and `memory topics:`.

**The cap:** 4,000 bytes for the text view on this repository's tree. The cap does not include the core card, which shows once per session. It does not apply to `--json`, which is for programs; `--json` keeps its `index` field. A test pins the cap.

```
$ codescout box
The harness is everything under .codescout/ … (the rest: .codescout/harness.md)
runtime (ledger): 8 of 34 open
  - [question] Is the 100 ms lock wait in secure::lock fair?
  - [lesson]   A green Wine run is evidence only for the tree it ran on
boxes:
  frictions (ledger) 47 hot   Frictions of codescout tools, verbs and hooks …
  residuals (stream) 7 hot    The working record of the ledger refactoring …
candidates: topic gate-lanes (6 open entries) …
verbs: add now close promote … | root scripts: measure
templates: issues, runtime, worklog
state: codescout experiments 9654e7d7f, 303 dirty, codescout 0.15.0, py 3.13.11, linux x86_64, 80 memory topics
```

**Context:** the root view is 6,424 bytes today, 5,930 of them `harness.md`; adding entries and routing would pass 9,000.
**Alternatives considered:** a `purpose:` schema key for the routing line (rejected for now: one more key in `SCHEMA_KEYS` when the first sentence already exists in every readme; revisit when first sentences prove unfit); printing the rest of `harness.md` under `box help` (rejected: about 6 KB on a help call).
**Consequences:** now easier: one call orients. Now harder: `harness.md`'s first paragraph must carry the whole idea; every readme's first sentence becomes load-bearing.
**Change scenarios absorbed:** boxes multiply through emergence, and the view grows by one line each.
**Revisit-when:** more than about 20 live boxes, when one line each passes the cap.
**Confidence:** medium. The builder check estimated that 12 hot lines, 7 box lines, the state lines and the card already come near 4,000 bytes; hence 8 hot lines, one state line and the card outside the cap. The cap is a number the test makes explicit; change it on purpose, with a measurement.

### D4 — The schema of `runtime`

**Decision:** the template gives:

- `entry_kinds`: `note`, `question`, `idea`, `lesson`, `residual`, `script`, `decision`, `measurement`.
- `fields`: `topics` (list: the grouping that D5 reads), `source` (scalar: the session, box or process it came from), `not_a_box` (scalar: only on a `decision` that rejects a candidate, D5).
- `statuses`: `open: open`, `blocked: blocked`, `done: terminal`, `promoted: terminal`, `dropped: terminal`, as rule D2 of the lifetimes spec. `initial_status: open`.
- `key_style: dated`, `hot_cap: 12`, `stale_after: 30d`, `candidate_min: 5`. No `exit_when`: a ledger never ends.
- `commit: new-entries` until the batched-commits design lands; then the batched value, because this box gets the most writes.
- An `## Entry template` with **What:**, **Why it matters:**, **Next step:** (each one line for a `note`).

The field is `topics`, not `tags`: `tags` is a reserved frontmatter key and cannot be declared. The built-in frontmatter `tags` is left alone, because using it would change core `add`, `codescout.box.add`, `memory(box=…)` and `promote`.

**Rules in the readme, each one line:**

- File here what has no other box. If a box fits, file there; the root view lists them.
- Give every entry at least one topic. Reuse a topic that the root view or `codescout box list` shows before inventing one. `check` reports each open entry with no topic, because D5 cannot see it.
- A `script` entry holds the script in a fenced block, at most 150 lines. The box commits it as a record; nothing runs it (operator decision 4). A longer script, or one used a second time, becomes a root verb with a test (`.codescout/scripts/<verb>.py`, the rules of "Add a verb" in `harness.md`, through a normal reviewed commit), or goes to `scripts/`.
- A `lesson` that held up is promoted to a memory topic, a convention or a box (`promote --to-file`), never left `open` as a trophy.

**Context:** the transcript counts; the `direction` enum of `residuals` blocked one line of work; 324 validated wins stayed in work logs because `validated` read as finished.
**Alternatives considered:** `topics` as an enum (rejected: the enum is what blocked `residuals`); no grouping field (rejected: emergence needs a signal, D5); the built-in `tags` (rejected above).
**Consequences:** now easier: anything has a kind. Now harder: topics drift (synonyms split a cluster); D5 must cope.
**Change scenarios absorbed:** a new kind of content appears and only a topic is new.
**Revisit-when:** more than about 15 % of entries use the kind `note`, which would mean the kinds do not fit.
**Confidence:** medium for the kinds (from the transcripts and the titles of two boxes), high for the statuses.

### D5 — Emergence: one check, many callers, a decision by an agent or a person

**Decision:** the root `check` reports **box candidates**: a topic held by at least `candidate_min` open entries of `runtime` (a schema key, default 5). It never creates a box.

- **Callers.** The root view shows the candidates (D3). The agent and the user run `codescout box check`. Tracker hygiene gets one detector (D12, in `codescout-companion`) that reads `codescout box check --json` and puts each candidate through its normal triage; it adds no detection logic of its own. Other processes (the end of a stream, the `reconnaissance` skill) call the same check.
- **Acting.** `codescout box new <template> <key> --title …`, then `codescout box promote <entry> --to <key>` for each entry. The new readme gets a line `**Grown from:** [[runtime]]`, a new backward relation label beside `Promoted from` in `src/librarian/lifecycle/relations.rs`. A wrapper verb comes only when the loop proves to be the cost (rule D3 of the lifetimes spec).
- **Rejecting.** A rejection is a `decision` entry in `runtime` with `not_a_box: <topic>` and the reason. `check` hides that topic until it gains another `candidate_min` open entries after the decision's date. D12 reads the same output, so it does not triage the topic again.
- **A box that emerges with no fitting template** is made from the nearest one and edited. Its readme becomes a template candidate when a second box of the same shape exists (rule D6 of the lifetimes spec).
- `candidate_min` joins `SCHEMA_KEYS`.

**Context:** operator decision 2; horizon entry `2026-11-18-an-auto-created-box-is-a-stream-with-a-mechanical-end` ("a mechanism may create a box only when the same mechanism can end it").
**Alternatives considered:** clustering by meaning with the embedder (rejected for now: not deterministic, and topics already exist; revisit when topic drift splits clusters); the check makes the box (rejected: the horizon rule); a readme list of rejected topics (rejected: a readme edit per rejection, by hand).
**Consequences:** now easier: emergence has one signal that any caller reads the same way, each growth leaves a countable link, and a "no" is recorded once. Now harder: the quality of the signal rests on topic discipline.
**Change scenarios absorbed:** a new process wants to propose boxes and reads the check; the signal changes from topics to meaning and only the check changes.
**Revisit-when:** two candidates in a row are rejected because the topic was a synonym split (the `not_a_box` decisions show it); or no candidate appears in 30 days with more than 50 open entries.
**Confidence:** medium. `candidate_min = 5` is a guess for the experiment to calibrate.

### D6 — Leftovers of other boxes come here

**Decision:**

- When `end` refuses a stream because of open entries, its refusal names `promote --to runtime` as one way to resolve each.
- `promote` gains one option, `--field <name>=<value>` (repeatable), passed to the target's `add`, so the target's declared fields can be filled in the same call. Growing a box (D5) uses it too.
- When `residuals` meets its `exit_when`, an agent resolves each open entry by hand: done, dropped, or promoted. A promotion to `runtime` passes the `direction` as a topic (`--field topics=<direction>`) and maps the kind `finding` to `lesson` (`--kind lesson`). No mechanism moves the entries.
- Open items at the end of a session, which no box takes, are filed with `codescout box add`. A line in `.codescout/system-prompt.md` names the root box as the place for "the list at the end".

**Context:** 29 of 40 sessions that listed open items wrote nothing durable after the list.
**Alternatives considered:** `end` promotes open entries to `runtime` by itself (rejected: a mechanism would decide about entries; the anti-goal); a coded move of `residuals` (rejected: one use, 7 entries, and the same anti-goal).
**Consequences:** now easier: a stream can always end. Now harder: `runtime` receives the hardest leftovers, which raises its inflow; `promote` gets one option more than its plan has.
**Change scenarios absorbed:** a new stream template appears, and its leftovers have a home with no change.
**Revisit-when:** most entries promoted in from ended streams stay `open` past `stale_after`.
**Confidence:** medium.

### D7 — The box measures itself

**Decision:** a root verb `measure` (`.codescout/scripts/measure.py`, with its test), run as `codescout box runtime measure` so the box commits its entry, files one `measurement` entry per run, with its method, window and blind spot:

| Test of success | Measure | Instrument |
|---|---|---|
| New boxes emerge | boxes with `**Grown from:** [[runtime]]`; entries promoted out of `runtime`; `not_a_box` decisions | the box files |
| Open entries get closed | entries opened and entries closed per week; the age of the oldest open entry; the net open count | the `log:` lines of the entries |
| The agent finds its way | share of sessions whose first `call:box` row is the root view (key `null`, verb `open`); `call:box` rows that refuse an unknown key; `memory` rows with `box: "runtime"` | `usage.db` |

The transcript count of "where should this go" stays a manual probe; it is not in `measure`.

**The experiment:** a `decision` entry in `runtime`, filed when the box ships, sets the review for 30 days later with this rule (the writer's proposal; the operator may change the numbers):

- **Worked:** at least one box grew out of `runtime`; the net open count did not rise in 3 of the 4 weeks; at least half of the sessions that call `codescout box` start at the root view.
- **Failed:** the net open count rose in every week and fewer than 10 % of the entries opened in the window were closed.
- Anything else: extend by 30 days once, with a named change.

**Confidence:** medium. The thresholds are guesses; the rule exists so the review is not a judgement after the fact.

## How the parts connect

```
session scratch ──promote──▶ runtime (root ledger) ──promote──▶ grown box / ledger / memory / convention
stream ──end (leftovers: promote by an agent)──▶ runtime
runtime ──check: candidates──▶ agent · user · tracker hygiene D12 · other processes ──▶ box new + promote
codescout box  ═  harness first paragraph + runtime hot view + one line per box + candidates
```

## Constraints

- The root view stays within its cap (D3), tested.
- No mechanism creates a box, closes an entry, moves one or deletes one. `check` reports; agents and people act.
- Key-less verbs change no meaning of an existing `codescout box <key> …` call whose key is a live collection.
- Every refusal is one line, `NOT DONE — <reason>; <remedy>`, as the box core does.
- Agent-facing text states the current situation only (`src/prompts/README.md`). A change to `system-prompt.md` or `ROOT_HELP` follows the prompt-surface rules there; the core card stays within its 800 bytes.
- The work in `codescout-companion` (the D12 detector, the order of the session-start hot view) is a change in another repository, made there.

## Build order (proposal)

1. **Template and box** (after part 2 merges): the built-in `runtime` template; the key-space exclude of `src/cli/boxes/templates` if not yet merged; `candidate_min` accepted; `codescout box new runtime` in this repository.
2. **Root routing:** key-less verbs and the reserved names (D2); the short root view with its cap test (D3); cross-box `find`; `ROOT_HELP` and `system-prompt.md` lines.
3. **Emergence:** the candidates and the no-topic finding of `check`, the `not_a_box` suppression (D5); the `Grown from` label.
4. **Leftovers** (after the `promote` and `end` plan): `promote --field`; the `end` refusal text (D6).
5. **Measure:** the root verb `measure` and the experiment's `decision` entry (D7).
6. **Companion** (in `codescout-companion`): the D12 detector; the session-start hot view shows `runtime` first.
7. **Batched commits:** switch `runtime` to the batched value when that design lands.

## Left to the builder

- How the key-less parse is placed in `evaluate_run` (the deferred-items memory already asks for one parsed `Call` value).
- How the first sentence of a readme body is cut (Markdown, a heading first, a sentence that spans lines).
- The JSON shape of the candidates in `check --json`.
- How `list` shows the topics in use (a column, a summary line, or a flag).

## Not verified

- That cross-box `find` stays fast on this repository's 7 boxes and on a repository with many more.
- That a 4,000-byte root view holds its parts on this tree after `runtime` has entries.
- That the session-start hook can show `runtime` first without changing `MAX_COLLECTIONS`.
- That `promote --to runtime` from a stream works before the batched-commits design lands (the `promote` plan prints the commit line and does not commit).

## Builder check (2026-11-22)

A fresh Opus reviewer read the draft against the code on `experiments` and on `feat/box-core-part-2-20261121`. It found one claim the code contradicts: a `tags` field cannot be declared (`frontmatter::RESERVED_KEYS`). D4 now declares `topics`. Its other questions, and where each is answered:

- Is "at least one tag" enforced? A readme rule and a `check` finding (D4).
- Where is a rejected candidate recorded? A `decision` with `not_a_box` (D5).
- How do `residuals`' open entries move? By an agent, with `promote --field` and `--kind` (D6).
- What lies inside the 4,000-byte cap? The text view without the card, not `--json`; the lines of other plans inside (D3).
- Does `box runtime <verb>` do the same as the key-less form? Only the writes; the table in D2.
- Where does the rest of `harness.md` go? The pointer names the file (D3).
- Is `memory(box=…)` a default-box route? It works for `box: "runtime"` unchanged and D7 counts it; no key-less default (non-goals).
- Script entries against the horizon rule on utility code: the operator chose that a script entry is a record (operator decision 4).

## The calls I made (the operator can reject any of them)

- The key `runtime` (D1).
- Reserving every core verb name as a key (D2).
- The 4,000-byte cap, 8 hot lines at the root, one state line (D3).
- The eight kinds, `topics` as the field name, the 150-line limit on a script entry (D4).
- `candidate_min = 5` and the `not_a_box` decision (D5).
- `promote --field` (D6).
- The experiment's thresholds (D7).

## Amendments from plan reconnaissance (2026-11-22)

Found while writing `docs/superpowers/plans/2026-11-22-default-box.md`:

- **D2 needs a parser change.** clap refuses a word that starts with `-` in the verb slot (`codescout box frobnicate --foo bar` prints `error: unexpected argument '--foo' found`), so `codescout box add --title T` cannot parse today. The plan gives `BoxArgs.verb` `allow_hyphen_values` and pins the old forms (`codescout box <key> --json`, `codescout box --help`) with tests.
- **`RESERVED_KEYS` has two homes until part 2 merges:** `src/cli/boxes/new.rs` on `experiments`, `src/cli/boxes/core.rs` on the part-2 branch. The plan extends it wherever the merge leaves it, through `is_reserved_key`, which also reads `core::CORE`.
- **A root script needs no ledger (ruling at integration, 2026-11-22).** `experiments` had shipped `codescout box <root-script>` as a root verb (commit `7492eb556`, another session) while this design moved a key-less root script to `runtime <script>`; both cannot hold. The shipped path wins: a root script runs with no ledger and no commit step, and `box repoint` works in every repository. The committed form of a verb that files entries is `codescout box runtime <verb>`: `measure` files its entry through it, and a key-less `codescout box measure` refuses to file and names that form (`--dry-run` works in both). Cost: a key-less run of a verb that creates entries leaves them uncommitted unless the verb refuses, as `measure` does.
