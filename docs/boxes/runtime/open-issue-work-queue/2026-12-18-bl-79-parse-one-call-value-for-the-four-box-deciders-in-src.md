---
kind: entry
status: open
title: 'BL-79: parse one Call value for the four box deciders in src/cli/boxes/mod.rs'
created: 2026-12-18
entry_kind: task
log:
- '2026-12-18 open created codescout:ed4fc7b4-ee55-4681-b51b-c8fc01684e32'
status_since: 2026-12-18
---

**Phase:** 1. **Bug:** [[2026-11-22-four-functions-in-src-cli-boxes-mod-rs-each-re-decide-one]]

**Next:** Parse one `Call` (key, verb, form, wants-json) in `evaluate_run` and hand it to the four consumers; the help word part is done.

**Status note:** triaged 2026-12-18, cleanup run 1. Evidence: `is_help_word` at src/cli/boxes/mod.rs:733 is the one help-word spelling (ba76c0685, 354141ffb); the deciders still decide apart: `asks_for_help` mod.rs:740, `wants_json` :803, `answer_of` :868, `usage_input` :1348; option parsers keep own `--help`/`-h` arms at flush.rs:490, migrate.rs:190, mv.rs:131.
