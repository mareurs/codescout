---
kind: entry
status: fixed-verified
title: box promote cannot set a field the target requires (severity, confidence), so the move takes add plus close
closed: 2026-12-11
created: 2026-12-08
entry_kind: friction
friction_kind: missing-capability
log:
- '2026-12-08 inbox created codescout:97821387-518c-4fff-b9c7-a07bac4fa3ef'
- '2026-12-11 inbox -> fixed-verified codescout:2e44c4f3-0c75-4406-8595-2edd5c9accba'
session: 97821387-518c-4fff-b9c7-a07bac4fa3ef
severity: med
status_since: 2026-12-11
tool: box
---

Reported by session codescout-5e on 2026-12-08 during a carbon-migration sweep (5 decisions, 1 bug).

**Observed:** `box <src> promote <entry> --to <box>/<collection> --kind K` is refused when the target readme declares a required field, and promote takes no field flags. A source box that declares no fields cannot hold the value first ("not a writable field").

**Workaround:** `add` in the target with the field, then `close <src> promoted` with a `**Promoted to:**` line. Two or more calls per entry, and promote's file and link moves are lost.

**Related, from the same report:** (1) a same-day promote of an entry filed today collides on the key and says so only after the add; (2) a decision that cites the promoted source by key then shows as suspect in `box adr check` (repointed by hand, 17279b58b).

**For Box v2:** promote should take the target type's required fields, as add does, or map a source field of the same name. The typed `bug` ledger of phase 1 requires `severity`, so this applies to it too.

## Now

Box v2 phase 1 and the promotion field flags are both on `experiments`. `box promote --to` uses the parser from `box add` for the destination's declared fields. It resolves the destination kind first, applies `required_for(kind)`, and keeps the supplied field flags in retitle retries. A mixed ledger without a default needs `--kind` before its fields are checked.

On 2026-12-09, a temporary Git repository with a mixed `bug`/`task` destination exposed a remaining write on refusal. With `--severity med` and a missing or undeclared kind, the earlier command could add `.hidden/` to `.gitignore` before refusing. The rebuilt CLI asks for a valid kind before preparing attachments and leaves `.gitignore`, both entries, and the attachment alone on those refusals. A `task` promoted without severity. The promotion tests also cover refusal for a `bug` without severity and creation with `--severity med`. Keep the entry in the inbox pending measurement in live sessions.

## Closed

Fixed by d392e183e (destination field flags) and 1e24553b4 (destination kind resolved before preflight). Verified 2026-12-11 in a scratch repo with the built CLI: promote to a bug collection without --severity refuses before any write and names the field; with --severity med it files the bug with severity med and closes the source as promoted. The 78 promote unit tests pass after 29971ec12 repaired a fixture that gave two boxes the same key, which made 14 of them fail on file systems where read_dir listed box n first.
