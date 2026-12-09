---
kind: spec
status: approved
title: 'Anchored specs: a spec or plan names the code it rests on, and a change to that code reaches the author of the change and the next reader'
tags:
- anchors
- specs
- claim-decay
- pre-commit
- engines
topic: anchors on specs and plans
anchors:
- src/librarian/lifecycle/anchor/document.rs#in_scope sha256:f7df23d84d5c41c581ebddbd238559edce013eb406bec30a8e9f27986c58d6d9
- src/librarian/lifecycle/anchor/drift.rs#doc_drift sha256:18b8d31ccb7b15d923826a29f77e8bff37976ef804c86388a40d8bb5ec4590cd
- src/cli/anchor_gate.rs#judge sha256:7c77e30329986d29084ec7c10c3201ed63e806fc98fa982969fb9e8ddea14eb7
- src/engines/emitters.rs#emit_stale_anchors sha256:f0d5fd7590f28858854266ca6cd7d1625fdaa4982f462acd7adefb19bfb7f2d3
- src/cli/anchors.rs#set sha256:9586f8d47b26062d61322c8f8ba5e6e870872fc33e87f8a7762ee1a88c136deb
- src/librarian/lifecycle/write.rs#set_document_anchors sha256:8653af99ca8f32774452eb1fdfa492475af1a423fee78b66e3c0f9f0cc2aebcb
---

# Anchored specs

**Status:** approved by the operator on 2026-11-29 ("yes, go with the split", after the builder check). Written by claude-plugins session `8c541498` after the operator approved the direction ("it's perfect, go"): scope specs and plans, alarm at commit time and at read time, both on the existing anchor mechanism.
**Rests on:** the decision anchors of the box core (`src/librarian/lifecycle/anchor/`), the reverse index `anchored_at` (`src/librarian/lifecycle/anchored.rs`) and the engine `anchored-entries` (`src/engines/emitters.rs`).

## Intent

A spec or a plan states facts about the code: a type has these variants, a function reads this variable, a loader accepts this folder. When a later commit changes that code, the spec goes false and nothing tells anyone. A session then amends or builds from the false text.

The operator wants this to stop repeating. On 2026-11-29 one session met it twice in one hour:

- `docs/superpowers/specs/2026-11-21-box-lifetimes-templates-promotion-design.md` D1 built the scratch box on `Lifecycle::Temp` and `templates::Lifetime::Scratch`. On 2026-11-24 commit `a9c76f40f` removed `templates::Lifetime::Scratch` as unused, and commit `221f46ca4` removed the enum `Lifecycle` with `Temp`. The spec still named them five days later, and an amendment that day (`5ae8c49ca`) did not see it. The operator caught it ("check for temp").
- The same spec named `HARNESS_SESSION_VARS` as the session source of the scratch box. The box verbs resolve owners through `Session::from_env()` (`src/cli/boxes/core.rs:211`). That one was a writer error on the day of writing, not decay; this design does not claim to catch it.

The class has a ledger: `docs/boxes/quality/claim-decay/` ("the defect is not the wrong text. It is the missing repair trigger"). This design gives specs and plans a repair trigger.

## What exists (read 2026-11-29 at `b28c78d6a`)

