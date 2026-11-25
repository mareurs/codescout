# Reaffirm for anchored kinds, and bugs that may share an anchor — Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** (1) `codescout box <box> reaffirm <entry>` works for an entry of any kind in the box's `anchored_kinds`, so the `laws` readme instruction and the failure hint of an anchor write name a verb that works. (2) A box can name the kinds that may share an anchor with another live entry, and the bugs box names `bug`, so the second bug on a file is filed with a `related:` note and not refused.

**Architecture:** Task 1 changes one gate in `box_reaffirm_tracked` and the texts that say "decision". Task 2 adds one readme key, `shared_anchor_kinds`, parsed the way `anchored_kinds` is, and one condition in `near_entries`. No new verb, no new refusal.

**Tech Stack:** Rust; tests in the modules that hold the code.

**Spec:** bugs `2026-11-25-a-kind-that-a-box-lists-in-anchored-kinds-can-take-anchors` (I3) and `2026-11-25-with-anchors-on-bugs-every-second-bug-on-a-file-is-refused` (`codescout box bugs show <key> --full`); the report `docs/research/data/2026-11-25-phase-b-review/2026-11-25-phase-b-review.md`. The code under change was written by tasks B2 and B6 of `docs/superpowers/plans/2026-11-23-repo-memories-s1-laws-box-and-write-rules.md`.

## Global Constraints

- A box that does not set the new key behaves exactly as before (the refusal on an overlapping anchor stays). A box that lists no `anchored_kinds` still anchors `decision` only and reaffirms `decision` only.
- A refusal writes nothing.
- Agent-facing text follows the IRON LAW of `CLAUDE.md` (simplicity, token economy, few turns): one sentence for what is wrong, one hint for the next call. No history words ("was", "formerly").
- No new verb, no new refusal, no new flag. One new readme key (Task 2), parsed and validated like `anchored_kinds`.
- Commit only your own files, named one by one (`git add -- <file>`; never a directory, never `-A`), `git commit -m '…' -- <the same files>`, with the trailer `Co-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>`. Peers edit other files in this checkout at the same time; do not touch, stage or revert them.
- One test filter per call: `scripts/with-slot.sh cargo test --lib <one filter>` (and `--test <name>` for an integration test). No `./scripts/gate.sh`, no `./scripts/rb.sh`. Clippy: `scripts/with-slot.sh cargo clippy --lib --tests --features local-embed -- -D warnings`. Format only your own files with `rustfmt --edition 2021 <file>`; check `git diff --stat` shows only your changes.

## Review Focus

- Task 1: a `law` in a box with `anchored_kinds: [law, gotcha]` is reaffirmed (anchors re-hashed, status confirmed, a reason paragraph under `## Reaffirmed`); an entry of a kind the box does NOT anchor is refused with a sentence that names the kinds it does; a `decision` in a box without `anchored_kinds` is reaffirmed as before; a law that has left force is refused as a decision is.
- Task 1: the failure hint of the anchor write after `add` names `reaffirm` only when `reaffirm` accepts that kind, and says "entry", not "decision", for a law.
- Task 2: `shared_anchor_kinds: [bug]` in a box makes the second `bug` with an overlapping anchor succeed and answer `related:` with the first; a `decision` in the same box still refuses. A name in the key that is not an entry kind of the box is refused at readme load, as `anchored_kinds` does.

---

### Task 1: `reaffirm` accepts the kinds a box anchors

**Files:**
- Modify: `src/memory/intent/decisions.rs` (`box_reaffirm_tracked` about lines 515-640; `file_decision` about line 760, the failure hint of the anchor write; their tests)
- Modify: `src/cli/boxes/core.rs` (the `reaffirm` summary and usage text, about line 87) and `src/cli/boxes/write.rs` only where `reaffirm` gates on the kind (find it: `grep -n DECISION src/cli/boxes/write.rs`)
- Modify: `docs/trackers/ledgers/laws/readme.md` only if its sentence about `reaffirm` is no longer true after the change (read it; the sentence is "Confirm it with `codescout box laws reaffirm <entry>` …")

**Interfaces:**
- Consumes: `box_declarations(door, box_key)` (declared `anchored_kinds`; the same call `box_reaffirm_tracked` already makes for the status classes), `CollectionSchema::holds_anchors(&self, kind: &str) -> bool` in `src/librarian/lifecycle/schema.rs` (a box without `anchored_kinds` holds `decision` only).
- Produces: no new item.

