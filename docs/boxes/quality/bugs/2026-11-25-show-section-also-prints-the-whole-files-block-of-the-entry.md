---
kind: entry
status: fixed
title: show --section also prints the whole files block of the entry
anchors:
- src/cli/boxes/read.rs sha256:90575739818833844e98d30c2df63495aa4831b6e2a164a9aee22870b8521393
closed: 2026-11-25
created: 2026-11-25
entry_kind: bug
log:
- '2026-11-25 open created codescout:72b5fd28-6ef7-470e-a187-fd7e23bdd49d'
- '2026-11-25 open -> fixed codescout:72b5fd28-6ef7-470e-a187-fd7e23bdd49d'
status_since: 2026-11-25
---

## Summary
`codescout box <key> show <entry> --section <heading>` prints the section, then the whole `files:` block of the entry. The agent asked for one section and pays for the file list too.

## Root cause
`src/cli/boxes/read.rs`: the files block is added after the section cut. Found by the Task 7 review of the box memories and entry files work.

## Fix
With `--section`, print `files: N` and leave out the list.

## Resume
Add a test with `--section` on an entry with files, then cut the block.

## Fix provenance

- **SHA:** `6970b3d92979833869a1bf03fc32c6971f80bcbb` (`experiments`)
- **patch-id:** `47a5ef60cecb0204340e69743af5389eabe59005`

## Closed

Fixed in 6970b3d92: show --section prints `files: N`; test show_with_a_section_counts_the_files_and_does_not_list_them.
