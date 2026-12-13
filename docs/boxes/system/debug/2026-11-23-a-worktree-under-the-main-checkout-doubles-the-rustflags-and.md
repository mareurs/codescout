---
kind: entry
status: current
title: A worktree under the main checkout doubles the rustflags and changes every artifact hash
blind_spot: Shows the cause for serde on one commit. It does not measure what share of a full gate this costs.
created: 2026-11-23
entry_kind: pitfall
log:
- '2026-11-23 current created codescout:8ad21061-c9f3-4a3a-8d6a-8f7d4017da16'
needs: a worktree under <repo>/.worktrees; a fresh target dir; about 10 s
question: Why do two builds of the same manifests share no artifact hash, registry crates included?
run: the fenced block in the body
status_since: 2026-11-23
verified_at: 2026-11-23, commit ad1126471, experiments E14, E14b, E14c on ripper
---

Wrong form: take "same manifests, same rustc" to mean "same artifact hashes". Two E7 runs of the same six build commands shared 0 of 1247 hashes, registry crates included, and the first reading was "the checkout path is in the hash".

Right form: Cargo joins the `rustflags` arrays of every `.cargo/config.toml` it meets on the way up from the working directory. A worktree at `<repo>/.worktrees/x` meets its own copy and the main checkout's copy, so `-C link-arg=-fuse-ld=mold` is on the rustc line twice. The rustflags enter the hash of every unit, so every hash changes. The constant path of `scripts/in-canon-ns.sh` (`~/.cache/codescout-gate-canon/src`) has no config above it, so the flag is there once, and its hashes equal those of a build in the main checkout.

What showed it: `.fingerprint/serde-*/lib-serde.json` in the two slots differed only in `deps`, `local` and `rustflags` (two copies against one). Then one variable at a time, `cargo check -p serde -v`, no sccache:
- E14: target dir, a checkout outside the repo, and the wrapper, from the main checkout: the same 4 artifact names in every variant.
- E14b: the gate's `CARGO_INCREMENTAL=0` and `CARGO_PROFILE_DEV_DEBUG=line-tables-only`, and sccache on: the same names again.
- E14c: one worktree under the repo: plain, 2 mold flags and 1 of 4 names shared with the main checkout; through the wrapper, 1 flag and 4 of 4.

What it costs: a build in the main checkout and a build in a nested worktree never share an artifact, and neither do their sccache keys. A slot that is leased by both keeps both sets.

```bash
# in a worktree under the repo, then in the main checkout; 2 against 1 is the finding
CARGO_TARGET_DIR=$(mktemp -d) cargo check -p serde -v 2>&1 | grep -m1 -e '--crate-name serde ' | grep -o 'link-arg=-fuse-ld=mold' | wc -l
```
