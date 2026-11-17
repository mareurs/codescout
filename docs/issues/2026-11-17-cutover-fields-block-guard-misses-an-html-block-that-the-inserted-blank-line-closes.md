---
id: '520777c205237698'
kind: bug
status: open
title: Cutover fields-block guard misses an HTML block that the inserted blank line closes, so a second plan still writes
tags:
- cluster/guard-narrower-than-its-name
opened: 2026-11-17
severity: low
unverified: Reproduced with a pulldown-cmark probe by the final re-reviewer, not through `cutover plan` and `export`; no regression test exists. No live tracker with params entries has the shape.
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
