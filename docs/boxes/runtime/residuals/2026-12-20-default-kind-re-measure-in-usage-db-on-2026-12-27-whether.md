---
kind: entry
status: open
title: 'default_kind: re-measure in usage.db on 2026-12-27 whether box adds without --kind still get refused or filed under the default'
created: 2026-12-20
entry_kind: residual
log:
- '2026-12-20 open created codescout:b979af4a-f3a8-4f06-8bc8-df209a3f70e3'
status_since: 2026-12-20
---

**What is left:** `default_kind` (b5a33f775) is merged and released by rb.sh on 2026-12-20 22:26. Seven days of use are not yet recorded.

**Done-condition:** on or after 2026-12-27, count in `.codescout/usage.db` the `box ... add` calls without `--kind` since 2026-12-20: how many were filed under a box's `default_kind` (note "no kind was given; filed as ...") and how many were still refused. Close this entry with the counts.
