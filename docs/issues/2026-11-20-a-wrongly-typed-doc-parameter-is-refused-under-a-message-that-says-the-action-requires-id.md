---
id: '05500cbbe1cf030a'
kind: bug
status: open
title: A wrongly typed doc parameter is refused under a message that says the action requires 'id'
tags:
- cluster/hint-composed-without-the-request
opened: 2026-11-20
owner: marius
severity: low
unverified: No fix, no regression test. The cause was read in get.rs and mod.rs; only `get` was run. Other actions' parse_args were read in the grep output, not run.
---

# BUG: A wrongly typed doc parameter is refused under a message that says the action requires 'id'

## Summary

`doc(action="get", id="<valid id>", include_links="true")` is refused with `doc(action="get") requires 'id': invalid type: string "true", expected a boolean`. The call carries a valid `id`. The text before the colon blames `id`; the text after it names the real problem, a string where the schema says boolean.

## Class fit

This is a causal explanation taken from the check's own definition, not from the state that fired: the prefix `requires 'id'` is a constant that the handler writes for every deserialisation failure, so it names a cause that is not the one that fired. The discriminator is available and not consulted: serde's own text, kept after the colon, says `invalid type` and not `missing field`. It differs from the class's other members in that the right answer is present in the same message, behind a wrong lead.

## Symptom (Effect)

A caller who reads the first words of the refusal checks `id`, which is correct, and loses a call. The hint repeats the same lead (`e.g. doc(action="get", id="<16-hex>")`) and never mentions the parameter that was wrong.

## Reproduction

Run the test `librarian::tools::artifact::tests::a_string_where_a_boolean_is_expected_is_refused_naming_the_type`, or call `Artifact.call` with `{"action": "get", "id": "0123456789abcdef", "include_links": "true"}`. The error text, lowercased by the test, is:

`doc(action="get") requires 'id': invalid type: string "true", expected a boolean — hint: e.g. doc(action="get", id="<16-hex>"). get an id from doc(action="find", ...). add full=true for the whole body, or heading="## section" for one section.`

## Environment

`experiments` at `ca2557bb3` and later. Measured 2026-11-20 in a worktree, with `scripts/with-slot.sh cargo test --lib`.

## Root cause

`src/librarian/tools/get.rs` (`parse_args`, near line 299) maps every `serde_json::from_value` failure to `doc(action="get") requires 'id': {e}`. `append_entry` and `create` do the same with a fixed `requires …` lead of their own. `augment`, `delete` and `event_create` go through `deser_error` in `src/librarian/tools/mod.rs` (the `delete` call site was read, the `event_create` one is named by the helper's doc comment). `deser_error` tells an unknown field apart from a missing one (`msg.starts_with("unknown field")`) and gives the unknown field its own message. It has no branch for `invalid type`, so a wrong type takes the missing-field lead there too.

## Evidence

The test output above, read on 2026-11-20 from a run whose probe assertion failed on purpose to print the message. The `deser_error` doc comment names the same failure for unknown fields ("sends the reader to audit three keys that are all correct, while the real answer sits in the tail where serde put it").

## Hypotheses tried

None needed: the message text and both code sites were read.

## Fix

Not started. Candidate: extend `deser_error` with a branch for `invalid type`, and route `get`, `append_entry` and `create`, which write their own lead, through it, so the lead names the action and the tail names the field. A smaller option is to drop the word `requires` when the serde text starts with `invalid type`.

## Tests added

None yet. The test above pins only that the message names the type. A regression test must also assert that the lead does not claim a missing `id`.

## Workarounds

Read the text after the colon, not before it.

## Resume

Start in `src/librarian/tools/mod.rs` (`deser_error`) and `src/librarian/tools/get.rs` (`parse_args`). Check each action's `parse_args` with a wrongly typed optional parameter before the fix, because only `get` was run.

## References

- `src/librarian/tools/mod.rs`: `deser_error` and its doc comment.
- `docs/trackers/issue-clusters/IC-22-hint-composed-without-the-request.md`.
