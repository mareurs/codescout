---
kind: entry
status: accepted
title: A box verb does what the agent meant and says what it understood; it refuses only for input it cannot read or a write it cannot undo
anchors:
- src/cli/boxes/read.rs#with_notes sha256:ddb07e2565462ce435160621c9b2f77dd780893d0d5c74ce29f904af2d58dc86
- src/cli/boxes/mod.rs#lift_project sha256:207dd7f761d26cd74b182460709aebedf0ebaf1f12b9307625eb313ccc1ff81a
- src/cli/boxes/write.rs#take_last sha256:d57e57d5ddf24108771da89b8166475fecd0715cc94007500ed1bf5aed4b70d5
confidence: high
created: 2026-11-23
entry_kind: decision
log:
- '2026-11-23 accepted created codescout:bdaf3063-bde1-42ae-a2a6-feea17ba84c3'
- '2026-11-23 accepted confirmed codescout:bdaf3063-bde1-42ae-a2a6-feea17ba84c3'
- '2026-12-20 accepted confirmed codescout:1c3ea741-8189-4fcc-a66e-2d73829848bf'
source: operator, 2026-11-23, in the session that closed the box residuals
status_since: 2026-12-20
---

**Decision:** A `codescout box` verb that can tell what the agent meant does it, and says in one `note:` line what it understood. It refuses (exit 2, nothing written) in two cases only: it cannot tell what was meant (an input it needs is absent, or two readings are equally likely), or a write would be wrong and could not be undone if its reading were wrong. On a read, an argument it does not know, an argument given twice, a flag that belongs to another mode and a value out of range are not reasons to stop: the verb ignores or fixes them, answers, and notes what it did. A read that finds nothing answers with the scope it searched and exits 0; it is not a refusal.

