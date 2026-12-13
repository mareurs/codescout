---
id: '353f290fcec8794c'
kind: spec
status: draft
title: 'Box timeline: decisions, supersession and staleness'
anchors:
- src/librarian/lifecycle/write.rs#apply_status sha256:5f8ab3f50bce0f87a26fbc0a87769a090c46a4cc1752ebe1715f76166d4670e5
- src/librarian/lifecycle/relations.rs#BACKWARD_LABELS sha256:9097e26eaf243adf25be665e02e3b97bc28bf1c62529db71e6963a87af80799e
- src/cli/boxes/write.rs#supersede sha256:59a8aad8c262bc02587465d9f716cc4ce6cf346812335d2c9754029c5f684f86
- src/librarian/lifecycle/entry.rs#RESERVED sha256:05172cb7a7953db361746182ca2ad2986649e0d9e176b919c103f02f5284e7e7
- src/librarian/lifecycle/write.rs#set_anchors sha256:8189c1993f2665efcbae011b3fb3ac7eef43b0c99dbb563125b13a598c1af0cc
---

# Box timeline: decisions, supersession and staleness

**Status:** draft, 2026-11-22. Written from a brainstorming conversation with the operator (session `c49182f2`), then read by a builder check (a fresh Opus subagent); its questions are answered below. Scout record: [[knowledge-log-box-timeline-session-log]] `W-1`; the two wrong evidence claims of the first draft: `F-1`.

## Intent

A box holds work, and some of that work is a decision: a call that was made, with its reason. Today a decision is an entry with `entry_kind: decision`. Nothing says which decisions are still in force, which ones replaced which, and which ones may no longer be true because the code or the decisions under them changed.

The timeline gives every box three things:

1. **The current state.** The decisions in force, each marked fresh, suspect or unanchored. Superseded and dropped decisions are hidden.
2. **The history.** Every decision record in date order, superseded ones included, each superseded decision linked to its successor. An agent can read what was in force on a past date.
3. **Staleness.** A decision becomes suspect when the code it rests on changes, or when a decision it rests on leaves force or is itself suspect. The suspect mark names its reason.

The reader is an agent: at session start through the hot view, when it opens a box, and when it digs into why something is the way it is.

## Operator decisions (2026-11-22)

