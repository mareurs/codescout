---
kind: entry
status: open
title: 'codescout box with no key got slower from 2026-12-17 to 2026-12-24: median 1.5 to 2.7 s, p95 2.4 to 8.8 s; cause unknown'
created: 2026-12-24
entry_kind: measurement
log:
- '2026-12-24 open created codescout:b892625b-8a92-4e23-915e-eaaea917e1f7'
status_since: 2026-12-24
---

**Measured 2026-12-24** in this repository's usage.db: `tool_name='call:box'`, verb `open`, key null, rows with no `cc_session_id` (a poller, 604 to 1,732 calls a day). Median / p95 in ms: 12-17 1455/2371, 12-18 1468/2185, 12-19 1548/4770, 12-20 2606/7688, 12-21 2444/8394, 12-22 1747/5142, 12-23 2839/9639, 12-24 2711/8771.

**Not separated:** the machine load (about 50 on 2026-12-24) from a change in the code. **Do:** time the builds of 2026-12-17 and today one after the other on the same tree.
