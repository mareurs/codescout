---
kind: entry
status: duplicate
title: gate.sh and with-slot.sh fail when the running sccache server's TMPDIR (a removed /dev/shm/codescout-gate-tmp.*) is gone; RUSTC_WRAPPER= is the workaround
closed: 2026-12-19
created: 2026-12-19
entry_kind: friction
friction_kind: other
log:
- '2026-12-19 inbox created codescout:ed4fc7b4-ee55-4681-b51b-c8fc01684e32'
- '2026-12-19 inbox -> duplicate codescout:53442150-b8fe-42da-8e11-5db8672645c2'
session: ed4fc7b4-ee55-4681-b51b-c8fc01684e32
severity: low
status_since: 2026-12-19
tool: gate.sh
---

## Evidence (auto)

- row 665651 · edit_file · edit_stale_match · 2026-12-19 05:48:36.955 · edit[4]: old_string not found in <project>/.worktrees/box-one-vocabulary/src/cli/boxes/scratch.rs. Nearest content at lines 27-27: use super::verb_slot::{README_WORDS, READ_WO

## Closed

Same cause as the friction filed by session 53442150 (the sccache server kept a gate's removed TMPDIR). Fixed in 764ea2d0a: gate.sh and with-slot.sh restart a server whose TMPDIR is gone, so RUSTC_WRAPPER= is no longer needed as a workaround.
