---
kind: entry
status: open
title: A disk-backed TMPDIR fills with .tmp* folders, most of them empty
created: 2026-12-29
entry_kind: residual
log:
- '2026-12-29 open created codescout:272998ed-db43-4127-baae-e9e439a9071e'
status_since: 2026-12-29
---

**Seen 2026-12-29**, about 14 h after boot: 6322 entries named .tmp* in a TMPDIR on btrfs, 2227 of them older than 1 h, 1 older than 24 h. In a sample of 300 old folders 272 were empty; the others held fixtures such as proj, .codescout, secret.txt, checkout.

**Not known:** which process makes them. The name is the default of the Rust tempfile crate. A test killed on a timeout runs no drop, and load tests ran that day; neither was verified as the cause.

**Not covered by** the bug about coordination directories in /tmp: that is one named family on tmpfs.

**What stops it:** nobody has traced which test leaves them.
