---
kind: bug
status: fixed
title: 'codescout doc link and doc augment print raw JSON in human mode on an opted-in checkout: the acknowledgement allow-list lacks key'
tags:
- cluster/selector-narrower-than-its-population
opened: 2026-11-20
closed: 2026-11-20
owner: marius
severity: low
related: []
---

# BUG: codescout doc link and doc augment print raw JSON in human mode on an opted-in checkout

## Summary

On a checkout that has opted in to the derived index, `codescout doc link` and `codescout doc augment` without `--json` print the answer as pretty JSON instead of `ok`. The human renderer recognises a write acknowledgement by an allow-list of keys, and the list lacks `key`, which the derived path puts on the answer. Only the CLI human view is affected; `--json` and the MCP answer are right.

## Class fit

`ACK_KEYS` is a selector over the population of acknowledgement shapes, written from the shapes that existed then (`abs_path`, `rel_path`). The derived path added a member, `{status, key, rel_path}`, that the selector never saw. The answer stays well formed (the JSON fallback prints it), so nothing reports the miss. Unlike the class's file-walk members, the population grew after the selector was written, by a change in another module.

## Symptom (Effect)

In a fresh opted-in repository (real `git init`, committed `.gitignore` line `/.codescout/derived.db*`, `docs/alpha.md` and `docs/beta.md` created through `codescout doc create`), `codescout doc augment alpha --prompt p` prints:

```
{
  "status": "ok",
  "key": "alpha",
  "rel_path": "docs/alpha.md"
}
```

The same command in a repository that has not opted in prints `ok`. `doc link` behaves the same.

## Reproduction

At `78c3ebe43` (branch `feat/e4c2-contract-20261120`): the test `doc_link_and_augment_print_ok_in_human_mode_in_an_opted_in_repository` in `tests/cli_doc.rs`, run against that commit's `src/cli/format.rs`, fails with the output above (`TMPDIR=/dev/shm scripts/with-slot.sh cargo test --test cli_doc doc_link_and_augment_print_ok_in_human_mode`; measured 2026-11-20 with `"key"` taken out of `ACK_KEYS` again).

## Environment

Linux; the `codescout` CLI (dev build) through `assert_cmd`; an opted-in checkout. Measured 2026-11-20.

## Root cause

`is_write_ack` (`src/cli/format.rs`) calls an object an acknowledgement when it says `ok` and every key is in `ACK_KEYS`. At `78c3ebe43` that list was `status, ok, text_twin, abs_path, rel_path, requested_id` (`src/cli/format.rs:83-90`). On the derived path `name_the_target` (`src/librarian/tools/artifact.rs`) promotes the bare `"ok"` of `link` and `augment` to `{status:"ok"}` and inserts `key` and `rel_path` instead of `abs_path`. `key` is not in the list, so `infer_shape` returns `Shape::Unknown` and `write_value` falls back to JSON. Measured 2026-11-20 by the red runs of the two tests under `## Tests added`.

## Evidence

### The red integration run

```
---- doc_link_and_augment_print_ok_in_human_mode_in_an_opted_in_repository stdout ----
assertion `left == right` failed: augment, human mode
  left: "{\n  \"status\": \"ok\",\n  \"key\": \"alpha\",\n  \"rel_path\": \"docs/alpha.md\"\n}\n"
 right: "ok\n"
```

## Hypotheses tried

1. **Hypothesis:** the derived answer `{status, key, rel_path}` fails `is_write_ack` only because of `key`. **Test:** add `"key"` to `ACK_KEYS`, re-run both tests. **Verdict:** confirmed. **Evidence:** "The red integration run" and the green run after the change.

## Fix

`"key"` added to `ACK_KEYS` in `src/cli/format.rs`, with the doc comments of `ACK_KEYS`, `is_write_ack` and `write_ack` naming the derived shape. An answer that also carries `id` (the derived path keeps `id` where the key cannot address the file) still is not an acknowledgement and prints as JSON, so the `id` stays visible.

## Fix provenance

- **SHA:** `0d6410e9a` (`feat/e4c2-contract-20261120`)
- **patch-id:** `c12a39d2eae001e1543919c86b215ab1159d5272`

## Tests added

- `cli::format::tests::a_derived_named_ok_prints_ok_in_human_mode` (`src/cli/format.rs`): `{status, key, rel_path}` and a null `key` are acknowledgements and print `ok`; with `id` the answer prints as JSON.
- `doc_link_and_augment_print_ok_in_human_mode_in_an_opted_in_repository` (`tests/cli_doc.rs`): an opted-in checkout, `doc augment` and `doc link` in human mode print `ok`, and `--json` gives `{status, key, rel_path}`.

## Workarounds

Pass `--json`, or ignore the JSON: it is the same acknowledgement.

## Resume

N/A once the fix commit is recorded.

## References

- Found by the E4c-2 whole-branch review (Important 1); ledger items t7m7, t7d1 (the ledger was in the git-ignored SDD workspace, removed after the landing; the facts are restated above).
