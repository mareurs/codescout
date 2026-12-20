---
kind: entry
status: fixed
title: box add files a root-ledger entry with no topic silently; only a later box check reports it
claimed_by: codescout:53442150-b8fe-42da-8e11-5db8672645c2
closed: 2026-12-20
created: 2026-12-19
entry_kind: bug
log:
- '2026-12-19 open created codescout:6f8626b7-5c3e-4981-9fcd-4638299fcc7f'
- '2026-12-19 open -> taken codescout:53442150-b8fe-42da-8e11-5db8672645c2'
- '2026-12-19 edited:claimed_by codescout:53442150-b8fe-42da-8e11-5db8672645c2'
- '2026-12-19 taken -> landed codescout:53442150-b8fe-42da-8e11-5db8672645c2'
- '2026-12-20 landed -> fixed codescout:054d2aa0-e1a8-4cc1-a84d-8027a7417525'
severity: med
status_since: 2026-12-20
---

**Summary:** The root ledger made from the `runtime` template says "Give every entry at least one topic" and `codescout box check` lists each open entry with no topic as a failure. But `codescout box add` (the root ledger) accepts an entry with no topic, commits it, and says nothing. The miss surfaces only at the next `check`, often in another session, and keeps `check` red for everyone.

**Symptom:** in one repository, 9 open root-ledger entries filed by 4 sessions over 3 days carry no topic. `codescout box check` exits 1 with `entries with no topic (9):` on every run, so a new real problem in `check` hides behind a known red.

**Reproduction:** (codescout `f49cd367c`)
1. In a fresh git repository: `codescout box new runtime --title Runtime`, commit.
2. `codescout box add --kind note --title "a note with no topic"` prints `committed <sha>: 1 new file(s)` and the key. No word about the topic.
3. `codescout box check` prints `entries with no topic (1):` and exits non-zero.
4. `codescout box add --kind note --title "a note with a topic" --topics demo` files it with a topic, so the flag exists; nothing points the agent to it.

**Root cause (by reading):**
- `src/cli/boxes/templates/runtime/readme.md` declares `topics` as a list field without the required marker (`fields: not_a_box, source, topics[]`); the rule lives only in prose.
- `src/cli/boxes/root.rs` `without_topic` enforces it at `check` time only.
- Commands that agents copy from project instructions (`codescout box add --kind note --title "<line>"`) carry no `--topics`, so each agent that follows them files an entry `check` will fail.

**Wanted (a proposal, not decided):** one place for the rule. Either `add` to the root ledger refuses an entry with no topic and names `--topics T` plus the topics in use (the same list the root view shows), or the rule is dropped from `check`. A refusal at `add` costs one retry at the moment the agent knows the subject; a red `check` costs a later session a turn of archaeology.

**Constraint (operator, 2026-12-19):** the fix lives in codescout, not in each project's instructions. Do not ask projects to add `--topics` to the commands in their CLAUDE.md; `add` itself must lead the agent to a topic.

**Evidence:** the reproduction above, run on 2026-12-19.

**Fix (09e19214a, c5f929802; merge 57406fdd8):** `add` in the root ledger still files an entry with no topic, and now prints one `note:` line after the key: it has no topic, the edit that gives it one (`codescout box runtime/runtime edit <entry> '{"fields":{"topics":["<topic>"]}}'`), `--topics T` on add, and the topics in use (open entries, at most 8, then a count). A note and not a refusal, because a missing topic is undone by one edit (the decision that a box verb does what the agent meant). A complete add prints only the key. Checked with the real binary in tests/cli_box.rs: with a topic no note; without one the key is the first line and one note follows; `check` reports the entry; the edit the note names clears the finding; with the note dropped that test fails. Gate green. Cost to name: the stdout of an add with no topic is now the key plus a note line (four tests that took the whole stdout as the key now pass a topic). Not done: other ledgers that declare `topics` get no note.

## Closed

Fixed by 09e19214a (merge 57406fdd8): box add in the root ledger answers with a no-topic note (src/cli/boxes/write.rs:1161-1164, filed_without_topic :1192, no_topic_note root.rs:277). Tests keyless_add_without_a_topic_files_it_and_says_how_to_give_it_one (tests/cli_box.rs:10141, real binary) and the filed_without_topic asserts (write.rs:3135-3150). Residual: it is a note, not a refusal, so box check stays red until the entry is edited; other ledgers that declare topics get no note.
