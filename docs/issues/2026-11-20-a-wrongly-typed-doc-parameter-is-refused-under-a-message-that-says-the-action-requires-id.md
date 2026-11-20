---
id: '05500cbbe1cf030a'
kind: bug
status: fixed
title: A wrongly typed doc parameter is refused under a message that says the action requires 'id'
tags:
- cluster/hint-composed-without-the-request
closed: 2026-11-20
opened: 2026-11-20
owner: marius
severity: low
unverified: 'The full gate on the landed head 31f141181 was red in the DEFAULT lane on one unrelated test (bug 52ec8ffb99737c54, a race in a test helper, zombie; 300 of 300 passes on an idle machine); FMT, CLIPPY and LEAN were green. The same change was green in every lane on the pre-rebase head d8bfad5bb. Nothing was run against a live server: the running server is an older build.'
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

`deser_error` (`src/librarian/tools/mod.rs`) now tells four serde refusals apart. `unknown field` is unchanged. `missing field` keeps the `requires …` lead. `duplicate field` has its own hint. Everything else (`invalid type`, `invalid value`, an unknown variant) gets the tool and action as its lead, drops `requires`, and says in the hint that a parameter has the wrong type or value. Ten sites that wrote their own lead now call it: `get`, `graph`, `link`, `refresh` (`gather`), `rekey_prefix`, `state_at`, `timeline` (`event_list`), `update_entry`, `append_entry`, and the serde path of `create`. The lead of `update` lost "well-typed patch fields". serde's text does not name the parameter, so the message cannot either.

Not covered, filed as a residual (`docs/trackers/streams/residuals/2026-11-20-a-non-string-id-on-augment-and-event-create-and-create-s.md`): a non-string `id` on `augment` and `event_create`, which never reaches serde, and `create`'s hint in collection mode.

## Tests added

`a_wrongly_typed_argument_is_not_refused_as_a_missing_one` (15 rows, one per entry point that parses `Args`), `deser_error_tells_serde_refusals_apart` (serde's own errors, including the lead fallback), and `a_parameter_given_under_two_names_is_refused_as_a_duplicate` (`state_at` with `id` and `artifact_id`), all in `src/librarian/tools/mod.rs`. The reproduction `a_string_where_a_boolean_is_expected_is_refused_naming_the_type` in `artifact.rs` now also asserts that the lead does not say `requires`. Two rows of `doc_malformed_calls_get_their_own_error_not_the_worktree_guard` (`delete` and `graft` with `"force": "true"`) pinned the old lead and now pin serde's text.

The `get` row was seen red before the fix. The table loop stops at the first failure, so the other 14 rows were not seen red; each asserts hint text that no old hint contained.

## Fix provenance

- **SHA:** `a517969d4` (`experiments`)
- **patch-id:** `ab002bf212cb6ec42489b0e086ae0a3387e39aa3`
- **SHA:** `31f141181` (`experiments`)
- **patch-id:** `558fcfafdddf877693ab94cd6842dacc36f7f482`

## Workarounds

N/A: fixed.

## Resume

Fixed. The open follow-ups are in the residual named under Fix.

## References

- `src/librarian/tools/mod.rs`: `deser_error` and its doc comment.
- `docs/trackers/issue-clusters/IC-22-hint-composed-without-the-request.md`.
