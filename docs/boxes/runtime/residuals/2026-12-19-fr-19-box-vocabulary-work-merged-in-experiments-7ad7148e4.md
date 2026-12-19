---
kind: entry
status: open
title: 'FR-19 box vocabulary work (merged in experiments 7ad7148e4): deferred minors and the MCP status-alias gap'
created: 2026-12-19
entry_kind: residual
log:
- '2026-12-19 open created codescout:ed4fc7b4-ee55-4681-b51b-c8fc01684e32'
status_since: 2026-12-19
---

The seven repairs of FR-19 are in `experiments` (not pushed). Reviews left these on purpose:

- **MCP route:** `memory(box=...)` calls `box_close_with` / `box_set` directly and does not read `status_aliases`; only the CLI verbs `close` and `edit --status` do. An agent meets two status vocabularies by route. Decide: read the alias in the core, or document it in the tool description.
- **Cost:** `rewrite` still loads the whole collection before the core (rewrite.rs, `rewrite`), and `add` loads it for `declared_fields`; the alias and declared-name reads use the readme-only `readme_schema` now. A readme-only loader for these two would cut one full parse per `close`/`add`.
- **Verb slot:** `fixed <entry>` closes through `close`'s fuzzy entry resolution (a single word that matches one key or title); `natural::apply` has the same reading for `fix`/`done` and was left alone. `Scratch::close` drops words after `<entry> <status>` silently (pre-existing). `scratch readme --session S` is refused (rule 3 needs the word alone). `one_form` matches by shape: `--text <x> --encoded` on scratch drops the flag. No test for a `--session` value that starts with `-`, or `--session` given twice.
- **Wording:** the doc of `parse_status_aliases` and goal 7 of the spec say read/readme words are read "before a status"; `verb_slot::apply` checks a status or alias first. The schema refuses such an alias, so only the stated order is reversed.
- **Tests:** several tests only pin today's behaviour (guards); the natural-first pin cannot catch a swap of the two calls on its fixture; `add --text reason -` into a collection that declares `reason` without a body is refused for the missing body with a move note riding on the refusal; no test for a source kind that the target declares next to a different default kind (may not be buildable); `noted_through` duplicates `close_through`; `ENTRY_KEY_NAMES` duplicates the `ENTRY_KEYS` string.
- **Re-measure:** 2026-12-26, on FR-19 (`quality/frictions`), with the two query changes written there.
