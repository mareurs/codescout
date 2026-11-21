---
id: '9fb5210813b56fdb'
kind: research
status: draft
title: Plan E4b-3 scout — what moving `context` to the derived index would take
owners:
- marius
---

# Plan E4b-3 scout — what moving `context` to the derived index would take (2026-11-19)

Read-only scout at `c93e1abf9` (E4b-2 landed). Full report with file:line evidence: `docs/research/data/2026-11-19-e4b3-context-scout-full.txt` (Q1–Q8). The E4b-2 plan R1 left `status` to E5 (it reports reindex progress rows and reads no artifact identity) and `context` to this plan. This note is the measured basis for deciding what E4b-3 is.

## What `context` does today

Four modes, all on the old catalog: (A) entry anchor `anchor_id="<slug>:<local>"` (Statement packing from `entry_cite` rows, plus `last_appraisal` from catalog `reviewed` events); (B) file anchor (links in and out, then the first 30 body lines of each neighbour); (C) `topic` (semantic search when an embedder exists, else a title/topic substring `find`); (D) no anchor and no topic (active goal trackers). It also reads augmentation rows (`[LIVE]` blocks), the gc visibility cutoff and the worktree overlay.

## What the scout found

- **Mode A has no derived source.** The derived `edge` table stores no source entry (only `src_rel_path`, `ord`, `line`). `query.rs` has no incoming-edge query and no entry-grain query. `edges_from` drops `local` edges, which are a ledger citing its own entries (1577 of the 3583 repository `entry_cite` rows). The only code that maps a line to its entry span is private to `diff.rs`.
- **Identity would change.** Old slugs come from `slugify(title)` and are unique machine-wide. Only about 10 of the 108 citing trackers have slug = file stem (`session-log-bug-fix-work-stream` against key `bug-fix-session-log`). Derived citations are `<key>:<TOKEN>`, so `anchor_id`, `included_ids` and the `## <ref>` headings of mode A would change.
- **Appraisals have no data on either side.** A `reviewed` event can never get a text twin in a ledger (`twin_home_refusal` refuses a ledger or entry document), so a derived `last_appraisal` would always be 0. The old catalog holds 0 evidence-carrying `reviewed` events machine-wide (17 `reviewed`, none with `entry`), and committed files hold 0 event sections.
- **Mode D is empty.** This repository has 0 active trackers tagged `goal`.
- **Mode C needs the embedder.** With an embedder (the normal case) `topic` is semantic and stays on the old catalog; only the substring fallback could move.
- **Mode B needs a new incoming-edge query**, and its neighbourhood differs: edges from id links, path links and stem-qualified tokens are dropped by the closed grammar, and `worktree_of` and manual `doc(link)` rels exist only in the catalog.
- **Augmentation stays on the old catalog.** The derived `augmentation` table has no `params`, `refresh_count` or `last_refreshed_at`, so `[LIVE]` blocks read the old catalog by old id, as `get` does (E4a-R8).
- **Scope `all` means different things.** `context`'s `all` is literal (whole machine); the derived `members_of(All)` means the umbrella. Mode A ignores scope entirely today.
- **`context` cannot ride the existing gate.** `anchor_id` is never key-resolved (`resolve_doc_refs` runs for `doc` only), so `DERIVED_READ_ACTIONS` does not apply, and the CLI cannot call `librarian` (`CALLABLE_TOOLS = ["doc"]`).
- **Ordering and visibility differ** (derived: uncommitted first, then commit time, then `rel_path`; old: catalog `updated_at`; the old path keeps vanished files for a 14-day grace window). Today 0 rows are affected.
- **Doc drift found:** the `librarian-runtime` guide says `context` returns a `hints` block and it does not; the `include_archived` schema text omits `retired`.
- **Old-catalog counts** (machine catalog `~/.local/share/librarian/catalog.db`, repository main): 3111 artifacts (bug 1770, plan 360, tracker 268, spec 204, doc 152, entry 72, ...), `entry_cite` 3583 rows from 116 slugs, augmentation 40 live rows (18 with a render template), links by rel: cites 3730, worktree_of 25, supersedes 5.

## Consequence

A move of everything is a large plan (a new graph reader, a slug-to-key identity decision for entry anchors, an appraisal design for a store that holds no appraisals). A move of the cheap part (mode B and the substring fallback of C) leaves the normal `topic` path (semantic) and every entry anchor on the old catalog, and mode D has no live data. Those leftovers all depend on E5 (semantic search and the cache) and on the write-path decisions (keys instead of slugs, where an appraisal lives).

Options recorded for the operator:

1. **Defer `context` whole to E5**, where search, identity and appraisals are settled together; use this note as the E5 handoff. E4 then continues with E4c.
2. **E4b-3 minimal:** a derived file-anchor neighbourhood (a new `edges_to`), the substring topic fallback and mode D on the derived path for scope project and repo; everything else falls through to the old catalog unchanged.
3. **E4b-3 full:** add the entry-grain graph reader and a slug-to-key mapping for entry anchors in the same plan.

Recommendation: option 1. The old path keeps working until E8 deletes it, no live data depends on the moved parts, and every unresolved question in modes A and C is an E5 or E4c question.
