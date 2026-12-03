---
kind: entry
status: fixed
title: scan_languages_by_dominance stops at its source-file cap and its visit cap and says nothing, so a bitten scan answers like a complete one
closed: 2026-12-03
created: 2026-12-01
entry_kind: bug
log:
- '2026-12-01 open created codescout:8c541498-0714-4837-82e3-307dbc08b5d7'
- '2026-12-03 open -> fixed codescout:af8b5f36-00af-4fbe-a91b-9d57902ffc79'
severity: medium
status_since: 2026-12-03
---

## Summary

`scan_languages_by_dominance` (`src/workspace.rs`) walks a project tree and returns the source languages ordered by file count. The walk ends at the first of three bounds: `MAX_DEPTH` (6), `FILE_CAP` (1000 source files) and `VISIT_CAP` (20_000 entries). It returns a plain `Vec<String>`. Nothing in the return value, and nothing in any caller, says that a bound ended the walk.

## Symptom (Effect)

- A tree with more than 1000 source files is ranked by the first 1000 in sorted path order. The dominant language is the dominant one of that prefix, so `dominant_language` and `primary_language` in the activation response can name the wrong language. This is the reported case "workspace activate reports primary language python for this Rust repository".
- A tree with 20_000 or more entries that are not source files ahead of the first source file returns an empty list, although the tree holds source files. `probe_project_hints` (`src/mcp_resources/project_hints.rs`) then falls back to the manifest language or `None`, and `detected_languages` (`src/config/detected_languages.rs`) writes the empty list into the project's `languages` setting.
- The cap probe table (`src/tools/core/cap_probe.rs`) lists `workspace.scan_files` and `workspace.scan_visits` for this reason.

## Reproduction

The test `language_scan_stops_after_the_visit_cap_on_a_tree_of_unrecognised_files` in `src/workspace.rs` builds 20_001 `.dat` files before one `.rs` file and asserts the empty list: the cap bites and the result looks complete.

## Fix options

- Return the walk's end reason with the languages (a small struct, or a `truncated` flag) and have `probe_project_hints` and `detected_languages` pass it on, so the activation response can say "language counts are from a partial scan".
- Then drive each cap with a test that asserts the disclosure, and move both probe rows from `NoMarker` to `Probed`.

## Closed

Fixed in 4d828fbc7: scan_languages_by_dominance returns LanguageScan { languages, truncated }; project_hints.language_scan_partial reaches the activation response. Both cap rows are Probed and the mutation (delete `truncated = true`) turns both cited tests red. Not covered: MAX_DEPTH (workspace.scan_depth) still cuts silently; project_summary ignores the flag.
