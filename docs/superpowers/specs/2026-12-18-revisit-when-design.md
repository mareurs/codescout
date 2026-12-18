---
anchors:
- src/librarian/lifecycle/entry.rs#revisit_due sha256:627c880324e4e3e7b11138eb8fbbfd84f648db58f1f981f88ef68a796e8e6f05
- src/librarian/lifecycle/entry.rs#validate_entry sha256:e1b12fb3771223fe2223d36f4290ef57b62b5ec33302d5875b1bf51690696665
- src/librarian/lifecycle/hot_view.rs sha256:93a2e274b3ffe1e769c3d557eb6d1ad9b09226b7668a65f3006de7c810ec2318
- src/cli/boxes/write.rs#revisit_flag sha256:f425ac35dd58f33f684483356e2c0451ab7bac1b75e84761c9c7f02a4492b3c3
---

# revisit_when: a blocked or deferred entry may wait on an event — design

Point 2 of bug `quality/bugs/2026-12-18-residuals-cannot-hold-an-open-question-and-revisit-by-takes`.
Size: a small change (short design). Approach (c) approved by the operator on 2026-12-18.

## Intent

A `blocked` or `deferred` entry often waits on an event, not a date: the operator rules on X, a
Windows host exists, 20 Codex episodes are recorded. Today the entry must carry `revisit_by`
(`EntryProblem::RevisitMissing`, `src/librarian/lifecycle/entry.rs:427`;
`WriteProblem::Invalid(RevisitMissing)` in `src/librarian/lifecycle/write.rs` on a transition), so
the agent invents a date. Measured: the 10 entries of `runtime/context-migration` that wait on the
operator all carry the same picked date, 2027-01-15; 28 of 28 filled `Revisit-when:` lines of the
ADRs are event phrases. A picked date reads as a commitment that nobody made.

## Goals

- An entry can say what it waits on, as a phrase: `revisit_when: the operator rules on the repo-memories ADR`.
- A `blocked` or `deferred` entry is valid with `revisit_by`, `revisit_when`, or both.
- An entry that waits on an event still comes back: it falls due after a backstop computed from its
  collection, so a forgotten wait surfaces.
- Where a due entry shows (hot view, `check` finding `revisit_due`), the phrase shows with it.

## Non-goals

- No entry-key trigger: it exists already. An entry that cites another gets the check
  `cited_target_closed` when the target closes (`src/librarian/lifecycle/checks.rs`).
- No parsing of the phrase: it is free text, shown verbatim.
- The ADR prose `**Revisit-when:**` stays as it is: an in-force ADR is not `blocked` or `deferred`.
- No change to the 10 `runtime/context-migration` entries in this change; replacing their picked
  date with a phrase is offered separately.

## Anti-goals

- A second due rule. There is one rule: an entry falls due on its revisit date; the date is either
  written (`revisit_by`) or computed (the backstop). Every reader asks one function for it.
- A wait that never surfaces again.
- A refusal where the agent's meaning is plain (ADR "a box verb does what the agent meant"):
  `--revisit_when "..."` on `add`, and the field in `edit`/`block` JSON, are read and the answer
  says so in one line, as `--revisit_by` is today.

## Approaches

- (a) `revisit_when` replaces the date, nothing brings the entry back; the hot view lists waiting
  entries on one line. Rejected: a wait nobody answers stays forever (the second anti-goal).
- (b) The date stays required and `revisit_when` is extra text. Rejected: the picked date remains,
  which is the defect.
- **(c) chosen:** `revisit_by` or `revisit_when`. With only `revisit_when`, the revisit date is
  `status_since + stale_after` of the collection, or `status_since + 90 days` when the collection
  declares no `stale_after` (37 readmes in this repository declare it, most `30d`; 90 is the
  value of `MEMORY_REVISIT_DAYS`). With both, `revisit_by` decides the date.

## Design

- **Field.** `revisit_when` is a reserved frontmatter key (next to `revisit_by` in the reserved
  list of `entry.rs`), a non-empty single-line string, read into `EntryMeta` and `EntryRow`. It is
  not part of `fields`, so no collection declares it.
- **Validation.** `RevisitMissing` fires only when both are absent. Its text names both forms.
  A non-blocking status refuses `revisit_when` as it refuses `revisit_by` (`revisit_not_needed`).
  Leaving a blocked or deferred status clears both keys, as it clears `revisit_by` today.
- **One date.** A function (name left to the builder, e.g. `revisit_date(schema, meta|row)`) returns
  `revisit_by` or the backstop. `revisit_due`, the hot view, the `revisit_due` check and the
  ranking term `revisit_by` read the date from it. The `unclassified` count of the hot view no
  longer counts an entry with `revisit_when`.
- **Writes.** `add --revisit_when "..."` (and `--revisit-when`, the `=` form) sets it, with the
  note `read --revisit_when ... as fields.revisit_when`, mirroring `revisit_flag`. The JSON forms of
  `add`, `edit` and the block transition accept it in `fields`, as they accept `revisit_by`.
  `RevisitPast` stays a check on a written date only; a computed date in the past is due, not an error.
  An event given without a date in the same write (a status write or the event alone) replaces the
  stored `revisit_by`, which would otherwise decide over it; a date given alone keeps the stored event.
- **Display.** Hot view: `blocked, revisit when: <phrase> (due <date>)`, in place of
  `revisit was due <date>` for an entry whose date is computed. `check`: `<entry> — revisit when
  <phrase>: due <date>`. JSON gains `revisit_when` and keeps `revisit_by` as the date it used.
- **Derived catalog.** The entries table gains `revisit_when TEXT`; `SCHEMA_VERSION` goes 4 → 5, so
  an older file is dropped and rebuilt (the existing path for 2 and 3).
- **Agent-facing text.** Every surface that teaches `revisit_by` names `revisit_when` beside it,
  with no history: the templates `residuals`, `adr`, `laws` readmes under `src/cli/boxes/templates/`
  and their copies under `.codescout/box/templates/`, `.codescout/harness.md`, and the `box` guide
  if it names `revisit_by`.

## Done when

- A blocked entry with only `revisit_when` is valid, is not `unclassified`, falls due on the
  backstop date, and shows the phrase in the hot view and in `check`.
- Tests cover: the backstop with and without `stale_after`; both keys (the date wins); a terminal
  or open status refusing `revisit_when`; leaving blocked clears it; the `add` flag and its note;
  the derived catalog round-trip at version 5.
- `./scripts/gate.sh` is green on the worktree before the merge into `experiments`.

## Left to the builder

The name and signature of the date function, the exact refusal and note texts (one line each), and
whether the CLI `edit` verb needs a flag beyond the JSON form.