- **Anchors.** A box entry may declare `anchors:` in its frontmatter, items `path#name_path sha256:<hex>`, `path.md#heading sha256:<hex>` or `path sha256:<hex>` (`parse_target`, `Anchor::render`). The hash is SHA-256 of the normalised text of the target (`hash_text`, `target_text`; symbols are cut with `crate::ast`, no LSP). `prepare` turns targets into anchors only for files committed as they are.
- **Writers.** Only the box verbs write the key: `add --anchor`, `reaffirm <entry> [--anchor]` (re-hash; `--anchor` replaces the list), `supersede --anchor` (`src/cli/boxes/core.rs`). The `doc` door refuses the reserved key. `lifecycle::write::set_anchors(doc, anchors)` is the one function that writes it. It first runs `read_entry_ignoring_anchors(doc)`, which runs `parse_entry` and so requires `entry_kind`, `title`, `status`, `status_since` and `created` (`src/librarian/lifecycle/entry.rs:26-28`, `write.rs:266-276`): it refuses every spec today. `LibrarianDoor::set_anchors` (`write_anchors`, `src/librarian/tools/lifecycle_anchors.rs`) also refuses a document that does not place as a lifecycle entry.
- **The rule of `prepare`.** A target is hashed only when its file equals `HEAD` in the working tree and in the index; otherwise `PrepareError::Differs` (`src/librarian/lifecycle/anchor/prepare.rs:28-29`). An anchor is therefore written only after the code it names is committed.
- **Judging.** `anchor_reasons(meta, hash)` (`src/librarian/lifecycle/timeline/mod.rs:190`; it takes an `&EntryMeta`, so a spec needs a form that takes the anchor list) gives `AnchorChanged` or `AnchorGone` per anchor, with `hash_in_worktree` / `WorktreeHasher` (`timeline/load.rs`). The box views mark such an entry `SUSPECT`.
- **Edit-time push.** `anchored_at(root, rel_path)` indexes the live entries of every collection under `docs/boxes/` by the files they anchor. The engine `anchored-entries` pushes them, once per agent, after any codescout tool call that names that file (`src/tools/core/types.rs` around line 1878; `emit_anchored_entries`).
- **Commit gates.** `scripts/pre-commit-run.sh` runs named checks. `codescout key-gate --staged` reads the index and `HEAD` from git only and refuses only problems the commit adds. `scripts/pre-commit-orphaned-citations.sh` warns when a commit moves a cited path. Nothing looks at symbols.
- **The population.** 229 files in `docs/superpowers/specs/`, 404 in `docs/superpowers/plans/`. No spec has `anchors:` in its frontmatter (`2026-11-22-box-timeline-design.md` shows the key only in an example at line 138). 149 specs and 312 plans have no frontmatter at all. Of the specs, 79 declare a `status:` in their frontmatter: 23 `active`, 3 `approved`, 44 `draft`, 1 `proposed`, 7 `archived`, 2 `done`. `docs/superpowers/plans/` also holds the hidden folders `.buddy/`, `.codescout/` and `.claude/`.

## Goals, non-goals, anti-goals

**Goals**

- A spec or plan can name the code it rests on, in the same anchor format as a box entry, with one command.
- A commit that removes or renames an anchored target (the target is **gone**) warns its author, naming the document and the target, before the commit lands.
- An agent that touches an anchored code file is told which live documents rest on it (the existing push, wider corpus).
- An agent that reads an anchored document whose anchors **changed** or are gone is told so, once, with the targets and the repair command. This is the only place a changed body reaches anyone (operator decision 2026-11-29, below).

**Non-goals**

- Catching a spec that was wrong on the day it was written (the `HARNESS_SESSION_VARS` case).
- Anchoring the 633 existing files. Backfill is operational: the live specs first (see Build order).
- Box entries in the commit gate. Their whole-file anchors sit on busy files (`src/cli/boxes/files.rs` 8 times, `write.rs` 5, `promote.rs` 4); they join after the gate's noise is measured on specs (S4).
- Hashing uncommitted code. `prepare`'s rule stays for every caller.
- Specs outside `docs/superpowers/` (memories, `CLAUDE.md`, convention docs). A later wave, after this one shows its value.
- Deriving anchors from the prose of a spec.

**Anti-goals** (failure even if every command works)

- A second anchor format, hash or writer beside the box one.
- A warning that fires on every commit touching a busy file (`server.rs`), so agents learn to skip it.
- A read-time line on a document whose anchors are fresh.
- A commit refused because the code moved: the code is allowed to move; the document must follow.
- Bookkeeping on every commit: a re-hash asked of an author whose commit only changed the body of an anchored symbol.

## Approaches

**A. Anchors on specs and plans, one command to write and show them, the existing index, engine and hasher, and a commit gate.** (chosen) The anchor format, `prepare`, `anchor_reasons` and the `anchored-entries` push are reused. New: a command that addresses a document by path, a write core that does not require an entry, the index reads two more folders, a read-time line, and `codescout anchor-gate --staged`. Cost: one new command surface; it is named after what it writes.

**B. Move specs and plans into a box** (`docs/boxes/design/specs`). Every box mechanism would apply with no new code. Rejected: the superpowers skills write to `docs/superpowers/specs` and `plans` by fixed path, so new documents would land outside the box; 633 files would move and their citations break.

