---
id: f0d4a3093cbb9b63
kind: bug
status: wontfix
title: 'BUG: rekey_prefix does not move a ledger''s own cite when a lowercase or numeric run precedes the colon'
owners:
- marius
tags:
- cluster/unclassified
- librarian
closed: 2026-11-16
opened: 2026-11-13
severity: low
unverified: STANDING Whether any real ledger prose has a version tag or number before a colon was not established.
---

# BUG: rekey_prefix does not move a ledger's own cite when a lowercase or numeric run precedes the colon

## Summary
`retarget_prose` (`src/librarian/catalog/rekey.rs:222`) reads `<name>:F-1` as a qualified cite. If `<name>` is not the ledger's own slug or key, the token stays. Prose such as `at 12:F-1` or `v2:F-1` matches the qualifier group (`[a-z0-9][a-z0-9_-]*`) and is therefore left unmoved when the prefix `F` is rekeyed. The same input with an uppercase run before the colon (`T9:F-1`) is also left alone, by the continues-a-name guard.

## Class fit
cluster/unclassified: the closed grammar has no escape for a number or version tag written before a colon, so the rewriter must guess. It guesses "foreign cite" and keeps the token.

## Symptom (Effect)
After `rekey_prefix F→X`, a mention such as `see v2:F-1` still says `F-1` while its entry is now `X-1`.

## Reproduction
Not run. Read path: the regex `(?:(?P<q>[a-z0-9][a-z0-9_-]*):)?\bF-(?P<n>\d+|N)\b` captures `q="v2"`; the arm for a qualifier that is neither `own_slug` nor `own_key` returns the match unchanged.

## Environment
experiments at 7db510676 (final-wave fix b146e18a3 introduced the digit-leading qualifier).

## Root cause
A qualifier is recognised by shape alone. The rewriter cannot tell a name from a number or version tag.

## Fix

Decided 2026-11-16: the shape-only qualifier gap is accepted. The rewriter cannot tell a version tag such as `v2` from the slug of another ledger, and moving a cite that belongs to another ledger is the worse error, because nothing repairs prose that is then wrong. Resolving the run against real keys and slugs would need catalog access inside `retarget_prose` for a mention nobody is known to write. What changed, in `ef0448664` (`experiments`, patch-id `9cf4d936c034e08b8f2dc2eead9199664dfbc1fb`):

- The doc comment of `retarget_prose` (`src/librarian/catalog/rekey.rs`) now states the gap and why it was accepted. The `rekey_prefix` tool description was not changed: its text is counted in the tool-surface budget, and the gap is a rare maintainer concern.
- The doc example of finding M-1 is corrected: `[[2026-11-ledger:F-1]]` yields the whole name `2026-11-ledger`, which is a foreign qualifier, and not `ledger`.
- The test `a_number_or_version_tag_before_the_colon_is_left_alone_as_a_foreign_qualifier` pins the decision for `v2:F-1`, `at 12:F-1` and `T9:F-1`, with the ledger's own `mine:F-1` still moving. Measured 2026-11-16: the 43 `rekey` tests pass and clippy with `-D warnings` is clean.

Reopen this bug if a real ledger is found whose prose has such a mention.

## Resume

Closed as `wontfix` on 2026-11-16 (gap accepted and documented; the doc example is corrected).

## References
- `src/librarian/catalog/rekey.rs:222`
- `docs/research/2026-11-13-artifact-identity-plan-c1-execution-state.md`
