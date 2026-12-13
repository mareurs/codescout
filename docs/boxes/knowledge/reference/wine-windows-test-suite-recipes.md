---
kind: entry
status: in-force
title: 'Wine Windows test suite: Recipes'
created: 2026-12-13
entry_kind: reference
log:
- '2026-12-13 in-force created codescout:fe51138d-4a63-442e-ae09-6ae7f64fed8d'
revisit_by: 2027-03-14
status_since: 2026-12-13
---

Rust lib tests (lean build ~1m20s), then run one test under Wine; run the exe at once, the slot may be reused:

    scripts/with-slot.sh cargo test --lib --no-default-features --target x86_64-pc-windows-gnu --no-run
    WINEDEBUG=-all wine <slot>/x86_64-pc-windows-gnu/debug/deps/codescout-<hash>.exe <filter> --test-threads=1

Python tests (repo root): `PYTHONDONTWRITEBYTECODE=1 WINEDEBUG=-all wine 'C:\Python311\python.exe' -m pytest
tests/<file>.py -q -p no:cacheprovider`. A script outside the prefix is `Z:\home\...`. stderr carries `MESA-EGL ... pci id`
noise: ignore it.

Windows codescout server, driven from Linux (the `tools/wine-repro/` scripts):

    scripts/with-slot.sh cargo build --bin codescout --no-default-features --features http --target x86_64-pc-windows-gnu
    cp <slot>/x86_64-pc-windows-gnu/debug/codescout.exe ~/.wine/drive_c/codescout-bin/<name>.exe
    tools/wine-repro/make-project.sh                      # once; refuses if C:\pybig exists
    tools/wine-repro/cycle.sh <name>.exe <port> <label>   # one cold cycle: 2 references calls, timed

`cycle.sh` runs `wineserver -k` before and after, which stops EVERY process in the default prefix. The server is
`codescout.exe start --project C:\pybig --transport http --port N --auth-token wine-test`, endpoint
`http://127.0.0.1:N/mcp` (needs `Accept: application/json, text/event-stream` and a bearer token).
`tools/wine-repro/mcp_call.py <port> <tool> '<json>' ...` is the client. There is no `Mux` subcommand on Windows
(`cfg(unix)`): the server talks to pyright directly. The HTTP transport needs the `http` feature, which
`--no-default-features` removes.

To test another revision: `git worktree add --detach <scratchpad>/wt <rev>`, build there with `with-slot.sh`, copy the
exe, `git worktree remove --force`. Never mutate the shared checkout. A controlled red is mandatory: a test that is
green on the broken code proves nothing.

**Part of:** [[wine-windows-test-suite-set-up-2026-11-08]]
