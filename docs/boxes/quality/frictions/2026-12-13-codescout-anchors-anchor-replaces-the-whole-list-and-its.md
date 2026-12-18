---
kind: entry
status: fixed-verified
title: codescout anchors --anchor replaces the whole list and its answer does not say how many anchors it dropped
closed: 2026-12-18
created: 2026-12-13
entry_kind: friction
friction_kind: other
log:
- '2026-12-13 inbox created codescout:475155e2-5664-42bc-ae5e-c201e7800a13'
- '2026-12-17 inbox -> fixing codescout:b979af4a-f3a8-4f06-8bc8-df209a3f70e3'
- '2026-12-18 fixing -> fixed-verified codescout:b979af4a-f3a8-4f06-8bc8-df209a3f70e3'
session: 475155e2-5664-42bc-ae5e-c201e7800a13
severity: low
status_since: 2026-12-18
tool: codescout anchors
---

**What happened (2026-12-13):** a spec held 5 anchors. `codescout anchors <spec> --anchor A --anchor B` answered "wrote 2 anchor(s)", and I committed it. The 5 were gone; I saw it only when the next plain `codescout anchors <spec>` listed 2. The help says "`--anchor` replaces the list", so the behaviour is documented.

**Fixed 2026-12-17:** branch `fix/friction-wave-3`, commit 0895e29a6, merged into experiments at 4cd1127ea. `--anchor` names the anchors it drops and says the list is replaced (text note; `dropped` list in --json); a call that drops nothing, and `--drop`, say nothing about dropping. No `--add` flag. Test: `replacing_the_anchors_names_the_ones_it_drops`. Not yet re-measured with scripts/friction-probe.py.

**What would help:** the answer says what it understood, per the lenient law: "replaced 5 anchors with 2 (dropped: …)". An agent that wants to add one anchor then sees the loss before it commits. An `--add` flag would give the guessed call.


## Evidence (auto)

- row 583857 · create_file · target_already_exists · 2026-12-13 20:27:41.493 · file already exists: <path> — hint: Use edit_file to modify, or pass overwrit
- row 583734 · call:doc · - · 2026-12-13 20:14:18.873 · `id`: no committed or working-tree document of this checkout has the key `verify`; doc(action="find") lists the keys
- row 583732 · call:doc · - · 2026-12-13 20:14:18.722 · `id`: no committed or working-tree document of this checkout has the key `tracking`; doc(action="find") lists the keys
- row 583696 · call:doc · - · 2026-12-13 20:11:42.102 · `id`: no committed or working-tree document of this checkout has the key `tracking`; doc(action="find") lists the keys

## Closed

Replayed 2026-12-18 on the installed binary: `codescout anchors <spec> --anchor a.txt --anchor b.txt` wrote 2 anchors; then `--anchor a.txt` alone answered `dropped 1 of the 2 anchors held: b.txt; --anchor replaces the list, so give every anchor again to keep one`, and then the commit line.
