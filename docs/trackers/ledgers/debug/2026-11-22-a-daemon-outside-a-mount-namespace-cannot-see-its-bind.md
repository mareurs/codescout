---
kind: entry
status: current
title: A daemon outside a mount namespace cannot see its bind mounts (the sccache server)
blind_spot: Two servers (host and namespace) write to the one cache directory at times; not measured.
created: 2026-11-22
entry_kind: pitfall
log:
- '2026-11-22 current created codescout:8ad21061-c9f3-4a3a-8d6a-8f7d4017da16'
question: Why does cargo with sccache fail with Failed to write dep-info once the build runs in a private mount namespace?
run: export SCCACHE_SERVER_PORT=<free port> inside the namespace; sccache --stop-server before leaving it
source: docs/trackers/ledgers/adr/2026-11-23-the-gate-builds-at-one-constant-path-in-nested-namespaces-so.md
status_since: 2026-11-22
verified_at: '2026-11-23: the failure and the fix both ran (E2 first run, then E5 to E5e)'
---

A bind mount made in a private mount namespace (`unshare -Urm`) exists only for the processes in that namespace. `sccache` is a client and a server. The client starts a server once and reuses it. A server that started outside the namespace sees the host path, not the bind mount, so a compile through it cannot write its output.

**What showed it:** the first E5 run stopped at the first compile with

```
sccache: error: Failed to write dep-info to <constant path>/target/debug/deps/<unit>.d
```

and `cargo` returned 101 after 1 s.

**Right:** start a server of your own inside the namespace, on a port nothing else uses, and stop it before you leave:

```
unshare -Urm bash -c '
  export SCCACHE_SERVER_PORT=49133
  mount --bind <target> <constant>/target
  ...cargo ...
  sccache --stop-server'
```

Use a different port for each namespace that runs at once.

Not measured: two servers (the host one and this one) write to the one cache directory at times.
