---
kind: entry
status: inbox
title: 'start --locked-project does not hold read_file and grep to the project: an absolute path, a .. path and a symlink outside it are read'
created: 2026-12-31
entry_kind: friction
friction_kind: other
log:
- '2026-12-31 inbox created codescout:07c750bc-72fa-4043-b640-cd9ea8ea8bd4'
session: 07c750bc-72fa-4043-b640-cd9ea8ea8bd4
severity: low
status_since: 2026-12-31
tool: read_file
---

Probed 2026-12-31 over stdio with `codescout start -p P --read-only --locked-project` and decoy files.

- `read_file` returned the text of a file outside P for an absolute path, for `../out/o.txt` and for a symlink inside P that points outside.
- `grep` with an absolute `path` outside P returned its lines. A `workspace` of another folder was pinned to P, as meant.
- Inside P, `read_file` returned `.env` and `id_rsa`.

The help says "pin workspace args, and filter out-of-root hits", so a caller that starts the server to confine an untrusted reader can take it for a read boundary. Wanted: refuse an explicit path whose real path is outside the locked root, or say in the help that the lock is no read boundary. Writes, commands and `activate` were refused as expected.