**Scope:** The arguments and states of the core verbs of every box (`list`, `show`, `find`, `add`, `edit`, `close`, `now`, `reaffirm`, `supersede`, `promote`, `end`, `check`, `timeline`, `decisions`), the key-less root verbs, `new` and `flush`. It extends [[2026-11-23-a-tool-repairs-an-input-with-one-correct-reading-runs-it-and]], which holds for the MCP tools and keeps an unknown or ambiguous input as an error; the design `docs/superpowers/specs/2026-11-20-flexible-doors-design.md` left the box verbs out of its step one. Not covered: a refusal that protects data (a write over another session's staged paths, a path outside the repository, a closed entry changed in the wrong way), and the structural refusals of the dispatcher.

**Context:** Operator, 2026-11-23: "we must be super lenient on simple things; we should embrace non-determinism, and the harness should help and not force when it can". Every refusal makes the agent retry, and the retry is a second full inference ([[2026-11-23-a-tool-repairs-an-input-with-one-correct-reading-runs-it-and]], Context). The review of the box core left a list of refusals that stop a call whose meaning was clear: `find --limit 3 retries` (a limit the text search does not use), `find --meaning=retries` (the query in the form of a flag), `show a b`, `list foo`, `--tag` given twice. A fix of the last of them (`e952f169c`) made the refusal longer, and the operator pointed out that the refusal should not exist.

**Alternatives considered:**
- A better hint on each refusal (what `e952f169c` did for `find`). Lost: the agent still pays the retry.
- A `--lenient` flag or a strict mode. Lost: a second way to do one job, and an agent does not know to pass it.
- Leniency only for the cases measured in `usage.db`. Lost: the box CLI is new and its rows are few; the principle is cheaper to state once than to measure per verb.

**Consequences:** Now easier: one call answers; the `note:` line teaches the right form at the moment of the mistake. Now harder: a test that pinned a refusal pins an answer and a note instead; every render path (text and `--json`) carries the notes; a repair must be deterministic, or "save a call" becomes "do the wrong thing" (the bar for a write is higher than for a read, as in the decision this one extends). Exit codes keep their contract: 2 is a refusal and nothing was written; 1 is a failure after a write.

**Revisit-when:** A usage row or a session shows an agent that acted on a wrong reading of a repaired input: tighten that case to a refusal and name it here.

**Built:** `with_notes` (`src/cli/boxes/read.rs`) puts the notes after the answer, as `note:` lines or a `notes` field under `--json`; `lift_project` (`src/cli/boxes/mod.rs`) moves a `--project <dir>` after the key to the project of the call; `take_last` (`src/cli/boxes/write.rs`) keeps the last of a flag given twice. Commits: 222c07c26 (list, show, find), 6f875fe83 (add, now, edit, close, supersede, reaffirm, promote), 88121c512 (timeline, decisions, new).

**Still refused, and why:** a flag the verb has not, in a write (its value would be read as text and written); `--to` with `--to-file`; no entry, no target, an empty query, a date that is no `YYYY-MM-DD`, a second key of `new`, a status that is neither declared nor an alias the collection declares (nothing can be read); a kind-less `add` in a ledger of several kinds whose readme sets no `default_kind` (a readme that sets it makes the add take that kind and say so), and a `promote` without `--kind` whose source kind a target of several kinds does not declare (the kind was not said); a lone `--text` value that is a field name, an existing file, or a JSON object or `@path` (two readings fit: the agent forgot the `-`, or meant the text); `--text` with no value, or on a verb with no one text field (`edit`, `supersede`), and `--anchor` without target (the content is the point); a top-level key of an `add` or `edit` JSON object that is neither a key of the verb nor a declared field, or any key of a `close` object other than `status`, `text`, `reason` and `body`, and a `close` `body` next to a `reason` or `text` (two readings fit); `reaffirm` of an archived decision (restore and supersede are two readings); `end`, which moves files to the archive; `flush`, which a hook calls. A name that is no verb (`box k adds`) is refused with the verbs the box has.

**Also built:** `promote` of an entry whose key already exists (e.g. filed the same day) keeps the full source title and files the target again with a clean `-2` (`-3`, …) key suffix within `SLUG_MAX` via internal `extra.fixed_stem` (`steps` in `src/cli/boxes/promote.rs`), and says so in `notes`. An explicit `--title` that collides still refuses. `help` of a verb that does not exist answers with the verbs the box has, exit 0 (64c0b3234): it is a read that finds nothing. **Refused on purpose:** the unknown verb of a box that is to run (`box k adds`). The refusal names the verbs the box has, and a prefix or a case match would guess a name an agent got wrong, which costs more than the one line that lists them.

## Amendments

2026-12-15: `take_last` no longer reads a repeated `--old` or `--new` of `edit`: each is a further pair of the body edit, applied in order, all or none, as the `edits[]` of `edit_file` are (a39c731c8). A different number of `--old` and `--new` is refused: the pairing has two readings. Every other flag given twice keeps its last value.

2026-12-20: `promote` of an entry whose key already exists (e.g. filed the same day) no longer shortens or suffixes the title with `(from <box>)`. Instead, `doc(create)` accepts an internal `extra.fixed_stem` (stripped before field validation, no MCP schema change), and `promote` retries with a clean `-2` (`-3`, …) key suffix within `SLUG_MAX`, keeping the full original title intact and noting the chosen key. An explicit `--title` that collides still refuses.

2026-12-20: A kind-less `add` in a ledger of several kinds is read, not refused, when the readme names the kind in `default_kind` (one of its `entry_kinds`; any other value is a readme error). The add takes that kind and prints one `note:` line that names the kind and the box. The refusal stays for a ledger whose readme sets no key, because `entry_kind` cannot change after `add`: the author of the readme says which kind a bare add means. Measured before the change: 10 refusals in this project over 7 sessions (`knowledge/adr` 5, `runtime/residuals` 5), and the retry named the same kind each time (`decision`, `residual`). Set in `knowledge/adr` (`decision`), `runtime/residuals` (`residual`) and `runtime/runtime` (`note`). Revisit after 7 days: count `no entry kind was given` refusals and `no kind was given; filed as` notes in `usage.db`; an agent that filed a wrong kind by default and had to supersede it means the key is wrong for that box.

## Reaffirmed

2026-11-23: The decision is built in three phases and now rests on the code: `with_notes` carries the notes, `lift_project` reads a `--project` after the key, `take_last` keeps the last of a flag given twice. Anchors added at the end of phase 3 (88121c512).

2026-12-18 (operator): FR-19 ([[2026-12-18-box-verbs-do-not-share-one-vocabulary-292-grammar-refusals]]) measured 292 grammar refusals in 7 days over 22 projects, 119 of them the `--text` form this decision kept refused. The operator amended the decision: `--text` with one argument on a verb with one free-text field, a field name another verb uses for that one field, a declared status or status alias given as the verb, an entry key or read word in the verb's place, a declared or revisit field at the top level of an `add` or `edit` JSON object, `promote` taking the source kind the target declares, and collection-declared `status_aliases` are read and noted, not refused. Still refused: a lone `--text` value that is a field name or an existing file, a flag the verb has not in a write, a kind-less `add` in a ledger of several kinds (unless the readme declares `default_kind`; see 2026-12-20 amendment), a status with no alias. Design: `docs/superpowers/specs/2026-12-18-box-verbs-one-vocabulary-design.md` (1360540b3). The "Still refused" paragraph above was changed when it was built (2026-12-19).

2026-12-20: Checked at the bytes. The decision holds. `with_notes` changed under `--json`: it appends its notes to a `notes` array the answer already holds, and no longer replaces it. `lift_project` and `take_last` are unchanged.