1. **Only records written on purpose go into the timeline** (choice A). A decision and a supersession are written by a verb. The timeline is not derived from every change in the box, and the status `log` of non-decision entries is not shown in it.
2. **A decision is stale when the code or the decisions it rests on change.** Time alone does not make a decision stale (the box's `stale_after` keeps its own meaning).
3. **A decision can reference decisions in other boxes**, both to rest on them and to supersede them.
4. **Approach 1: a decision is a box entry.** No separate timeline file and no librarian events.
5. **A decision leaves force only as `superseded` or `dropped`** (answer 1a). Every other status, terminal or not (`open`, `done`, `adopted`, …), keeps it in force. No entry is rewritten.
6. **Archiving does not end a decision** (answer 2a). A decision in force in an archived stream stays in force: the root views show it, and other decisions can rest on it.
7. **Dates, not timestamps** (answer 3a). The `log` grammar stays as it is; within one day the timeline orders items by entry key.

## Evidence (measured 2026-11-22 at `experiments` `9654e7d7f`)

- **Decisions today.** 7 entries have `entry_kind: decision`: 2 in `horizon` (`open`), 4 in `residuals` (3 `done`, 1 `open`), 1 in `context-migration` (`open`). A `residuals` decision filed as `done` means "decided and carried out". Later facts are added as dated body paragraphs (the gate decision in `residuals` has three); the entry `log` does not record them.
- **Supersession is not used.** No file under `docs/trackers/` has a `**Supersedes:**` line, although the horizon readme defines one.
- **File-level anchors are mostly noise.** `workspace(action="status")` reports 36 of the 49 memory topics with anchors as stale (73%). The changed files are mostly `CLAUDE.md`, `src/server.rs`, `src/tools/core/types.rs` and `src/agent/mod.rs`, which change every day. A whole-file hash cannot tell a change to the anchored part from any other change.
- **Citations cross boxes, and nothing resolves them across boxes.** 33 distinct `[[key]]` citations appear in the ledgers and streams. The one production caller of `LifecycleTree::build` is `load_collection_dir_in` (`src/librarian/lifecycle/collection.rs:316`), which passes one folder. The repository-wide loader `load_docs` and `lifecycle_findings` (`src/librarian/lifecycle/scan.rs:205`, `:252`) are called only from tests. `codescout box <key> check` states its scope: "a cited target in another folder is not checked" (`src/cli/boxes/check.rs:78`).
- **The repository-wide document set is large.** `git ls-files '*.md'` gives 3152 files, 461 of them under `docs/trackers/`. `load_docs` would read all of them.
- **Keys can collide.** The cutover dry run of 2026-11-16 found 54 key collisions in the catalog. Bug `docs/issues/2026-11-14-lifecycle-create-checks-key-uniqueness-then-writes-so-parallel-creates-can-share-a-key.md` is open. `closed_dates` keeps the later date when two documents share a key, with no report.

## What exists (read 2026-11-22)

- **The entry log.** `log` is a reserved frontmatter key (`RESERVED`, `src/librarian/lifecycle/entry.rs:21`, 7 names). `apply_status` (`src/librarian/lifecycle/write.rs:271`) appends one item per status write: `<date> <status> created`, `<date> <from> -> <to>` or `<date> <status> confirmed`, with the actor `codescout:<session-id>`. A re-confirmation of the same status sets `status_since` to today and appends a `confirmed` item (an item equal to the last one is not appended again). The grammar (`src/librarian/lifecycle/log.rs`) carries a date, not a time.
- **Reserved names are refused at the door.** `render_entry` (`write.rs:661`) and `apply_fields` (`write.rs:419`) refuse every reserved name as a field, so `doc(create)` and `doc(update)` cannot write one.
- **Relations.** A relation is a column-0 `**Label:** [[key]]` line in the body (`src/librarian/lifecycle/relations.rs`). `Supersedes` and `Promoted from` are the backward labels (`BACKWARD_LABELS`). `cited_target_closed` (`src/librarian/lifecycle/checks.rs`) fires on a live entry whose forward relation target has a `closed` date after the entry's `status_since`. `checks.rs` is pure by contract (no git, no clock, no filesystem), and its one production consumer is `src/librarian/tracker_migration/check.rs:618`, on one collection.
- **The box check is another module.** `codescout box <key> check` runs `findings()` in `src/cli/boxes/check.rs`: tree problems, log disagreements, shadowed scripts, unread files, over one folder. It does not use `lifecycle::checks` or `CHECK_NAMES`.
- **Supersession elsewhere refuses entries.** `doc(link, rel=supersedes)` refuses a lifecycle entry (`src/librarian/tools/link.rs:196`). `event_create` refuses `status_change` and the `field_patch` of a reserved name on an entry, and a `note` or `superseded_by` event on an entry gets no text twin (test `a_flagged_ledger_or_entry_document_gets_no_text`), so it is only a row in the machine-local catalog.
- **Memory anchors.** `src/memory/anchors.rs` keeps an `.anchors.toml` sidecar per memory topic: whole-file SHA-256 hashes (`src/memory/hash.rs`) of every path written in backticks in the memory text. `machine_local` keeps out paths that `.gitignore` names, because a committed hash of a machine-local file has no fixed point.
- **Offline symbols.** `crate::ast::extract_symbols` and `extract_symbols_from_text` (`src/ast/mod.rs`) extract symbols with tree-sitter for Rust, Python, Go, Java, Kotlin, TypeScript, Bash, CSS and HTML, with no language server. `SymbolInfo` (`src/lsp/symbols.rs`) carries `name_path`, `start_line`, `end_line` and `children`.
- **Box verbs.** On `experiments` the core verbs are `check`, `find`, `help`, `list` and `show` (`CORE`, `src/cli/boxes/core.rs`). Branch `feat/box-core-part-2-20261121` (not merged; session `913e8652`) adds `add`, `now`, `edit` and `close`. `add` runs the commit step right after the create; `close <entry> <status>` moves an entry to a terminal status with a `## Closed` section; `now`, `edit` and `close` commit nothing and print a commit line. Branch `feat/box-batched-commits-20261122` (not merged) adds `commit: batched`, which records the bytes before and after each write.
- **The commit step.** `commit_with` (`src/cli/boxes/commit.rs:171`) commits the files the run created, under `commit: new-entries`, and refuses any path outside the one box folder (`commit.rs:106`, "outside the box folder"). So it can never commit both files of a cross-box write.
- **Hot view.** The companion's session-start hook `hot-view.mjs` runs one `codescout hot-view <key>` per collection with a 3000 ms timeout. `hot-view` reads one folder, no catalog and no git object.
- **Lifetimes.** Box lifetimes spec D2 (`docs/superpowers/specs/2026-11-21-box-lifetimes-templates-promotion-design.md`) says a stream or scratch entry ends in exactly three ways: `done`, `promoted`, `dropped`. The binary judges by status class only; the three names are a template convention.

## Goals

- `codescout box <key> decisions` answers "what is decided now in this box" in one call, with each decision marked fresh, suspect or unanchored.
- `codescout box <key> timeline` answers "what happened, and what replaced what", and `codescout box timeline` does so across boxes.
- A decision that the code or another decision has overtaken is marked suspect at the next read, with its reason.
- A suspect mark is cleared only by a written record: a reaffirmation, a supersession, or any other status change (D4).
- The hot view shows suspect decisions, so the staleness reaches a session without a query.

## Non-goals

- **Cross-repository references.** `local_target` (`checks.rs:263`) drops a `repo/key` citation; this design keeps that.
- **Partial supersession.** A decision that keeps part of an old one supersedes the whole of it and restates the part it keeps.
- **Detecting body amendments.** A change of a decision's body is not logged (box spec § 7). By convention an amendment that changes the decision is a supersession; nothing enforces it.
- **The librarian event store.** No `event_create` kind, no catalog row, no change to `state_at` or `freshness`.
- **Suspect state on a past date.** `decisions --at <date>` shows what was in force then, not whether it was fresh then (that needs the code as it was).
- **A time of day** (operator decision 7).

## Anti-goals

- **A flag agents learn to ignore.** If most decisions are suspect most of the time, the feature has failed, as the memory anchors at 73% show. Anchors are symbols, and the writer chooses them.
- **A stored staleness flag.** A stored `suspect: true` drifts from the code. Staleness is computed at read time and never written.
- **A second record of one fact.** The supersession lives in the files: the `**Supersedes:**` line of the new decision and the `superseded` status (with its `log` item) of the old one. No catalog row, no sidecar, no event.
- **A silent wrong target.** A key that resolves to two documents is refused, never guessed.
- **A hash no code ever had.** No caller supplies a hash; the binary computes every one from committed code.

## Constraints

- The file is the record, a commit is transport (box spec § 7). Every timeline fact is committed text.
- Only the lifecycle write path edits an entry's frontmatter (box spec § 7), so anchors go in frontmatter.
- Box core part 2 must land first: the write verbs build on its `add` and `close`.
- A new core verb name is reserved in every box. No box has a script named `decisions`, `timeline`, `supersede` or `reaffirm` today (checked 2026-11-22: `.codescout/scripts/` holds `albert-feedback/file.py`, `horizon/add.py`, and `frictions/` and `residuals/` scripts with other names).
- The card that teaches the core is at most 800 bytes (a test holds the number); part 2 measured 771.
- The hot view runs once per collection within 3000 ms at session start.

## Approaches

1. **A decision is a box entry (chosen).** Supersession is a relation line plus a status; anchors are a reserved frontmatter key; the timeline is a read-only view over the entries. It reuses keys, `[[key]]` citations, `log`, `list`, archiving and the box verbs, and it does not depend on identity plans E4 to E8. It costs a two-file write for a supersession, a cross-box key index, an amendment of lifetimes D2, and a readme change in each box that holds decisions.
2. **One append-only timeline file per box.** A true event log, but the file cannot live in the collection folder (a `.md` there is an entry, any other file is `collection_invalid`), cross-box references need a new identifier grammar (a ledger prefix has one owner per repository and at most three letters), every append goes to one hot file that conflicts on merge, and nothing enforces append-only.
3. **Librarian events on entries.** Reuses the event format and readers, but `patch.body` can remove an `## Events` section without a trace, events cannot change an entry's status, the store is mid-migration (E4 to E8), and the replay defects of `state_at` would become timeline defects (bugs `docs/boxes/quality/bugs/2026-11-22-freshness-reads-superseded-only-when-superseded-by-is-the.md` and `docs/boxes/quality/bugs/2026-11-22-state-at-seeds-the-past-frontmatter-from-the-current-row-so.md`).

## The design

### D1: a decision is an entry of kind `decision`

A box holds decisions when its readme declares the entry kind `decision` and the status `superseded` with the class `terminal`.

- **In force** means any status except `superseded` and `dropped` (operator decision 5). A `done` or `adopted` decision is in force: it was decided and carried out.
- **Superseded** means the status `superseded`. **Withdrawn without a successor** means the status `dropped`.
- **Archiving does not change force** (operator decision 6). A decision in force in an archived stream folder stays in force and resolvable.
- All 7 existing decisions are in force as they are (4 `open`, 3 `done`).

Lifetimes D2 gains one sentence: an entry of kind `decision` may also end as `superseded`. The binary needs no change for that, because it judges by class.

The **date a decision left force** is the date of the first `log` item whose new status is `superseded` or `dropped`; for an entry with no such item, its `closed` date when its status is `superseded` or `dropped`. This date drives D4 reason 2 and `decisions --at`; the `closed` date of a `done` decision does not.

### D2: supersession is a relation line and a status, written by `supersede`

`codescout box <key> supersede <old>... [--title T] [--text body -] [--anchor A]... [JSON]` writes a new decision in box `<key>` that replaces each `<old>`.

1. **Refuse before any write** when: an `<old>` does not resolve to exactly one entry in the repository (an ambiguous key names every file it fits); an `<old>` is not of kind `decision`; an `<old>` has left force already; the box of an `<old>` or the box `<key>` does not declare `superseded: terminal` or the `decision` kind; an anchor cannot be hashed or its file differs from `HEAD` (D3).
2. **Write the new entry** with the create path of `add`, but without `add`'s commit step: kind `decision`, one `**Supersedes:** [[<old>]]` line per target at the top of the body, the anchors in frontmatter.
3. **Close each old entry** with the path of `close <old> superseded`, with the reason line `**Superseded by:** [[<new>]]` (a column-0 label line, so the reader follows it as the successor link without scanning other boxes). A `## Closed` section that the old entry has already keeps its text, and the line is appended to it; otherwise the section is created. The old body is not otherwise changed. Its `log` gets `<date> <from> -> superseded <actor>`.
4. **Commit.** Under `commit: new-entries` the verb commits nothing and prints one commit line that names every file it wrote (`commit_with` refuses paths outside one box folder, and committing the new entry before step 3 would publish the half-done state). Under `commit: batched` the batch records every file.

`<old>` may be in another box, and may be in an archived stream.

**A failure between steps 2 and 3** leaves a new decision whose target is still in force. The `check` of the new decision's box reports it as `supersedes_target_live` (the entry, the target, and the command `codescout box <target box> close <old> superseded`). The read views show both decisions in force, the new one with the note `supersedes <old>, which is still in force`.

**A hand-written `**Supersedes:**` line** (without the verb) is read the same way, and the same finding reports it until the target leaves force.

### D3: anchors are symbols, hashed by the binary, in a reserved frontmatter key

An anchor names what a decision rests on in the code or the docs. The writer chooses it with `--anchor`:

| Form | Example | What is hashed |
|---|---|---|
| `path#name_path` | `src/cli/boxes/open.rs#open_box`, `src/cli/boxes/core.rs#CORE` | the text of the symbol whose `name_path` matches, lines `start_line..=end_line` from `crate::ast::extract_symbols` |
| `path#heading` (a `.md` file) | `docs/RELEASE.md#Commit Discipline` | the section under that heading, to the next heading of the same or a higher level |
| `path` | `scripts/gate.sh` | the whole file |

```yaml
anchors:
- 'src/cli/boxes/open.rs#open_box sha256:3f9c…'
- 'scripts/gate.sh sha256:91ab…'
```

- `anchors` becomes the eighth `RESERVED` name. The door refuses it as a field (`render_entry`, `apply_fields`), and it stays refused there: the `doc` tool and `codescout call doc` get no `anchors` parameter. Only the core verbs `supersede`, `reaffirm` and `add` (for kind `decision`, with `--anchor`) write it, through `DocDoor::set_anchors`, a trait method whose default refuses; only the command-line door (`LibrarianDoor`) implements it, in-crate, from targets whose hashes the binary computes. Box functions reach a file only through the `DocDoor` (box core part 2), and its JSON `call` refuses reserved names, so the method is the one seam that adds no public parameter. The MCP memory route keeps the default refusal; the timeline verbs are command-line verbs. *(Writer's call, revised in the plan scout, session log `F-2`.)*
- One item is one line, `<target> sha256:<hex>`, so the list stays readable in a diff and needs no nested YAML.
- The hash is SHA-256 of the target text with line ends normalised to LF and trailing whitespace removed from each line, so a CRLF checkout and a whitespace-only change do not mark a decision suspect. The normaliser also drops trailing blank lines. *(Task 1 ruling.)*
- **What a symbol target covers.** The text of a Rust symbol is the range `extract_symbols` gives (`start_line..=end_line`). A doc comment or an attribute above the symbol lies outside that range, so an edit to it does not mark a decision suspect. *(Task 1 ruling; answers the first "Not verified" item on `end_line`.)*
- **A target has one separator.** `path#name` splits at the first `#`. It has no escape for a path that holds `#`, and no way to tell apart two headings with the same text; such a file can be anchored only as a whole file. *(Task 1 ruling, a known limit; see `docs/conventions/parsers-over-a-namespace.md`.)*
- **At write time the target must be committed as it is:** a write verb refuses an anchor whose file differs from `HEAD` (staged or unstaged), so a committed hash always matches committed code. *(Writer's call.)*
- **At read time the hash is taken from the working tree**, so an agent sees at once that its own uncommitted edit touches a decision. Two machines with the same commit and a clean tree give the same answer. When the changed anchor's file also differs from `HEAD`, the reason reads `anchor X changed (the file has uncommitted edits)`, so a reader knows that `reaffirm` is refused until the file is committed. *(Writer's call; the last sentence is the fix of `2026-12-13-design-question-check-judges-an-anchor-against-the-working`.)*
- `path#name_path` on a file with no tree-sitter grammar is refused at write time and names the whole-file form. A path that `.gitignore` names is refused (the reason of `machine_local`). A path outside the repository is refused.
- A decision may have no anchors. It is then **unanchored**, a state of its own: not fresh and not suspect.

### D4: suspect is computed at read time

A decision in force is **suspect** when at least one reason holds. Each reason is shown.

1. **An anchor changed:** its target text hashes to another value. **An anchor is gone:** the file is missing, or no symbol or heading matches (a rename shows as gone).
2. **Something it rests on ended after this decision's `status_since`:** a forward relation (`**Rests on:**` and every other non-backward label) cites
   - a decision that left force (D1) after `status_since`; the reason names how: `superseded by [[new]]` or `dropped`; or
   - a document that is not a decision (a bug, a spec, a residual) with a `closed` date after `status_since`, as `cited_target_closed` does today.
3. **A decision it rests on is suspect for reason 1 or 2.** The reason reads `rests on [[b]], which is suspect`. It goes one level only: a decision that rests on this one does not inherit it.

Resolving a citation across boxes. *(Writer's call.)*

- The reader builds a key index from the file names of the markdown that git lists, tracked and untracked-but-not-ignored (`git ls-files --cached --others --exclude-standard`; every project has git): key to repository path. Untracked files count because `supersede` under `commit: new-entries` commits nothing, so a new decision stays untracked until the operator commits (box spec §7: the file is the record, a commit is transport). A tracked file that is gone from the disk names no document. It parses only the files that the decisions cite, and for reason 3 the files those cited decisions cite. It never parses the 3152 files.
- Only a citation whose key maps to exactly one file counts. A key that maps to two or more files is shown as `rests on [[k]], which names 2 documents` and makes the decision suspect, because the reader cannot tell which one it rests on. A key that maps to no file is shown as `rests on [[k]], which names no document` and makes the decision suspect too: a deleted or renamed decision is a change under it. *(Writer's call.)*
- Nothing is written when an agent reads.

**Clearing a suspect mark.** `codescout box <key> reaffirm <entry> [--anchor A]... [--text reason -]` records that the decision still holds:

- It re-confirms the status through `apply_status` (a `confirmed` log item, `status_since` today), which clears reason 2 for everything that ended before today. Any status change (for example `close X done`) moves `status_since` and so clears reason 2 too; a `close` is a written record but not a reaffirmation.
- It re-hashes every anchor, or replaces the anchor list when `--anchor` is given, which clears reason 1 (with the `HEAD` rule of D3).
- It adds the reason, when given, as a dated paragraph under `## Reaffirmed` in the body.
- It does not clear reason 3: that clears when the decision it rests on is reaffirmed or superseded. The mark is fixed at its source.
- It refuses a decision that has left force. A decision in an `archive/` folder cannot be reaffirmed, only superseded: the refusal names `supersede`, which reaches it (D2).

### D5: the read views

- `codescout box <key> decisions [--at <date>] [--json]`: the decisions of box `<key>` in force, each with its state (fresh, suspect with reasons, unanchored), title, key, status and `status_since`; then one line with the count of superseded and dropped decisions that are hidden. `--at <date>` lists the decisions in force on that date: `created` on or before it, and not left force on or before it (D1); it shows no fresh or suspect state, and a line reads `- [[key]] created <date>: <title>`. Without `--at`, a text line reads `- [[key]] <status> since <status_since>, <state>: <title>`, with the reasons and notes indented below it; the date prefix of the key carries `created`, and `--json` carries `created` and `status_since` both.
- `codescout box <key> timeline [--since <date>] [--entry <entry>] [--json]`: the history of the decisions of box `<key>`, oldest first. One line per item: `created` (from the `log` item that records the creation, or from the `created` field and the first status the log shows when the log holds no such item), every status change and confirmation from `log`, and every supersession, written as `<old> superseded by <new> (<box>)`. Same date: ordered by entry key (operator decision 7). `--entry` follows one decision's chain of predecessors and successors across boxes.
- `codescout box decisions` and `codescout box timeline` (the root, no key): the same over every box of the repository, archived stream folders included (operator decision 6). `decisions` and `timeline` join `help`, `new` and `scratch` as reserved keys (`RESERVED_KEYS`, `src/cli/boxes/new.rs`), so no box can take either name. *(Writer's call.)*
- **The open view** (`codescout box <key>`) adds one line when the box holds decisions: `decisions: N in force, M suspect (codescout box <key> decisions)`.
- **The hot view** shows a suspect decision as a hot entry with the flag `suspect` and its first reason, ranked with the `stale` and `revisit due` flags. It uses the same key index as D4. If the measurement of build step 2 shows that the index does not fit the 3000 ms budget of `hot-view.mjs` beside the other collections, the hot view shows reason 1 and same-box reasons only and says so in its scope line. *(Writer's call.)*
- **`codescout box <key> check`** (`findings()` in `src/cli/boxes/check.rs`) gains two findings, for the decisions of box `<key>` only: `supersedes_target_live` (D2) and `suspect` (one per suspect decision). A suspect decision makes the `check` of its own box exit 1, and the `check` of no other box. Its scope line changes to say that cited decisions in other folders are read for these two findings. The pure `lifecycle::checks` module and `CHECK_NAMES` do not change. *(Writer's call.)*

### D6: what changes for existing boxes and documents

- `horizon`, `residuals` and `context-migration` hold decisions: their readmes gain `superseded: terminal` (and `decision` in the kinds where it is missing). The other boxes are unchanged until they hold a decision.
- The 7 existing decisions get no anchors (no backfill). They show as unanchored until someone reaffirms them with `--anchor`.
- The horizon readme's sentence on `**Supersedes:**` and the box templates (`.codescout/templates/` and the built-in ones) teach `supersede`.
- Lifetimes D2 gains the sentence in D1.

## How the parts connect

```text
decision entry (committed markdown, any box, archived streams included)
  frontmatter: status, status_since, closed, log[], anchors[]
  body:        **Supersedes:** [[old]]   **Rests on:** [[other]]
        |
        | key index (file names of tracked .md) -> parse only cited files
        v
  timeline module: in force? left force when? suspect reasons? chains? items by date
        |                                   ^
        |                                   | anchor hasher: crate::ast, heading parser, sha256
        v
  views: decisions | timeline | open-view line | hot view flag | box check findings

write verbs (core, Rust): supersede = create (no commit) + close... + one commit line
                          reaffirm  = apply_status(confirmed) + re-hash (HEAD rule)
```

The timeline module takes the documents and a function that hashes an anchor target, so its tests run on fixtures and need no checkout. The I/O (git file list, file reads, hashing) sits in a thin layer around it, apart from the pure `lifecycle::checks`.

## Tests that decide it

- A decision with one symbol anchor turns suspect when that symbol's body changes, and stays fresh when another function of the same file changes. This is the test against the 73%.
- A whitespace-only or CRLF change of the anchored symbol leaves it fresh.
- A renamed symbol turns the anchor gone.
- `supersede` in box A of a decision in box B: the new entry has the `**Supersedes:**` line; the old entry has status `superseded`, a `## Closed` section citing the new one, and a `log` item; `decisions` of B hides the old one; `timeline --entry` shows the chain; nothing is committed and the printed commit line names both files.
- `supersede` refuses, with nothing written, for an ambiguous key, a non-decision, a target that left force, a box without `superseded: terminal`, and an anchored file that differs from `HEAD`.
- A new decision written without step 3: `check` of its box reports `supersedes_target_live` and names the command.
- A rests on B, B superseded after A's `status_since`: A is suspect with `superseded by`; after `reaffirm A`, A is fresh. B suspect for an anchor: A shows reason 3; `reaffirm A` keeps it; `reaffirm B` clears both.
- A rests on a `done` decision D: A is not suspect (operator decision 5), although D has a `closed` date after A's `status_since`.
- C rests on A, A rests on B, B suspect: C is not suspect (one level).
- A decision in force in an archived stream: it shows in `codescout box decisions`, and a decision that rests on it is not suspect for that reason.
- `decisions --at` a date between a decision's creation and its supersession lists it; a date after does not.
- An anchor on a `.gitignore`d path is refused at write time.
- A read changes no file, and two runs on the same clean tree give byte-identical `--json` output.

## Build order (proposal)

1. Land box core part 2 (outside this design).
2. Measure: the key index over the listed markdown and the parse of the cited files, on this repository, release build; compare with the 3000 ms hot-view budget. *(Measured in Task 3, 3154 markdown files: the listing and index 122 ms cold, `load_all_decision_boxes` 76 ms, 155 documents parsed. Both are far under 3000 ms, so the hot view keeps cross-box reasons.)*
3. The anchor hasher: parse a target, hash a symbol, a heading section or a file; normalisation; refusals. Pure, with fixtures.
4. `anchors` as a reserved name: `parse_entry` reads it, `validate_entry` checks the item grammar, the lifecycle write function writes it.
5. The timeline module: in force, left-force date, suspect reasons, chains, items, `--at`. Pure, over parsed documents.
6. The read verbs `decisions` and `timeline` (box and root), the open-view line.
7. The write verbs `supersede` and `reaffirm`, on part 2's create and close paths.
8. Box `check` findings and the hot view flag.
9. Readmes, templates, lifetimes D2 and horizon readme text.
10. Measure: anchor the existing decisions where it makes sense, then read the suspect rate after two weeks of normal work.

## Left to the builder

- Where the timeline module and the I/O layer live (`src/librarian/lifecycle/` beside `checks.rs` is the natural place for the pure part), and whether the anchor hasher shares code with `src/memory/hash.rs`.
- The exact text of each line and refusal, within the box rule that a refusal starts `NOT DONE —` or `NOT SHOWN —` and exits 2.
- Whether the card can hold the four new verbs in 800 bytes, or `help` lists them on a second line.
- The JSON shapes, as long as they carry the same facts as the text.

## Not verified

- Whether the open view and the hot view have room for one more line within their byte budgets (the box core part 1 memory records `box frictions` over the inline budget).
- Whether `extract_symbols` gives a stable `name_path` for every grammar listed (for example a Rust `impl Trait for Type` method). `end_line` does not cover attached doc comments (see D3).
- Whether `commit: batched` records a file outside the box folder (the second file of a cross-box `supersede`); read the batched-commits branch before build step 7.

## Builder check (2026-11-22)

A fresh Opus subagent read the first draft as a builder. Its six questions and six contradicted claims, sorted:

- **Answered by the operator:** which statuses keep a decision in force (decision 5); what happens when a stream ends (decision 6); dates or timestamps (decision 7).
- **Settled by the writer** (each marked *Writer's call* in the text): the write path of `anchors` (D3); which `check` gets the findings and which box exits 1 (D5); the cross-box reader and its cost (D4, build step 2); hot-view scope if the budget is too small (D5); working tree versus committed blob (D3); the commit of a cross-box `supersede` (D2).
- **Corrected claims:** the 7 decisions are not all `open`; no production path resolves a citation across boxes; the box `check` is `src/cli/boxes/check.rs`, not `CHECK_NAMES`; `commit_with` refuses paths outside one box folder; the document set is 3152 files, not about 100; `.codescout/scripts/` holds four script folders. Session log `F-1` records the first two.

## Writer's calls (to check while reading)

1. `anchors` is written only by core verbs; the `doc` door gets no parameter; the binary hashes (D3).
2. Write verbs refuse an anchor whose file differs from `HEAD`; reads hash the working tree (D3).
3. Cross-box citations resolve through a key index of tracked markdown file names, parsing only cited files; an ambiguous key makes the decision suspect (D4).
4. The two findings go into `codescout box <key> check`, only for the box's own decisions; `lifecycle::checks` is unchanged (D5).
5. The hot view drops cross-box reasons only if the measurement says it must, and says so in its scope line (D5).
6. `supersede` commits nothing and prints one commit line (D2).
7. Suspect propagates one level (D4); reaffirming a decision does not clear a mark inherited from a suspect decision it rests on.
8. A `## Reaffirmed` section in the body holds reaffirmation reasons (D4).
9. `anchors` reaches the file through `DocDoor::set_anchors` (default: refuse), implemented only by the command-line door; the timeline verbs are not on the MCP memory route (D3, session log `F-2`).
10. A citation whose key names no document makes the decision suspect, like an ambiguous one (D4).
11. The old decision's `## Closed` section holds `**Superseded by:** [[new]]` as a label line, the successor link the reader follows (D2).
12. `decisions` and `timeline` become reserved box keys (D5).
