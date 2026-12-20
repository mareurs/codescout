---
kind: entry
status: open
title: A CLI command that prints to a closed pipe panics on the write (Broken pipe) and, with panic=abort, dumps core
created: 2026-12-20
entry_kind: bug
log:
- '2026-12-20 open created codescout:efe9e4c6-e149-4841-bca8-37df01d29fd8'
severity: low
status_since: 2026-12-20
unverified: 'true'
anchors:
- src/main.rs sha256:bf2652e962225281dacf40522bc4b9069ef32c85cb7cf9e01fac951bbea6422e
---

## Reproduction

NOT reproduced on demand. Two `crash.log` lines record the panic:

- `/home/marius/work/claude/codescout/.codescout/crash.log`, epoch 1797719718: `panicked at library/std/src/io/stdio.rs:1168:9: failed printing to stderr: Broken pipe (os error 32)`. It matches the `SIGABRT` core of pid 3508778 (2026-12-20 00:35), command line `codescout box recon lessons`.
- `<another project>/.codescout/crash.log`, epoch 1797677286: the same panic for stdout (`failed printing to stdout`). No core of it is left in `coredumpctl`, so I do not know the command.

Rust ignores SIGPIPE, so `println!`/`eprintln!` on a closed pipe returns EPIPE and panics; `panic = "abort"` in `[profile.release]` turns it into SIGABRT and a core dump (and a desktop crash popup).

Attempts on 2026-12-20 with the 21:05 release binary, none panicked (exit 0): `codescout --help | head -c 1` (clap handles EPIPE), `codescout box recon lessons | head -c 1`, `codescout box recon lessons 2>&1 | true`. The reader must be gone before a write happens, so the outcome depends on timing and on which stream the write is.

## Fix and verification

None yet. Open question: which commands print with the panicking macros, and whether the process should exit quietly on EPIPE as most CLIs do. Until then each broken pipe of such a command costs a core file.

## Re-check 2026-12-20: reproduced on demand

A verifier reproduced it deterministically with the installed codescout 0.15.0 and a pipe whose read end was closed before the spawn: `codescout box --help` and `codescout index --status` both ended with SIGABRT and `failed printing to stdout: Broken pipe (os error 32)`. The `| head -c 1` attempts of the Reproduction section are timing-dependent, which is why they exited 0. Reachable at HEAD: unguarded `println!`/`eprintln!` in `src/main.rs` (12 `println!` sites, for example :601, :618, :718), `eprintln!` at `src/cli/boxes/pending.rs:355` (the path of `box recon lessons`) and two more at `src/cli/boxes/commit.rs:960,984`, with `panic = "abort"` in `Cargo.toml`. Guarded paths already swallow BrokenPipe: `src/cli/boxes/mod.rs:1654-1700` (`let _ = write_all`), `src/cli/call.rs:1092`, `src/cli/py/out.rs:37`, `src/cli/transcripts.rs:183`. No SIGPIPE reset exists in `src`. Each repro run may leave a core file. The entry stays open: no fix commit.
