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

From [[2026-12-04-cap-the-number-of-language-servers-rooted-at-linked]]. The cap is installed on the laptop since 2026-12-30 18:34 (`c04c5097f`). With the installed binary and no setting, five fake servers went down to the three used last.

- **The fixes of the two mux freezes are installed too** since 2026-12-30 19:30 (`3ed7cd087`, gate green): [[2026-12-30-mux-a-client-that-does-not-read-freezes-the-server-for-every]], [[2026-12-30-mux-a-large-document-that-a-client-sends-while-the-server-is]]. Both reproductions pass with the installed binary. A mux that an older binary started keeps the old code until it ends.
- **Not seen on a busy day yet.** After some hours with many sessions, check that at most 3 unused servers stay: `pgrep -af 'codescout mux.*rust'`.
- **`edit_code` rename has no retry.** When the server ends between the lookup and the rename, the call returns the raw connection error and writes nothing. The window is short, because the mux hangs up at once.
- **Order of a late `didClose`:** when the mux hangs up on a client and another client opens the same document at that moment, the server can get the close after the open. A stress test aimed at the window (a reviewer, 40,000 runs) hit it 671 times, and 47 times before the fix. One writer task with a queue that is filled under the state lock would end it.
- **Several clients that do not read** cost 10 s each, one after the other (3 clients: about 30 s once).
- **The handshake of a starting mux** writes to the server without a limit. Only read in the code.
- **`cachePriming` off** would save 1.7 GiB per server for a first answer that is 7 s later (one run). Decide it only if 3 servers are still too much.
