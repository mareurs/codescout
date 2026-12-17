# A collection may hold scripts, with a scripts index

Status: approved by the operator in conversation, 2026-12-12.
Source: idea entry `2026-12-12-codescout-a-collection-may-hold-scripts-with-a-scripts-index`, in the
`consumer` repository (`docs/boxes/consumer/horizon/`). External consumer asked; this repository builds it.

## Intent

A collection that owns scripts lists them in a readme section by hand. The list grows with each
script and drifts from the folder. `fury/measures` shows it: 11 scripts, 9 of them `.ts`, listed in
`## Scripts` of its readme. The open view (`codescout box <key>`) lists only `.py` files as
`own verbs`, so a `.ts` or `.sh` script is invisible there.

The wish: a collection may choose to hold scripts. If it does, `scripts/` holds an index of them and
the collection readme names the index. A collection without scripts changes in no way.

## Goals

- One place that says what each script of a collection is and how to run it.
- `codescout box check` catches drift between that place and the folder.
- An agent that opens the box finds the scripts without a search.

## Non-goals

- No change to verbs. A `.py` file directly in `scripts/` stays a verb: core-name rule, one test, the
  door only.
- No generated index and no header grammar for `.ts` or `.sh` (see Approaches, B).
- No change to `files/<entry-key>/` or to the attachments of `system/recipes`.

## Constraints

- `scripts/` already tolerates non-verb files: only a `.py` directly in it is a verb, and `place()`
  skips `scripts/` (spec `2026-11-27-self-contained-box-design.md`). Before this change `check` is
  clean on `fury/measures`, which has `.ts` files there. After it, `check` reports that collection
  until it has a `scripts/index.md`: the finding "scripts and no index" is part of the design, so a
  collection that already holds non-verb scripts must add an index.
- The ADR `2026-11-24-a-box-carries-helper-scripts-that-are-not-verbs-a-readme` (adopted) made a
  helper script a file of its entry, with the entry as the index card, and no separate index file.
  This design must not make a second way to do the same job; the separation rule below settles it.
- Iron Law: one model per job, token economy, lenient. The index stays one short line per script.

## Approaches

- **A. A hand-written `scripts/index.md`, checked against the folder. Chosen.** Simple, any language,
  and `check` removes the drift that is the reason for the work.
- **B. An index generated from a header line of each script.** Rejected for now: it needs a header
  grammar per language, and the binary would parse `.ts` and `.sh`. It can be added over A later.
- **C. Keep only `files/<entry-key>/` (the ADR).** Not enough: the 9 `.ts` scripts of `fury/measures`
  belong to the whole collection, not to one entry.

## Design

**Separation rule** (one sentence in `.codescout/harness.md` and in the ADR entry):
a script the whole collection keeps and reruns lives in `scripts/` and in its index; a script made
for one entry, as its evidence or as a one-off, lives in `files/<entry-key>/` and that entry is its
card. A `.py` directly in `scripts/` is a verb, whatever the author meant.

**The index** is `scripts/index.md`, written by hand. One line per script that is not a verb:

    - `name.ext`: what it does, one sentence. Run: `<command>`.

Verbs are not in the index; the open view already lists them.

**The readme** names the index in one line, in the form of its other directive lines.

**`check`** adds findings for a collection that has non-verb scripts:
- a script directly in `scripts/` with no index line;
- an index line that names a file that is not there;
- scripts and no `scripts/index.md`.

A collection with no non-verb script gets no new finding. Subfolders of `scripts/` (tests, modules,
data) are skipped, as are `index.md` and tool caches.

**The open view** prints one line when an index exists, with its path and the number of scripts.

**`box new`** adds no stub. A template that ships non-verb scripts ships its own `scripts/index.md`,
and `box new` copies it like any file of `scripts/` (`list_bundle` takes every file under `scripts/`).
Built-in templates ship no scripts.

## Calls I made (the operator may change them)

- Index is hand-written, not generated (A over B).
- The index lists non-verbs only.
- A "script" for `check` is a file directly in `scripts/` with the extension `.ts`, `.js`, `.mjs`,
  `.cjs` or `.sh`. Other files directly in it (schemas, data) are not scripts. The list is a call,
  not a decision of the operator.
- The recipe attachments of `system/recipes` stay outside the index.

## Left to the builder

- The exact grammar of the readme line that names the index.
- The wording of the three findings, and the prompt surfaces and `.codescout/harness.md` text that
  the change must update in the same commit (`src/prompts/README.md`).
- After the build, a notice to the `consumer` session, so that it fills `scripts/index.md` for
  `fury/measures` and closes its idea entry.
