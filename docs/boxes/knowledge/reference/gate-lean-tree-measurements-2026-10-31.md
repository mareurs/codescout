---
kind: entry
status: dropped
title: Gate lean-tree measurements (2026-10-31)
anchors:
- src/operator_rules/corpus.rs sha256:214eb450c02f46052281480c8d3188cf1feca33d8ecb1a327853ff340afd6eb9
- docs/trackers/operator-rules.md sha256:6f639f7b869ae5c259c2b8fde63c121f38a006f4211f388f4f0c4e062bca4518
- src/server.rs sha256:ff1af7a0ef7cb6509e9e9e8d42b173e23935e76a61c89ec45f151a780abe1a5e
- docs/PROGRESSIVE_DISCOVERABILITY.md sha256:3bb2521e9e18f622d510b0f98cccaca536326332041c9912837922f044b830e3
- src/lsp/watch_fanout.rs sha256:7d48170ac5d1de67197fc2143e3d5c21d9ab3ba6b15c5c5781441c1f0123c589
- docs/superpowers/specs/2026-10-31-gate-ram-tier-design.md sha256:88746b5e10081cef63b19a9799d42efee357b6225d1478b9b678a1de8cde4850
closed: 2026-12-14
created: 2026-12-13
entry_kind: reference
log:
- '2026-12-13 in-force created codescout:fe51138d-4a63-442e-ae09-6ae7f64fed8d'
- '2026-12-13 in-force confirmed codescout:fe51138d-4a63-442e-ae09-6ae7f64fed8d'
- '2026-12-14 in-force -> dropped codescout:fe51138d-4a63-442e-ae09-6ae7f64fed8d'
status_since: 2026-12-14
---

**Moved from the topic `research/gate-lean-tree-20261031` on 2026-12-14.**

Question: can the gate run from a lean tree (only the files it needs) instead of a full checkout? Operator's aim (2026-10-31): ISOLATION from other sessions' unfinished files, not RAM or time.

## Measured (HEAD 585a4a138, this machine, btrfs home + tmpfs /tmp)
- Tracked tree: 131.9 MiB in 4857 files. docs 72.5 (evals 38.8, issues 12.9, superpowers 8.8, trackers 8.4), .codescout 36.5 (audit 25.9, measurements 10.1), src 17.3, tests 3.3, scripts 1.6, crates 0.2.
- Full worktree checkout (`git worktree add --detach`): 0.39 s on tmpfs, 1.29 s on btrfs, 143 MiB. The "~87 s + 2.8 G" in scripts/mutation-probe.sh's comment is NOT the checkout (it is the cold build after it).
- The build itself includes two docs: src/operator_rules/corpus.rs:16 (docs/trackers/operator-rules.md) and src/server.rs:2972 (`include_str!` of docs/PROGRESSIVE_DISCOVERABILITY.md). About 50 files use CARGO_MANIFEST_DIR.
- Files the gate OPENS (python light lane + fmt-mine --check + `cargo test --workspace --no-fail-fast`, lib + 47 integration binaries + doc tests, default features, valid instrument): 62.2 MiB in 3043 files. NEVER opened: 69.8 MiB in 1804 files, of which 66.7 MiB is three directories: docs/evals/data/2026-09-24-rule-tell (30.7 MiB, 1504 files), .codescout/audit (25.9 MiB, 4 files), .codescout/measurements (10.1 MiB, 19 files).
- Docs and trackers ARE read: all of docs/issues (12.9 MiB, 1272 files), docs/trackers (8.4), docs/superpowers (8.8), docs/research, plans, manual, conventions, adrs, plus scripts/ and .github/workflows. Only the bulk DATA is unread. About 77 files of docs/evals (6.2 MiB) are read, so docs/evals cannot be dropped wholesale.
- Limits: the no-default-features lane's tests, the 15 ignored tests, feature-gated e2e tests, CI-only python heavy lane were not traced. "Unread" is an upper bound for what could be dropped, not proof it is safe: validate by running the gate in a tree without those files.
- A lean tree would save under 70 MiB and about 1 s. It is not a RAM or time lever (the RAM tier holds target/, about 10 GiB per slot).

## Instrument pitfall (cost one wrong table)
An atime trace (zero every atime, run, list files whose atime moved) is BROKEN by git: `touch -a` changes ctime, git then re-hashes every file whose ctime changed on the next `git status`, and that read moves every atime. Measured: after the reset, ONE `git status` moved 4851 of 4852 files. Fix without touching the shared repo config: run the traced processes with `GIT_CONFIG_COUNT=1 GIT_CONFIG_KEY_0=core.trustctime GIT_CONFIG_VALUE_0=false`, run `git update-index --refresh`, then re-zero. Control after the fix: one `git status` moves 11 files (the .gitignore files and the .git pointer). Always run that control; a trace that says "everything was read" is the signal to test the instrument. Also: a red test stops cargo at that binary, so use `--no-fail-fast` or the trace is a lower bound.

## Finding found on the way
`experiments` was red on the default lane: tests/result_caps.rs every_cap_constant_is_classified, because a peer's commit eee623216 added src/lsp/watch_fanout.rs FANOUT_MAX_ENTRIES with no `cap-class:` annotation. Bug 6fda4eca9da69652. Isolation by snapshot (HEAD plus my paths) removes peers' UNCOMMITTED files but cannot remove a bad peer COMMIT.

## Design pointer
Isolation = a separate feature from the RAM tier (spec docs/superpowers/specs/2026-10-31-gate-ram-tier-design.md). Natural shape: full checkout of HEAD (0.4-1.3 s) + the session's own paths carried in, the way scripts/mutation-probe.sh carries the working tree (patch for tracked edits, copy for untracked), then lease a slot. Needs its own brainstorm and spec; open question: how the gate decides which files are "mine" (explicit paths, session provenance, or git index).

## Closed

Archived 2026-12-14 at the operator's word. The question (can the gate run from a lean tree) was answered: it saves under 70 MiB and about 1 s, so it is not a RAM or time lever. The aim, isolation from other sessions' files, is met another way: scripts/gate.sh leases a slot of the pool (scripts/slot-pool.sh). One lesson may last and was not looked for elsewhere: an atime trace is broken by git, because touch -a changes ctime and git then re-reads every file.