**C. Check citations instead of anchors.** Parse the backticked paths and symbols in every spec and compare with `git log`. It covers all 229 specs with no writer work. Rejected as the mechanism: a cited busy file changes daily (anti-goal 2), and prose does not say which citation the spec rests on. It may later seed suggestions for backfill.

**D. A process rule.** "Read the mechanism paragraph against the code before you amend a spec." It exists in substance as the reconnaissance seam class "stale substrates" and failed on 2026-11-29. Rejected as the fix: a convention that asks for care is the shape that failed (the words of `scripts/resident-scratch.sh`).

## Decisions

### S1 — Where anchors may live

A document under `docs/superpowers/specs/` or `docs/superpowers/plans/` may carry `anchors:` in its frontmatter, in exactly the box format. A document there is **live** unless its `status:` is one of `archived`, `done`, `complete`, `shipped`, `superseded`, `validated`; a missing `status:` counts as live.

**Change scenarios absorbed:** a spec's code moves; a spec ends and its anchors stop alarming.
**Confidence:** high for the format; medium for the live list, which comes from the statuses counted above.

### S2 — One command: `codescout anchors <doc>`

- `codescout anchors <doc>` prints each anchor with `fresh`, `changed` or `gone (why)`, and the document's live state.
- `codescout anchors <doc> --anchor TARGET...` replaces the list with the given targets, hashed by `prepare`; it is also the repair after a change ("re-hash" = give the same targets again).
- `codescout anchors <doc> --drop TARGET` removes a stored target by its displayed name and keeps the remaining hashes. It accepts a missing target's stored name, can be repeated to remove several anchors, and refuses an unknown target or an unreadable anchor list before writing.
- `codescout anchors <doc> --reaffirm` re-hashes the targets the document already holds. A list that holds an item that does not read is refused, with the item named: `--anchor` gives the list again.
- A target may be given as `path:line`. The command turns it into `path#name_path` of the innermost symbol that holds the line, and prints one line saying what it understood. Agents cite `path:line` in specs by habit; this accepts what they meant.
- It writes through the same write core as `set_anchors` (calls Q2 of the builder check, writer's call): the frontmatter edit that sets or removes `anchors` becomes the shared core, and the entry check (`read_entry_ignoring_anchors`) moves to the box callers. For a spec the command requires only frontmatter that parses. A spec with no frontmatter gets a block that holds only `anchors:`; the command invents no `kind` or `status`, so such a spec stays live by S1.
- It commits nothing and prints the git line to run, as the box verbs do.
- `<doc>` outside the two folders is refused with one line that names `codescout box <key> add|reaffirm --anchor` for box entries.

**Why a new command:** the box verbs address an entry by box key; a spec has none. **Cost:** one surface (IRON LAW 1); its verbs mirror `reaffirm --anchor`, so nothing new is taught.
**Confidence:** medium for `path:line`; high for the rest.

### S3 — Edit time: the existing push, wider corpus

`anchored_at` also indexes the live specs and plans of S1: the Markdown files under `docs/superpowers/specs` and `plans` whose frontmatter `status` is not an ended one and that carry at least one anchor that reads. A folder whose name starts with `.` is not entered. `AnchoredEntry` carries the document's path in `doc` and no box key. The index lists box entries first, then documents by path.

A call that names a file pushes the documents anchored at it in a second trailing block of the engine `anchored-entries`, after the box block:

`<!-- documents that rest on {path}, once per agent. If your change alters what one states, amend it in the same commit -->` and one line `- {doc}: {title}` per document.

The block holds at most 400 bytes with its leading newline: it shows as many documents as fit, at least one, cuts a title to 50 bytes, and ends in `+k more arrive on the next call that names this file` when some are left. A document whose path alone is too long keeps its whole path and loses its title. The title is the frontmatter `title`, else the first `# ` heading, else the file stem. The once-per-agent ledger key is `anchored:<rel path of the document>`, and a document not shown is not stamped. The block asks for an amendment and gives no re-hash command: the re-hash belongs to the reader (S5).

**Change scenarios absorbed:** a session edits `templates.rs` through codescout tools and is told that the lifetimes spec rests on it, before it commits.
**Confidence:** high; the index already fingerprints the files it reads, so two more folders cost stat calls.

### S4 — Commit time: `codescout anchor-gate --staged`, a warning on a gone target

**Operator decision (2026-11-29, "yes, go with the split"):** a commit warns only when it makes an anchored target **gone**. A **changed** body reaches nobody at commit time; it reaches the next reader through S5. Gone is rare and costly (the `Temp` case); changed is frequent, and a spec's own implementation changes the bodies it anchors (builder check Q3), so asking for a re-hash at every such commit would make the bookkeeping move with every commit.

A new step in `scripts/pre-commit-run.sh`, after `key-gate`, labelled "warn when a commit removes code that a live document is anchored at".

- It reads git only (the index and `HEAD`), like `key-gate`, and never compiles.
- For each live anchored S1 document (box entries are a non-goal of this version), for each anchor whose target file the commit stages or deletes: it warns when the target can be cut at `HEAD` and cannot be cut in the index (the symbol or heading is removed or renamed, or the file is deleted or moved). It does not compare hashes. A target already gone at `HEAD` gives nothing.
- The warning names the document, the target, and what to do: point the document at what replaced the target, or say in it that the target is gone; then, after the code commit lands, `codescout anchors <doc> --anchor ...` with the new targets (`prepare` hashes only committed code, builder check Q1).
- It warns, it never refuses (anti-goal 4). It degrades open and loudly on a missing binary, as `pre-commit-key-space.sh` does.
- `codescout anchor-gate --commit <rev>` judges a commit already made against its first parent, by the same rule: `<rev>^` takes the place of `HEAD` and `<rev>` the place of the index. The measurement replays it over history to count the warned commits.

**Change scenarios absorbed:** `a9c76f40f` removes the enum `templates::Lifetime`, and `221f46ca4` removes `Lifecycle`; each author is told that the lifetimes spec rests on the symbol the commit removes. An implementing commit that only changes bodies stays silent.
**Confidence:** high for the rule. Medium for what it misses: a change behind a stable name (a function that now reads another variable) reaches no author; it reaches the next reader.

### S5 — Read time: one line on a changed or gone document

When a codescout tool call names a live S1 document in its `path` input (`read_file`, an edit tool) and `anchor_list_reasons` finds a changed or gone anchor, the response carries one block, once per agent for each state of drift:

`<!-- {n} of {m} anchors changed since written: {target} changed; {target} gone ({why}). Check them against the code before you build on this document; then codescout anchors {doc} --reaffirm -->`

The document is named once, in the repair command. When any target is gone, the repair is `--anchor <targets> (a gone target needs a new one)`, because a gone target cannot be re-hashed. A `why` keeps 60 bytes. When the list does not fit, it ends in `+k more`, and the first target is always named. The block starts on its own line and holds at most 400 bytes. A *state of drift* is the set of targets with their kind (changed or gone) and their stored hashes. A new state shows the block again; the same state does not. A call that names the document by `id` (`doc` with `action=read`) names no `path` and carries no block.

This is where a changed body is accounted for: when someone is about to rely on the document, not when the code moves. The reader checks, amends if needed, and re-hashes once. A fresh document gives nothing (anti-goal 3). It is a sibling engine of `anchored-entries` on `RetrievalKey::Path`: the row `stale-anchors` has its own corpus (`Corpus::DocumentAnchors`), because a row whose corpus an earlier row claimed is skipped. Its ledger key is `stale-anchors:{doc}|{state}`.

**Confidence:** high.

### S6 — The writer is taught at the moment of writing

When a codescout write tool that names the document in its `path` (`edit_file`, `create_file`, `edit_code`) writes a live spec or plan of S1 that has no anchors, the response carries one trailing block, once per agent and document (ledger key `anchor-teach:<rel path of the document>`, engine `anchor-teach`):

`<!-- this document has no anchors, once per agent. Anchor each symbol its mechanism rests on: codescout anchors {doc} --anchor path#symbol (or path:line) -->`

The trigger is a successful write (`Tool::is_write`) that names the document in its `path` and is not held for an ack. A read, a failed write and a held write give no block. A document counts as having no anchors when its frontmatter has no `anchors:` key that reads and no item under it that does not read; one with anchors, an ended status, a hidden folder or a path outside `specs` and `plans` gets no block. A new empty spec gets the block at once. A `doc create` through the door (`codescout call doc`) teaches the same line, once per session and document, in the answer's `_guide` string; it needs a session id, as every door guide does. A `doc update` names an `id`, not a path, and gets no block.

**Confidence:** medium; whether agents act on it is the measurement below.

## Constraints

- One anchor format, one hash (`hash_text`), one writer (`set_anchors`), one judge (`anchor_reasons`).
- `anchor-gate` reads git only and adds no lock.
- Every agent-facing line states the current situation only, with no history (`src/prompts/README.md`), and each block is under 400 bytes.
- No catalog dependency: the index reads files, as `anchored_at` does today.
- **One fact, one owner.** A document states a fact about another document or about history once, where it is owned, and cites that key elsewhere. A count goes into a document only when a decision rests on it, with the commit it was measured at. The counts in this design are measured at `b28c78d6a` or `c0c557772` and are not kept current.

## Tests that decide it

1. **The real case, replayed.** In a scratch clone at `a9c76f40f^`, anchor the lifetimes spec at `src/cli/boxes/templates.rs#Lifetime` and `src/librarian/lifecycle/layout.rs#Lifecycle`, and commit. Stage the diff of `a9c76f40f`: the gate warns for `templates.rs#Lifetime` (the enum is removed) and not for `layout.rs#Lifecycle` (that commit changed only a `///` comment above the enum, which the tree-sitter range leaves out, `src/ast/parser.rs:197`). Commit, then stage the diff of `221f46ca4`: the gate warns for `layout.rs#Lifecycle` (gone).
2. A commit that changes the body of an anchored function gives no gate warning; the next `read_file` of the spec carries the S5 block naming that target as changed.
3. A commit that renames an anchored function warns. A target already gone at `HEAD` gives no warning.
4. A spec with `status: archived` gives no warning, no push and no read-time line.
5. `codescout anchors <spec> --anchor src/cli/boxes/templates.rs:168` stores `src/cli/boxes/templates.rs#take_lifetime sha256:…` and prints what it understood; a target in an uncommitted file is refused by `prepare`'s rule.
6. After a change to an anchored target, the first `read_file` of the spec carries the S5 block with the target; the second, by the same agent, does not.
7. A codescout tool call naming `templates.rs` pushes the spec in the `anchored-entries` block.
8. A box entry anchored at the same target gives no gate warning in this version, and the box views mark it `SUSPECT` as before (no change on the box side).

## Build order (proposal)

1. **S1 and S2:** the shared write core, and the command, writing and showing anchors on a spec. Then anchor the lifetimes spec, which this design exists for, and the 26 specs with `status: active` or `approved`.
2. **S4:** the commit gate, with test 1.
3. **S3 and S5:** the index and the two read-side lines.
4. **S6:** the writer's line.

Each step ships on its own.

## Measurement after the build

- Per month: commits warned by `anchor-gate`, and how many of those had the document amended or re-anchored within 7 days.
- Per month: S5 blocks shown, and how many were followed by `--reaffirm` or an edit of the document by the same agent.
- The share of live specs with anchors, at the start and after 30 days.
- A new `claim-decay` entry about a spec: whether its document had anchors, and whether the decay was gone or changed.

**Revisit-when:** agents commit through a gone warning without touching the document in most cases; or a `claim-decay` entry shows a changed-only decay that a reader built on although S5 showed it; or live specs stay unanchored after 30 days of S6.

## Left to the builder

- The module of `codescout anchors` and of `anchor-gate`, and the exact text of each refusal.
- How the gate hashes a target at `HEAD` and in the index (git blobs through the existing scan `git` builder, or a temporary read door).
- The behaviour on a plan file that holds several specs' worth of anchors (none today).

## Builder check (2026-11-29)

An Opus reviewer read this design against the code at `c0c557772`. It found four open questions and four wrong claims. The claims are corrected above: the commit that removed `Lifecycle::Temp` (`221f46ca4`, not `a9c76f40f`), test 1, the anchors of the timeline spec, and the status counts. Questions Q1 (the repair under `prepare`), Q2 (the writer for a spec) and Q4 (box entries in the gate) are settled as the writer's calls in S2, S4 and the non-goals. Q3 (a document's own implementation triggers its warning) went to the operator, who chose the split of S4: gone at commit, changed at read.

## Not verified

- The cost of S4 on a commit of 1,000 files (the cutover export `12294791e` touched 1,020).
- Whether the box views already compute anchors for a document they do not load (they should not need to).
