---
kind: entry
status: open
title: 'symbols use counts: a Python row can read 0, and what agents do with uses=? is not measured'
created: 2026-12-28
entry_kind: residual
log:
- '2026-12-28 open created codescout:943dc9ff-948c-463a-98de-8b5947a7b15b'
status_since: 2026-12-28
---

**What is open.** The use count of the single-file `symbols` overview is built (`src/tools/symbol/overview_uses.rs`, first commit `ee3f79832`). Three points were left:

1. The pass sends the language server's `references` request alone and does not see the warning "0 references outside the definition file", so a Python row can read `uses=0` where the real count is higher.
2. Not measured: whether agents count again with grep when rows read `uses=?`, right after a server start above all.
3. The ten-file cost measurement was not repeated with the built pass.

**Where it came from.** [[2026-11-30-one-call-for-a-whole-file-question-symbols-that-carry-each]], closed as adopted on 2026-12-28; its text holds the measurements.

**What would close it.** A count that reads `?` and not 0 when the server gave no outside reference, and one reading of `usage.db` for a grep on the same names after a `uses=?` answer.
