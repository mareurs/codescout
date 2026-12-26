---
kind: entry
status: in-force
title: Development commands
anchors:
- CLAUDE.md sha256:e6cc951cd4d3d397f4017611fee0e68d66b390b5f1dde71cda0711b722947dc4
- docs/conventions/gate-ordering.md sha256:5f85128dfb237e07e772712a9eb1c931488d724e3342a02279ea01f07a545bf0
- Cargo.toml sha256:e0510ff99b0d15ff975c64570a6c0831cb2df6fcc3f910be2bd96c0729a00858
created: 2026-12-21
entry_kind: memory
log:
- '2026-12-21 in-force created codescout:986e20a8-71f3-4d22-b814-26b1e187157d'
- '2026-12-21 in-force confirmed codescout:986e20a8-71f3-4d22-b814-26b1e187157d'
- '2026-12-23 in-force confirmed codescout:9bb52739-139c-415c-b94d-93334dcc2d2c'
revisit_by: 2027-03-21
status_since: 2026-12-23
---

## The pre-commit gate — `./scripts/gate.sh`

Before completing a task, run the targeted tests (`scripts/with-slot.sh cargo test …`); the full `./scripts/gate.sh` runs once per release (`docs/RELEASE.md`). CLAUDE.md § Development Commands has the commands and their order, and the order is load-bearing. How the script behaves, its options, why each Cargo command has its wide form and the linked-worktree rule: `codescout box knowledge/reference show the-pre-commit-gate-how-gate-sh-runs-and-why-the-order-of`. The evidence: `docs/conventions/gate-ordering.md`.

## codescout (main MCP server) — builds

```bash
./scripts/rb.sh              # THE release build: runs `cargo rb` only after checking HEAD contains origin
                             # (see below), marks the release and tells this session to take it, then
                             # prints which sessions still serve the replaced binary
cargo rb                     # ALIAS (.cargo/config.toml) = build --release --features server-stack
                             # OUR STACK's live-MCP release build: with server-stack on, VectorBackend::resolve()
                             # defaults to Qdrant — the full hybrid retrieval path against the running
                             # llm-infra stack (.env.amd). This is what we run locally for live MCP testing.
                             # It passes no --no-default-features, so it follows `default`, which no longer
                             # holds `local-embed` (left 2026-11-08; add `--features local-embed` for it).
cargo build --release        # sqlite-vec lite, no Qdrant — the daemon-free default repo
                             # cloners get; NOT what we run locally. Used as the crates.io publish-verification build.

# A Claude Code session with a launcher takes the release by itself; without one, type /mcp once.
# Only rb.sh marks the release: after `cargo rb`, or after you copied a build from a linked worktree
# over the installed one, run `./scripts/rb.sh --mark`. `cargo rb` and `cargo build --release` emit
# the same target/release/codescout, and the symlink follows it: ~/.cargo/bin/codescout →
# target/release/codescout

# Edit eval harness (ignored by default; the test target is `e2e_tests`, there is no `e2e` target):
cargo test --test e2e_tests -- edit_eval_harness --ignored
```

`scripts/rb.sh` exists because a cargo alias cannot run a precondition. It `git fetch`es
`origin/<branch>` first and refuses (exit 1) when HEAD is behind it — a stale `origin/*` ref
would read as "not behind" — and refuses (exit 2) when the fetch itself fails.
`CODESCOUT_RB_ACK=behind ./scripts/rb.sh` builds anyway as a recorded decision. It never pulls for
you (shared checkout). When the working tree holds uncommitted Rust or manifest changes, yours or
a peer's, it WARNS and builds anyway, because `cargo rb` builds the working tree. After any rebuild
you rely on, ask the binary what it does rather than trusting mtime or exit status. `gate.sh` deliberately leaves the release profile on the shared `target/`, because
the `~/.cargo/bin/codescout` symlink points at it.

**Probing which binary actually serves you — `which codescout` is not the test.**
`~/.cargo/bin` is not on PATH in a non-login shell here, so `which codescout` returns
nothing while the symlink is present and correct (verified 2026-08-31: the symlink resolves
to `target/release/codescout`). An empty `which` therefore says nothing about whether the
binary exists or is fresh. Ask the running server instead:
`workspace(action="status")` reports `server.git_sha`, `server.git_dirty` and
`server.exe_deleted` — the copy that is answering you, which is the only one that matters
after a rebuild. A long-lived MCP session outlives any number of rebuilds; `mtime` on the
file answers a different question.

## codescout-embed

```bash
cargo test                   # unit tests (chunker, smoke) — no I/O required
cargo test -- --ignored      # integration tests (require Ollama or model download)
```

Note the member lists **84** tests with `remote-embed` (83 in the lib plus the one in
`tests/ollama_probe_installs_its_own_crypto_provider.rs`; 80 executing, 4 `ollama_*` are
`#[ignore]`d) and **36** without (`cargo test -p codescout-embed --no-default-features --
--list`, measured 2026-10-19, re-measured 2026-12-17 with `--list`: 84 listed lines with `--features remote-embed`, 36 without; the `#[ignore]` split was not re-counted) — which is why the gate's `--workspace` matters: bare
`cargo test` from the root builds none of them.

## edit-eval-rust (fixture)

```bash
cargo check                                          # verify fixture compiles
git restore tests/fixtures/edit-eval-rust/src        # reset mutations between eval cases
```

## nav-eval-rust (fixture)

```bash
cargo check    # verify fixture compiles
```

## java-library (fixture)

```bash
gradle build    # compile + assemble (needs JDK 21+ and a system Gradle: no wrapper is checked in; not run on 2026-12-14)
```

## kotlin-library (fixture)

```bash
gradle build    # needs a JDK, a system Gradle and the Kotlin 2.1 toolchain (no wrapper is checked in; not run on 2026-12-14)
```

## rust-library (fixture)

```bash
cargo check    # verify compilation
```

## python-library (fixture)

```bash
python -c "import library"    # verify imports (stdlib only, no build step)
```

## typescript-library (fixture)

```bash
tsc    # compile src/ → dist/ (no test runner configured)
```

## Reaffirmed

2026-12-21: Repointed moved memory-topic citations in CLAUDE.md, docs/RELEASE.md, and src/prompts/README.md to [[...]] box links; no rule or fact in this entry changed.

2026-12-23: Audited `2b196ea73` (`CLAUDE.md`, `docs/conventions/gate-ordering.md`: single default-features test lane in `gate.sh`, lean linted via clippy) and `24c33dd32` (`CLAUDE.md` F-5 Option A): commands, `rb.sh` preconditions, and workspace notes hold.
