---
kind: entry
status: current
title: 'uid 0 in a user namespace changes what tests see: nest a second namespace to get the real uid back'
blind_spot: Unmapped users, root included, still show as uid 65534; the two librarian-hooks failures of the single-namespace setup were not traced, only shown gone in the nested setup.
created: 2026-11-23
entry_kind: pitfall
log:
- '2026-11-23 current created codescout:8ad21061-c9f3-4a3a-8d6a-8f7d4017da16'
question: Why do tests fail only when the gate runs in unshare -Urm, and how do I keep the mounts and the real uid?
run: unshare -Urm ... exec unshare --user --map-user=$HOST_UID --map-group=$HOST_GID <command>
source: docs/trackers/ledgers/adr/2026-11-23-the-gate-builds-at-one-constant-path-in-nested-namespaces-so.md
status_since: 2026-11-23
verified_at: '2026-11-23: the failures (E8 first attempt) and the nested fix (smoke test, then E8-2) both ran'
---

`unshare -Urm` maps the real user to uid 0 inside. A process there is root of its own namespace. Three things follow for a test run:

- `geteuid()` is 0, so a test that refuses to run as root fails. Two `memory_write_history` tests did: `assertion left != right failed: run permission regression unprivileged`.
- With the default capabilities, root reads a `chmod 000` file it owns. Dropping them (`setpriv --bounding-set=-all --inh-caps=-all --ambient-caps=-all`) makes it denied again, but `geteuid()` stays 0.
- Two `server_installs_librarian_hooks` tests failed with `Permission denied (os error 13)` in this setup. The cause was not traced.

**Right:** make the mounts in the outer namespace, then enter an inner user namespace that maps the real uid back, and run the command there. The mounts stay visible, the uid is the real one, and the effective capability set is empty (the `CapEff` line of `/proc/self/status` is all zero). Files written inside belong to the real user on the host:

```
export HOST_UID="$(id -u)" HOST_GID="$(id -g)"
unshare -Urm bash -c '
  mount --bind <target> <constant>/target
  mount --bind "$PWD" <constant>/src
  cd <constant>/src
  exec unshare --user --map-user="$HOST_UID" --map-group="$HOST_GID" <command>'
```

**Side effect that remains:** files of other users, root included, show as uid 65534. A test that asserts `owned by uid 0` for `/` fails: `tests/cli_py.rs` did so until 5ccf7ed4c, and since then it reads the owner of `/` from the file. A commit older than that still has the old assertion.
