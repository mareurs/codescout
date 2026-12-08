---
kind: entry
status: inbox
title: box promote cannot set a field the target requires (severity, confidence), so the move takes add plus close
created: 2026-12-08
entry_kind: friction
friction_kind: missing-capability
log:
- '2026-12-08 inbox created codescout:97821387-518c-4fff-b9c7-a07bac4fa3ef'
session: 97821387-518c-4fff-b9c7-a07bac4fa3ef
severity: med
status_since: 2026-12-08
tool: box
---

Reported by session codescout-5e on 2026-12-08 during a carbon-migration sweep (5 decisions, 1 bug).

**Observed:** `box <src> promote <entry> --to <box>/<collection> --kind K` is refused when the target readme declares a required field, and promote takes no field flags. A source box that declares no fields cannot hold the value first ("not a writable field").

**Workaround:** `add` in the target with the field, then `close <src> promoted` with a `**Promoted to:**` line. Two or more calls per entry, and promote's file and link moves are lost.

**Related, from the same report:** (1) a same-day promote of an entry filed today collides on the key and says so only after the add; (2) a decision that cites the promoted source by key then shows as suspect in `box adr check` (repointed by hand, 17279b58b).

**For Box v2:** promote should take the target type's required fields, as add does, or map a source field of the same name. The typed `bug` ledger of phase 1 requires `severity`, so this applies to it too.

## Now

2026-12-09: `box promote --to` accepts the destination's declared field flags using the same scalar, number and list parser as `box add`. The destination schema validates required fields and their types before the promotion can prepare `.gitignore` or file or move anything. Retrying under a different title keeps the field arguments. Box v2 phase 1 is handling the choice of kind and initial status separately.

Verified in a temporary Git repository on the rebuilt CLI: the old command changed `.gitignore` before refusing a missing field when the source had a hidden attachment. The new command refused both a missing field and an invalid enum without changing `.gitignore`, either entry, or the attachment. The valid promotion wrote the enum and repeated list values and moved the attachment. The CLI and lifecycle test suites passed. Keep the entry in the inbox pending measurement in live sessions.
