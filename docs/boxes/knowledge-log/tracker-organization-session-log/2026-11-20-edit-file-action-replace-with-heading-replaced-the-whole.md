---
kind: entry
status: dropped
title: edit_file action=replace with heading replaced the whole section body, not the text I meant to change
closed: 2026-12-24
created: 2026-11-20
entry_kind: friction
log:
- '2026-12-24 open -> done codescout:9bb52739-139c-415c-b94d-93334dcc2d2c'
- '2026-12-24 done -> dropped codescout:9bb52739-139c-415c-b94d-93334dcc2d2c'
status_since: 2026-12-24
---

## F-12 — edit_file action=replace with heading replaced the whole section body, not the text I meant to change

**Valid:** dated 2026-11-20

**Status:** open

**Observed:** On 2026-11-20 I wanted to add two bullets to the section `## Minors wave 3 (2026-11-20): DONE, merged into experiments (continues item 7 above)` of the memory file `.codescout/memories/box-pattern-state.md`. I called `edit_file(action="replace", heading=<that heading>, body=<two bullets>)`. The call returned `status: ok`. `git diff --stat` then showed `2 insertions(+), 9 deletions(-)`: the call had replaced the whole body of the section (nine existing bullets) with my two. Nothing in the result said how many lines were removed.

**Expected:** `replace` on a heading is a section-level verb, so the tool did what its name says. I read it as "replace the matching text". The result carried no line count and no warning, so the loss was visible only in a later `git diff`.

**Cost:** One restore of the file with `git checkout -- <path>` (the harness asked for an ack, `@ack_f8f03804`) and one redo through `old_string`/`new_string`. The file was committed and had no other change, so nothing was lost. With uncommitted edits in that file, the nine bullets would have been gone.

**Cause:** Not verified in the tool source; this is what the diff showed. I did not read `edit_file`'s section-replace code.

**Workaround:** Before a section `replace`, check what the section holds. To change one line, use `old_string`/`new_string`; to add at an end, use an insert action. After any heading-level edit, run `git diff --stat` on the file.

**Resume:** Open a bug if the result of a section `replace` should report the removed line count. Not filed: the operator asked only to note it.

**Index row:** | F-12 | 2026-11-20 | med | tool-surface | open | **edit_file `replace` with a heading replaced the whole section body (9 bullets for 2)** — result said ok with no removed-line count; seen only in `git diff --stat`; restored from git |

## Closed

Dropped 2026-12-24 per operator disposition ("only to note it"; no bug requested): `src/tools/edit_file/mod.rs` explicitly documents `'replace' OVERWRITES the body (heading kept); 'edit' = old_string/new_string inside it`, and `2c72c6df0` refuses heading-only wipes with zero body lines unless `force=true`. Write responses report post-write changed line ranges (`changed_lines` in `src/tools/write_report.rs`), not removed-line counts.
