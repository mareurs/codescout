---
kind: entry
status: promoted
title: 'RC-21: Running the synthetic test module directly skipped the FreezeMenuGuard regressions defined after'
closed: 2026-11-25
created: 2026-11-25
entry_kind: catch
log:
- '2026-11-25 promoted created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-11-25
---

**Old id:** RC-21
**Author:** 571eb3d6
**Bug:** [[2026-09-25-codex-freeze-tests-after-main]]
**Cluster:** cluster/declared-not-wired
**Date:** 2026-09-25
**Fix:** f0125e0e (patch-id f57b7cf16581abab25e3ae878ee25dc8cd7fe146)
**Lesson home:** buddy:testing-snow-leopard
**Outcome:** fixed
**Promotion:** promoted
**Reviewer:** Codex
**Source:** docs/research/2026-09-25-codex-stage3-stage4-review.md
**Title:** Running the synthetic test module directly skipped the FreezeMenuGuard regressions defined after unittest.main()
**Promoted to:** ~/.buddy/memory/testing-snow-leopard/assert-on-what-was-written.md (2026-09-28, not in git)

### RC-21 — Running the synthetic test module directly skipped the FreezeMenuGuard regressions defined after unittest.main()

**Missed:** the class was added below `unittest.main()`, so running the file directly ran 16 tests, not 21. The recorded 21-test pass came from discovery.
**Found by:** comparing a direct run with import discovery.
**Lesson:** keep `unittest.main()` below the last TestCase.
