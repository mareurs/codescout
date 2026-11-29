---
kind: entry
status: fixed
title: link_scan session_log_template_citations_never_bind_to_a_foreign_repos_namesakes fails with a count of 1 where 0 is expected
anchors:
- tests/link_scan.rs sha256:cb531dff1b29c63d110a47e40c9f1e798667f8a41b5633af8e2542c6d04bcbdc
closed: 2026-11-29
created: 2026-11-29
entry_kind: bug
log:
- '2026-11-29 open created codescout:956feba5-1f1c-4deb-ad8f-b7a718466dd4'
- '2026-11-29 open -> fixed codescout:956feba5-1f1c-4deb-ad8f-b7a718466dd4'
status_since: 2026-11-29
---

**Summary:** `tests/link_scan.rs::session_log_template_citations_never_bind_to_a_foreign_repos_namesakes` fails on `experiments` in both gate lanes. Not caused by the file-contract branch: it fails on the main checkout without it.

**Symptom:** `tests/link_scan.rs:479:5: assertion left == right failed`, `left: Number(1)`, `right: 0`, on a scan of a scratch repository (`artifacts_scanned: 3`, `citations: 9`).

**Reproduction:** `scripts/with-slot.sh cargo test --test link_scan -- session_log_template_citations` on the main checkout at 3eb70ed6c: 0 passed, 1 failed, 8 filtered out.

**Root cause:** not investigated. The assertion at line 479 shows which counter is 1; read the full JSON in the failure output.

**Fix:** not investigated.

**Resume:** run the command above and read the counter at line 479.

## Closed

No longer reproduces. Verified 2026-11-29 on committed code at 1b1d8ef41 in a clean detached worktree of experiments: cargo test --test link_scan, 9 passed, 0 failed. Probably fixed by eaa72999b (patch-id 327d22b43f31); I did not bisect, so the cause is not confirmed.
