---
kind: entry
status: done
title: codescout start aborted 8 times on 2026-12-30 inside the bwrap sandbox of a read-only helper agent; the cause is not known
closed: 2026-12-30
created: 2026-12-30
entry_kind: residual
log:
- '2026-12-30 open created codescout:46cdbba8-110b-45da-857b-94a43c02f8ca'
- '2026-12-30 open -> done codescout:46cdbba8-110b-45da-857b-94a43c02f8ca'
status_since: 2026-12-30
---

**Seen:** 8 core dumps (SIGABRT) from 11:19:10 to 11:21:38, in pairs, of `codescout start -p <another repository> --locked-project` in a systemd user unit that runs `bwrap --unshare-all --clearenv`. `coredumpctl list --since 2026-12-30` lists them.

**Not known:** the panic text. The stack has no symbols, the core files are not readable by this user, and `addr2line` on `target/release/codescout` gives unrelated functions, so the binary may have been rebuilt since. `.codescout/crash.log` of that repository was last written on 2026-12-19, so it does not explain them; the Tokio shutdown panic in it is the fixed friction `2026-12-20-codescout-writes-a-panic-to-codescout-crash-log-at-process`.

**Next step:** run the same command in the same sandbox and read its stderr.

## Closed

The next step was run on 2026-12-30: the same command in the same sandbox aborts with "No CA certificates were loaded from the system" at src/retrieval/transport.rs:40, and answers when the CA folders are bound. The cause, the minimal reproduction and the proposed fix are in [[quality/bugs/2026-12-30-codescout-start-aborts-when-the-system-has-no-ca]]. The crash.log was lost because .codescout was a tmpfs in that sandbox.
