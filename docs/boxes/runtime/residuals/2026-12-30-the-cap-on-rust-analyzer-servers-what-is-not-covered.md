---
kind: entry
status: open
title: 'The cap on rust-analyzer servers: what is not covered'
created: 2026-12-30
entry_kind: residual
log:
- '2026-12-30 open created codescout:277c7017-e194-4264-aba3-01acaa359b8c'
status_since: 2026-12-30
---

From [[2026-12-04-cap-the-number-of-language-servers-rooted-at-linked]], merged as `0133a2ca7` on 2026-12-30.

- **Not seen on the live machine yet.** Tests with real mux processes and one run of three sessions with real `rust-analyzer` passed. After the next install, check on a busy day that at most 3 unused servers stay: `pgrep -af 'codescout mux.*rust'`.
- **`edit_code` rename has no retry.** When the server ends between the lookup and the rename, the call returns the raw connection error and writes nothing. The window is short, because the mux hangs up at once.
- **A mux whose event loop is stuck** counts and never ends (a client that stops reading can block a write). Suspected from the code, not reproduced.
- **`cachePriming` off** would save 1.7 GiB per server for a first answer that is 7 s later (one run). A decision, if 3 servers are still too much.
