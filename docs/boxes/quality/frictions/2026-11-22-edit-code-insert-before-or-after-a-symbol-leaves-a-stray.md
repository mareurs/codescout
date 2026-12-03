---
kind: entry
status: fixed-verified
title: 'edit_code insert before or after a symbol leaves a stray blank line that rustfmt then removes (second sighting: two inserts into current_project.rs)'
closed: 2026-12-03
created: 2026-11-22
entry_kind: friction
friction_kind: other
log:
- '2026-11-22 inbox created codescout:5443bcbc-7b96-44df-a06c-1956269648bb'
- '2026-12-03 inbox -> fixed-verified codescout:af8b5f36-00af-4fbe-a91b-9d57902ffc79'
session: 5443bcbc-7b96-44df-a06c-1956269648bb
severity: low
status_since: 2026-12-03
tool: edit_code
---

## Finding (2026-11-23, systematic debugging)

**Reproduced** with a failing test before the fix: an `edit_code` insert with `position=after` on the last member of an `impl` gave `    fn helper() {}\n\n}`. The cause was `blank_follows_insert` (`src/symbol/edit.rs`): for `after` it treated any next line holding text as a following item, and `}` holds text but closes the container.

**Fix:** commit 337f46817. For `after`, a next line that starts with `}`, `)` or `]` gets no blank line before it. Test `edit_code_insert_after_the_last_member_leaves_no_blank_before_the_closer` and five closer cases in `after_gets_a_blank_line_only_when_the_next_line_holds_text`. Run: `tools::symbol::` and `symbol::edit::` lib tests, 695 passed (no-default-features). The full gate has not run.

**Not verified:** the entry's auto evidence holds no `edit_code` row, and the "second sighting in current_project.rs" was not re-read. The `before` position and Python (dedent-delimited) containers were not measured. No `scripts/friction-probe.py` re-measurement ran, so the status stays `inbox`, not `fixed-verified`.

**Side observation (not fixed):** an `after` insert puts the new code directly under the previous symbol's `}` with no blank line between them (seen when this session added a test). That is a missing blank line, the reverse of this entry.

## Evidence (auto)


- row 406352 · run_command · - · 2026-11-22 11:21:09.466 · the heredoc `<<EOF` is unquoted, so the shell runs backticks and expands `$` in its body before codescout reads it — hint: Put the body after the command with a quoted delimiter, and keep the JSON in 
- row 406170 · read_file · il1_read_overlaps_symbol · 2026-11-22 11:12:26.157 · source range overlaps named symbol(s): 'LibrarianEnv' — hint: Use symbols(name='LibrarianEnv', include_body=true) to read the body directly. Pass force=true to read the raw line range anyway.
- row 406144 · call:doc · - · 2026-11-22 11:11:56.173 · no collection "bugs" has a readme in docs/trackers/ledgers, streams or temp; pass the key of an existing collection, or the folder of an archived one
- row 406116 · call:py close_bug.py · - · 2026-11-22 11:11:29.021 · exit code 1: File "<path>", line 11, in <module> | r = codescout.doc.upd
- row 406104 · call:doc · unknown_enum_value · 2026-11-22 11:11:20.888 · unknown action 'help' — expected one of: find, get, create, update, move, delete, graft, link, graph, state_at, append_entry, update_entry, rekey_prefix, event_create, event_list, augment, gather, lis

## Closed

Fixed in 3059cc555: a body that ends in a blank line no longer gets a second one. Verified by the gate (test a_body_that_ends_with_a_blank_line_has_its_separator_already).
