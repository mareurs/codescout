---
kind: entry
status: recorded
title: 'T-20: Three proxies for "what code is running", none of them the process'
closed: 2026-11-25
created: 2026-11-25
entry_kind: observation
log:
- '2026-11-25 recorded created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-11-25
---

**Old id:** T-20
**Tool:** run_command
**Verdict:** wrong-tool
**Summary:** Asking whether a just-committed fix was live, ran `strings target/release/codescout`, found the new response fields, and took that as confirmation. The conclusion was right; the evidence was not — strings reads the on-disk binary, which is not the image a long-lived server process is running, and that is the same reason codescout_sha is the recommended discriminator, so the check reached for exactly the artifact the recommendation exists to replace. Three signals measured in one minute all disagreed: `codescout version` (on-disk) said 8ad83c42 with git_dirty true, the running server's usage.db rows said 536b9581, and the code actually executing contained neither (2d8c7f39). What settled it was calling the changed behaviour and reading the response — only a tool call interrogates the process serving the call; every other signal is a correlate. The dirty-build half is filed as [[2026-11-26-bl-24-usage-db-records-a-sha-that-need-not-describe-the:BL-24]]. NOTE: no **Verdict:** line in the section.

### T-20 — Three proxies for "what code is running", none of them the process

Asking whether a just-committed fix was live, `strings target/release/codescout` found
the new response fields, and that was taken as confirmation. The conclusion was right;
the evidence was not — `strings` reads the **on-disk binary**, which is not the image a
long-lived server process is running. That is the same reason `codescout_sha` is the
recommended discriminator, so the check reached for exactly the artifact the
recommendation exists to replace.

Measured in one minute, all disagreeing:

| signal | said |
|---|---|
| `codescout version` (on-disk) | `8ad83c42`, `git_dirty: true` |
| running server's `usage.db` rows | `536b9581` |
| code actually executing | neither — contained `2d8c7f39` |

What settled it was **calling the changed behaviour** and reading the response. Only a
tool call interrogates the process serving the call; every other signal is a correlate.
(The dirty-build half is filed as [[2026-11-26-bl-24-usage-db-records-a-sha-that-need-not-describe-the:BL-24]].)
