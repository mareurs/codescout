---
kind: entry
status: fixed
title: A CLI command that prints to a closed pipe panics on the write (Broken pipe) and, with panic=abort, dumps core
anchors:
- src/main.rs sha256:bf2652e962225281dacf40522bc4b9069ef32c85cb7cf9e01fac951bbea6422e
closed: 2026-12-21
created: 2026-12-20
entry_kind: bug
log:
- '2026-12-20 open created codescout:efe9e4c6-e149-4841-bca8-37df01d29fd8'
- '2026-12-20 open -> landed codescout:efe9e4c6-e149-4841-bca8-37df01d29fd8'
- '2026-12-21 edited:unverified codescout:986e20a8-71f3-4d22-b814-26b1e187157d'
- '2026-12-21 landed -> fixed codescout:986e20a8-71f3-4d22-b814-26b1e187157d'
severity: low
status_since: 2026-12-21
unverified: 'CLEARED: live-verified on installed release binary (ea381c757); both codescout box --help and codescout index --status on a pre-closed pipe exit -13 (SIGPIPE) with no panic and no core.'
---

## Reproduction

NOT reproduced on demand. Two `crash.log` lines record the panic:

- `/home/marius/work/claude/codescout/.codescout/crash.log`, epoch 1797719718: `panicked at library/std/src/io/stdio.rs:1168:9: failed printing to stderr: Broken pipe (os error 32)`. It matches the `SIGABRT` core of pid 3508778 (2026-12-20 00:35), command line `codescout box recon lessons`.
- `<another project>/.codescout/crash.log`, epoch 1797677286: the same panic for stdout (`failed printing to stdout`). No core of it is left in `coredumpctl`, so I do not know the command.

Rust ignores SIGPIPE, so `println!`/`eprintln!` on a closed pipe returns EPIPE and panics; `panic = "abort"` in `[profile.release]` turns it into SIGABRT and a core dump (and a desktop crash popup).

Attempts on 2026-12-20 with the 21:05 release binary, none panicked (exit 0): `codescout --help | head -c 1` (clap handles EPIPE), `codescout box recon lessons | head -c 1`, `codescout box recon lessons 2>&1 | true`. The reader must be gone before a write happens, so the outcome depends on timing and on which stream the write is.

## Fix and verification

Fixed in 80edb4e8f (merged as ea381c757, not gated, in no release): SIGPIPE restored to SIG_DFL for print-and-exit subcommands, so the process ends of SIGPIPE (141), with no panic and no core. Reproduced by the author on 2026-12-21 00:17 EET with the 21:05 release binary, independently of the re-check below: a pipe whose read end is closed BEFORE the spawn (python: os.pipe(), os.close(r), subprocess.run(..., stdout=w), core limit 0) makes `codescout box --help` exit -6 (SIGABRT). The instrumented hook wrote to crash.log: `thread=main shutdown_started=false`, `failed printing to stdout: Broken pipe (os error 32)` and a backtrace through `std::io::stdio::_print`, `codescout::run_main::{closure#0}`, `codescout::main`. That is why `| head -c 1` and `| true` exit 0: both ends start together.

None yet. Open question: which commands print with the panicking macros, and whether the process should exit quietly on EPIPE as most CLIs do. Until then each broken pipe of such a command costs a core file.

## Re-check 2026-12-20: reproduced on demand

A verifier reproduced it deterministically with the installed codescout 0.15.0 and a pipe whose read end was closed before the spawn: `codescout box --help` and `codescout index --status` both ended with SIGABRT and `failed printing to stdout: Broken pipe (os error 32)`. The `| head -c 1` attempts of the Reproduction section are timing-dependent, which is why they exited 0. Reachable at HEAD: unguarded `println!`/`eprintln!` in `src/main.rs` (12 `println!` sites, for example :601, :618, :718), `eprintln!` at `src/cli/boxes/pending.rs:355` (the path of `box recon lessons`) and two more at `src/cli/boxes/commit.rs:960,984`, with `panic = "abort"` in `Cargo.toml`. Guarded paths already swallow BrokenPipe: `src/cli/boxes/mod.rs:1654-1700` (`let _ = write_all`), `src/cli/call.rs:1092`, `src/cli/py/out.rs:37`, `src/cli/transcripts.rs:183`. No SIGPIPE reset exists in `src`. Each repro run may leave a core file. The entry stays open: no fix commit.

## Fix provenance

- **SHA:** `80edb4e8f9c55e399288148afde3efa59c684f1a` (`feat/triage-2-cleanup`)
- **patch-id:** `46f86f9283d5e7bb4b387cd7f8f953f4d1218a51`

## Closed

Live-verified on the installed release binary containing ea381c757 (80edb4e8f): both `codescout box --help` and `codescout index --status` with a pre-closed stdout pipe (RLIMIT_CORE=0) exited -13 (SIGPIPE), with no panic and no core (the only stderr output on `index --status` was the deprecated CODESCOUT_EMBED_MODEL warning).
