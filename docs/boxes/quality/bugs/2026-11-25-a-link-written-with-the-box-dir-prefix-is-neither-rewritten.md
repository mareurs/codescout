---
kind: entry
status: fixed
title: A link written with the box-dir prefix is neither rewritten by promote nor reported by check afterwards
anchors:
- src/cli/boxes/files.rs sha256:a17f8ae979ff51ce2aa462d1d6f836c7a9cbdbac6ba7771a22259300889cef27
closed: 2026-11-25
created: 2026-11-25
entry_kind: bug
log:
- '2026-11-25 open created codescout:72b5fd28-6ef7-470e-a187-fd7e23bdd49d'
- '2026-11-25 open -> fixed codescout:72b5fd28-6ef7-470e-a187-fd7e23bdd49d'
status_since: 2026-11-25
---

**Summary:** `check` counts `docs/trackers/<lifecycle>/<box>/files/<key>/a.py` as a link of the source box (the prefix is stripped), but `rewrite_file_links` replaces only the exact prefixes `files/<old-key>/` and `.hidden/<old-key>/`. After a promote such a link points at nothing, and no verb reports it (the key belongs to no entry of the target box).

**Seen by:** the Task 9 review (real binary).

**Fix:** one shared link-start rule for rewrite and check, with the box-dir form handled in both.

## Fix provenance

- **SHA:** `02e76563b6468ed2c36ceb1471ab601242e72c8e` (`experiments`)
- **patch-id:** `f8b15d473ccd7061aee2e3112ebc5b4a6a12d816`

## Closed

Fixed in 02e76563b: rewrite_file_links takes the source and target box folders and turns <dir>/files/<key>/ and <dir>/.hidden/<key>/ as well as the bare forms, the forms check counts. Test: rewrite_file_links_follows_the_box_dir_form_that_check_reads.
