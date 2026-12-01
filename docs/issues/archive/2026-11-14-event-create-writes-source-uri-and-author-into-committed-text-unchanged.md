---
id: '46099dbdb68e0d7b'
kind: bug
status: fixed
title: 'BUG: event_create writes source.uri and author into committed text unchanged'
owners:
- marius
tags:
- cluster/unclassified
- librarian
closed: 2026-11-16
opened: 2026-11-14
severity: low
unverified: STANDING The rule (parentheses for brackets in the heading, refusal of machine-path uris) was chosen by this session and was not reviewed by the owner. A path inside `source.payload` is not checked.
---

# BUG: event_create writes source.uri and author into committed text unchanged

## Summary
The event section that `event_create` writes (`src/librarian/catalog/event_text.rs`) puts the caller's `author` in the section heading and the caller's `source.uri` in the comment JSON, both unchanged. Task 1 turns control characters in the heading into spaces, but it does not touch the text. An absolute path in a `source.uri` is committed. A `[[x]]` in an `author` becomes a derived citation of the document, because a wiki link in a heading is read by the grammar.

## Class fit
cluster/unclassified: caller text crosses into a committed file without a rule for what it may hold. The spec says no tool output holds an absolute path as a document reference.

## Symptom (Effect)
A committed `## Events` section can hold a machine path (`/home/<user>/...`) or an unintended citation edge.

## Reproduction
Not reproduced. Read path: `event_create` on a document with `single_writer: true`, with `author` set to `[[some-key]]` or `source.uri` set to an absolute file path. Read the document and the derived edges.

## Environment
experiments at 5fc3680f4.

## Root cause
No scrubbing step between the argument and `render_event_section`, apart from control characters in the heading.

## Fix

The rule, chosen 2026-11-16:

- **Author.** The section heading shows the author through `heading_text` (`src/librarian/catalog/event_text.rs`), which turns `[` and `]` into `(` and `)`, because the grammar reads a wiki link or a Markdown link in a heading as a citation of the document. The exact author stays in the comment JSON. The grammar does not read that JSON, which a test showed, and a reader of the section gets the exact value back from it. `one_line` itself is unchanged, because `cutover/entries.rs` uses it for entry titles.
- **Source uri.** `parse_args` in `src/librarian/tools/event_create.rs` calls `validate_source`. It refuses a `source.uri` that is a machine path (an absolute Unix path, a Windows drive or UNC path, or a `file:` URI) with a recoverable error and a hint to pass a URL, an identifier or a repository-relative path. The refusal does not repeat the value. It does not rewrite the path to a repo-relative one, because the section is the text twin of the `sources` row and a rewrite would make the two differ.

Not done: the sibling bug `3f0dfd4524d7164f` (paths in refusal texts) is separate and stays open.

## Fix provenance

- **SHA:** `6478312d1` (`experiments`)
- **patch-id:** `26ee1ed3ee4dbe70c7173f5ec20ac5021caa13b0`

## Tests added

- `an_author_never_becomes_a_citation` (`event_text.rs`): four authors with wiki or Markdown links produce no citation through `grammar::extract`, and each author round-trips exactly through `parse_event_sections`. Measured 2026-11-16: it failed before the fix with `author "[[some-key]]" became a citation`.
- `a_source_uri_that_is_a_machine_path_is_refused_and_nothing_is_written` (`event_create.rs`): six machine-path spellings are refused with nothing written and without the path in the message, and a URL, an identifier, a relative path and a `doctor://` URI are kept. Measured 2026-11-16: with the `validate_source` call removed, it fails because the path is written.

With the fix, the 4093 `librarian`, `tools::schema` and tool-surface tests pass, and clippy with `-D warnings` is clean.

## Resume

Fixed by `6478312d1`. The full `./scripts/gate.sh` has not run on the fix. Archive after a green gate. Found by the Plan C2 whole-branch review (M-8).

## References
- `src/librarian/catalog/event_text.rs` (`render_event_section`, `one_line`)
- `src/librarian/tools/event_create.rs`
- `docs/research/2026-11-14-artifact-identity-plan-c2-execution-state.md`
