---
id: '520777c205237698'
kind: bug
status: fixed
title: Cutover fields-block guard misses an HTML block that the inserted blank line closes, so a second plan still writes
tags:
- cluster/guard-narrower-than-its-name
closed: 2026-11-17
opened: 2026-11-17
severity: low
unverified: 'CLEARED 2026-11-17. Was: reproduced with a pulldown-cmark probe only, no regression test. A regression test now fails before the fix and passes after it; the shape was still not run end to end through cutover plan and export (no live file has it).'
---

## Observed

`insert_fields_block` in `src/librarian/cutover/entries.rs` (branch `cutover-fields-20261117`) writes a `params-entry` block into a defined entry's section. After building the new text it asks pulldown-cmark whether the block starts its own fenced code block (`starts_fenced_block`), and refuses the insert when it does not. The check reads the new text only. It cannot see that the blank line the insert adds before the block closes an HTML block that was open before the insert.

## Input that breaks the guard

```text
## F-1 — p
<details>
<summary>s</summary>
body
</details>
## F-2 — q
see [[My_Notes]]
```

Before the insert, CommonMark reads the `<details>` HTML block as running to the first blank line, so `## F-2 — q` and `see [[My_Notes]]` are part of it. The inserted blank line ends the HTML block. The check then finds the code block at the opener and passes. After the insert, `## F-2` is a heading and `[[My_Notes]]` is a link.

## Consequence

The citation rewriter edits only the added lines, so plan 1 does not rewrite `[[My_Notes]]` and plan 2 does. The commit is not a fixed point, which breaks "Idempotence by content" (Plan D D-R2) for that file. `build` and `trackers apply` refuse until a second `export` converges.

## Extent

Found by the final re-review with a pulldown-cmark 0.13.3 probe (read and probed, not run end to end through `cutover`). In `docs/**` the shape occurs twice, both in archived bug files: `docs/issues/archive/2026-08-08-security-layer-tokenizes-unlike-the-shell.md:116` and `docs/issues/archive/2026-09-01-an-unstaged-pre-commit-config-blocks-every-session.md:243`. Neither is a ledger with params entries, and no live tracker has the shape.

## Possible fix

Also refuse when CommonMark puts the last line before the block inside an HTML block in the original text. The check reads the original text and the new text, and requires that the block and the text after it keep the same block structure.

## Class fit

The guard says it refuses an insert that would change how the file reads, but it compares only the new text with the block, so it is narrower than that statement. An HTML block that the inserted blank line closes slips through.


## Fix provenance

- **SHA:** `325a5844c` (`experiments`), landed by the merge `af59ac971` on 2026-11-17
- **patch-id:** `3ead49c9eabc08e234e67a09f6de345c7d7d73a7`

`insert_fields_block` now also returns `None` when an HTML block of the original text starts before the insertion point and runs past it (`html_block_crosses`, `src/librarian/cutover/entries.rs`). The fix reads the original text, as the "Possible fix" section proposed. It covers HTML blocks only. A list item or a block quote that the inserted blank line ends is a different shape. This bug did not claim it, and it was not probed.

## Tests added

- `a_block_whose_blank_line_closes_an_html_block_is_refused` (`src/librarian/cutover/entries.rs`): the input of this bug. It failed before the fix (`insert_fields_block` returned `Some`) and passes after it. It also checks that `recover` leaves the text alone and reports `REASON_FIELDS_UNREADABLE`.
- `an_html_block_that_ends_before_the_insertion_point_does_not_block_it`: the control. An HTML block that ends at its own blank line before the insertion point still allows the write.

Not run end to end through `cutover plan` and `export` on a file of this shape: no live tracker with params entries has the shape (see Extent).
