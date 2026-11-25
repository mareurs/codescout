---
kind: entry
status: open
title: A link written with the box-dir prefix is neither rewritten by promote nor reported by check afterwards
anchors:
- src/cli/boxes/files.rs sha256:a17f8ae979ff51ce2aa462d1d6f836c7a9cbdbac6ba7771a22259300889cef27
created: 2026-11-25
entry_kind: bug
log:
- '2026-11-25 open created codescout:72b5fd28-6ef7-470e-a187-fd7e23bdd49d'
status_since: 2026-11-25
---

**Summary:** `check` counts `docs/trackers/<lifecycle>/<box>/files/<key>/a.py` as a link of the source box (the prefix is stripped), but `rewrite_file_links` replaces only the exact prefixes `files/<old-key>/` and `.hidden/<old-key>/`. After a promote such a link points at nothing, and no verb reports it (the key belongs to no entry of the target box).

**Seen by:** the Task 9 review (real binary).

**Fix:** one shared link-start rule for rewrite and check, with the box-dir form handled in both.