- [ ] **Step 1: Write the failing tests** in the tests module of `decisions.rs`, in the style of `reaffirm_rehashes_reconfirms_and_clears_reason_1_and_2` (read it first; copy its fixture): (a) `reaffirm_accepts_a_kind_the_box_anchors`: a box whose readme sets `anchored_kinds: [law]` (and `entry_kinds: [law, note]`), a `law` entry with one anchor, a changed anchor target; `box_reaffirm` returns the entry with `anchors: 1` and the stored hash is the new one; (b) `reaffirm_refuses_a_kind_the_box_does_not_anchor_and_names_the_kinds`: a `note` in that box is refused, the text names `law`, nothing written; (c) `reaffirm_still_takes_a_decision_in_a_box_without_anchored_kinds` if no existing test already covers it (check; do not duplicate).
- [ ] **Step 2: Run them, see (a) and (b) fail** for the reason of the defect ("only a decision is reaffirmed").
- [ ] **Step 3: Implement.** Replace the `meta.entry_kind != DECISION` gate with a test against the kinds the box anchors (declared kinds, default `decision`), and change the refusal text to name them: `` `<key>` is an entry of kind `<k>`, and box `<box>` reaffirms only entries of kind <list> `` with the hint `name an entry of one of those kinds`. Keep the later `in_force` gate. In `file_decision` change the failure text "the decision `{key}` is filed" to "the entry `{key}` is filed" and keep the hint naming `reaffirm`, which now works for every kind the box anchors. Update the `reaffirm` summary in `core.rs` ("record that the decision still holds") to say "entry".
- [ ] **Step 4: Run (a), (b), (c) and the existing `reaffirm_*` tests** (one filter per call: `reaffirm`), see them pass.
- [ ] **Step 5: Probe with the CLI** in a throwaway repo (copy the setup of `docs/research/data/2026-11-25-phase-b-review/probe.sh`): a box with `anchored_kinds: [law]`, `box <k> add --kind law --anchor <file> ...`, change the file, commit, `box <k> reaffirm <entry>` succeeds and prints the key. Report the output; if the CLI gates on the kind separately (`write.rs`), fix it the same way.
- [ ] **Step 6: Clippy, format, commit** the files you changed (named), message `fix(box): reaffirm takes an entry of any kind the box anchors, so a law is confirmed and the hint of a failed anchor write works`.

### Task 2: `shared_anchor_kinds` — kinds that may share an anchor

**Files:**
- Modify: `src/librarian/lifecycle/schema.rs` (`KEY_ANCHORED_KINDS` and its footprint: the key constant, `SCHEMA_KEYS`, `parse_kind_list`, the `CollectionSchema` field and every struct literal of it, the contract line `write:` about line 158-170) and its tests
- Modify: `src/memory/intent/boxes.rs` (`BoxInfo` and `open_box` about line 885: carry the field; `near_entries` about line 404: use it)
- Modify: `docs/trackers/ledgers/bugs/readme.md` (add `shared_anchor_kinds: ["bug"]` to the frontmatter and one sentence to "How to add")
- Test: the tests modules of those files

**Interfaces:**
- Consumes: `parse_kind_list(fm, KEY, entry_kinds, &mut errs)` as used for `anchored_kinds` (it refuses a name that is not an entry kind of the box).
- Produces: `CollectionSchema.shared_anchor_kinds: Vec<String>`; `BoxInfo` carries it; `near_entries` puts a match into `related` (the `declared` list, why `anchor`) instead of `clashes` when the NEW entry's kind is in the list.

- [ ] **Step 1: Write the failing tests.** In `schema.rs`: the readme with `shared_anchor_kinds: [bug]` parses to `["bug"]`; a name that is not an entry kind is refused, as `anchored_kinds` does (copy the test of that); `SCHEMA_KEYS` lists the key (update the index test that pins `SCHEMA_KEYS[16]`). In `boxes.rs` tests: `a_kind_in_shared_anchor_kinds_is_filed_beside_a_live_entry_that_holds_its_anchor` (two `bug`s, one anchor, the second succeeds and its answer's `related` names the first with why `anchor`); `a_kind_not_in_shared_anchor_kinds_still_refuses_an_overlapping_anchor` (same box, a `decision` or the other kind). Assert the folder holds the second file in the first test and no new file in the second.
- [ ] **Step 2: Run them and see them fail** (key unknown / refusal fired).
- [ ] **Step 3: Implement** the key the way `anchored_kinds` is implemented (follow every site: `grep -rn 'anchored_kinds\|KEY_ANCHORED_KINDS' src`). In `near_entries` an overlap whose new entry kind is in the list goes to the `declared` (related) list, not to `clashes`. The contract line shows it: `write: anchors on bug; …; shares anchors: bug` is acceptable, or the shortest wording you find that stays one line.
- [ ] **Step 4: Run the new tests, then the existing anchor-overlap tests** (`near`, `distinct_from`, `anchor`; one filter per call), the `schema` tests (`a_collection_readme_keeps_entry_cap_and_anchored_kinds` must still pass and gain the new key), and `collection`.
- [ ] **Step 5: The bugs readme.** Add `shared_anchor_kinds: ["bug"]` and, in "How to add", one sentence: several bugs may anchor one file; the add prints the others as `related:`. Check with `codescout box bugs` that the box still loads and the view shows the key; file two throwaway-free checks only (do not add real entries).
- [ ] **Step 6: Clippy, format, commit** the files you changed (named; the readme included), message `feat(box): shared_anchor_kinds names the kinds that may share an anchor; bugs does, so a second bug on a file is filed with a related note`.
