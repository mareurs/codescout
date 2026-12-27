---
kind: entry
status: in-force
title: Development commands
anchors:
- CLAUDE.md#Development Commands sha256:e2fb3a457b0ee3561904dfc6ab25f4c2f5b43f30793b881bbf01ca7cf25eafad
- docs/RELEASE.md#The gate runs once per release sha256:c895f8e2b78ea6fd573769ee2fd2e82df095f0b44500c9bd4f534a50192e7222
- scripts/rb.sh sha256:8fea85aa06574ffa20431a492733d0fd45243d280299ffb431570931c8327ef5
- '.cargo/config.toml sha256:6cb5e9afd3a7d0c88f7ae1b7e010095583a1c8e852325bf59be7bf94974bb4d3'
- crates/codescout-embed/Cargo.toml sha256:81ba15c0c15a2bafba8b60b27b7763c01b98a8868b88ae812bed88b3a8d3b711
created: 2026-12-21
entry_kind: memory
log:
- '2026-12-21 in-force created codescout:986e20a8-71f3-4d22-b814-26b1e187157d'
- '2026-12-21 in-force confirmed codescout:986e20a8-71f3-4d22-b814-26b1e187157d'
- '2026-12-23 in-force confirmed codescout:9bb52739-139c-415c-b94d-93334dcc2d2c'
- '2026-12-26 in-force confirmed codescout:59df1e7e-f75a-4a41-b086-16e868a5d3b5'
- '2026-12-26 in-force confirmed codescout:097928bc-cddd-4b86-94ea-4b1edcde9ae7'
- '2026-12-27 in-force confirmed codescout:59df1e7e-f75a-4a41-b086-16e868a5d3b5'
- '2026-12-27 in-force confirmed codescout:a703132e-7c6c-4bb0-a792-a09ab1016d6e'
revisit_by: 2027-03-21
status_since: 2026-12-27
---

## The pre-commit gate — `./scripts/gate.sh`

Before completing a task, run the targeted tests (`scripts/with-slot.sh cargo test …`); the full `./scripts/gate.sh` runs once per release (`docs/RELEASE.md`). A docs-only change runs just the tests that name the file (`git grep -l <file> -- src tests`). CLAUDE.md § Development Commands has the commands and their order, and the order is load-bearing. In a linked worktree `gate.sh` exits 2 on a branch's own work (`CODESCOUT_GATE_BRANCH=1` runs it anyway). How the script behaves, its options, why each Cargo command has its wide form and the linked-worktree rule: `codescout box knowledge/reference show the-pre-commit-gate-how-gate-sh-runs-and-why-the-order-of`. The evidence: `docs/conventions/gate-ordering.md`.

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
a peer's, it WARNS and builds anyway, because `cargo rb` builds the working tree. It also warns when Rust
changed since the last green gate on this machine. After a green build it checks the texts of the sibling
`claude-plugins` checkout against the new binary (`scripts/check-codescout-surface.py` there) and only prints. After any rebuild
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
cargo test                   # no feature on: chunker, ceiling, smoke
cargo test --features remote-embed                # + the HTTP client, against in-process servers
cargo test --features remote-embed -- --ignored   # the 4 `ollama_*` tests; need a running Ollama
```

The member lists **84** tests with `remote-embed` and **36** without (`--list`, 2026-12-17; no commit
touched the crate since, checked 2026-12-26) — which is why the gate's `--workspace` matters: bare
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

2026-12-26: Checked against 8b8bec805. Changed: the crate's test commands, what `rb.sh` checks, the linked-worktree refusal of `gate.sh`. Anchored at `scripts/rb.sh`, whose changes no anchor saw.

2026-12-26: Checked for the release launcher: `rb.sh` marks the release and tells the session's launcher, `rb.sh --mark` only marks, and CLAUDE.md now says `/mcp` only without a launcher. The builds section already says all three. Nothing else changed.

2026-12-27: CLAUDE.md § Development Commands now states the same rule as this memory: targeted tests per task, the full gate once per release (d900a010d).
