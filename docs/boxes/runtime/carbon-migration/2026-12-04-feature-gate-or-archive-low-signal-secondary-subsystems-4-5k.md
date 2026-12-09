---
kind: entry
status: promoted
title: Feature-gate or archive low-signal secondary subsystems (~4.5k prod / ~9.8k total LOC)
closed: 2026-12-08
created: 2026-12-04
entry_kind: residual
log:
- '2026-12-04 open created codescout:anonymous'
- '2026-12-08 open -> promoted codescout:22d18c64-6c1b-4f9f-89ef-29efcb9a43bd'
status_since: 2026-12-08
---

**What happened or what I chose:** Census of 12 secondary subsystems (`23,406` LOC + `1,533` wrapper LOC) against 30d `.codescout/usage.db` (`284,765` rows) separated live core components (`engines` 9,079 deliveries, `map`, `mcp_resources`, `operator_rules`, plus <7d `transcripts` and `cli/anchor_gate`) from 5 zero-signal candidates:
- `src/library/` (`1,220` prod / `1,639` test + `461` wrapper): `0` explicit registrations/queries (`2` `scope="all"`), yet coupled across `11` prod files and scans manifests on every `workspace(activate)`.
- `src/migrate/` (`997` prod / `1,922` test): legacy CLI only, untouched since `2026-10-31`.
- `src/observations/` (`1,665` prod / `478` test + `95` wrapper): `0` live captures here, hooked into `src/server.rs` and `src/util/fs.rs` (unrelated to `buddy`'s `pika_observations`).
- `src/peer/` (`895` prod / `642` test + `183` wrapper): `0` calls.
- `src/legibility/` (`368` prod / `344` test + `293` wrapper): `0` `legibility_scan` calls.

**Validation 2026-12-04 (second session):** The LOC counts are confirmed. The `peer` zero comes from the setup: `PeerTool` is registered only when peer is enabled (`peer_enabled_at_runtime`, `src/server.rs:454`), and `.codescout/project.toml` has no `[peer]` table, so `0` calls is not evidence of no need. The `library` zero holds: `0` `workspace(action=libraries|register_library)` calls and `0` `scope="libraries"` calls in 30d. The `legibility_scan` zero holds: `usage.db` logs both the MCP `librarian` tool and `codescout call librarian` (`call:librarian`), and neither has a `legibility_scan` call. The `observations` zero was not checked. Every zero is from this one repository only.

**Why it matters later:** Feature-gating `observations` and `library` removes hot-path hooks and `activate` I/O immediately; gating `migrate`, `peer`, and moving `legibility` out as a box script trims ~9.8k LOC of compile/maintenance weight. Also add `usage.db` logging to `ServerHandler::read_resource` (`src/server.rs:3070-3122`) before judging `mcp_resources`.

## Closed

**Promoted to:** [[2026-12-08-feature-gate-or-archive-low-signal-secondary-subsystems-4-5k]]
