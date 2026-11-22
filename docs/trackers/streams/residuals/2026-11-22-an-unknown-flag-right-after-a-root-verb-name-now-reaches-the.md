---
kind: entry
status: open
title: An unknown flag right after a root-verb name now reaches the script instead of failing in clap
created: 2026-11-22
direction: box
entry_kind: residual
log:
- '2026-11-22 open created codescout:c49182f2-8453-42a6-ac0e-5ec4bc58f43a'
source: merge review of the box timeline, 2026-11-22
status_since: 2026-11-22
---

**Open.** The timeline work added `allow_hyphen_values` on the Python `verb` argument (the clap definition of the `verb` argument of the box command), so `codescout box top --foo` passes `--foo` to the script where it was a clap error; known flags such as `--json` and `--help` are still parsed after a key (checked in clap_builder 4.6.0, by reading). Decide whether a root-verb script should see an unknown flag, and pin the choice with a test.
