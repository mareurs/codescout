---
kind: collection
title: local-onnx-embedding-session-log
ended: 2026-11-28
entry_kinds:
- finding
- win
exit_when: The local ONNX embedding query path is integrated and verified (2026-08-13); the stream has ended.
initial_status: open
lifetime: stream
statuses:
  fixed: terminal
  open: open
  validated: terminal
---

Findings and wins of the local ONNX embedding query path work stream (August 2026), archived.

# Session Log — Local ONNX Embedding Query Path

> Two-sided observation log for the `feat/local-onnx-query-path` work stream
> (2026-08-11): reframing PR #13 into a spec, plan, and 9-task
> subagent-driven execution. 32 commits, 15 fix rounds, 8 bug files.
> Distilled from the SDD ledger at
> `.superpowers/sdd/2026-08-11-local-onnx-embedding-query-path/progress.md`,
> which is gitignored scratch and does not survive the workspace.

**Plan:** `docs/superpowers/plans/2026-08-11-local-onnx-embedding-query-path.md`
**Spec:** `docs/superpowers/specs/2026-08-11-local-onnx-embedding-query-path-design.md`

## Resume — where this stands (2026-08-11)

> **CLOSED 2026-08-13 — merged to `experiments` at `e6484b16`.** Everything below this line
> is the historical record of an outstanding decision that has since been made. Read the
> Verification pass and Integration sections for the current state.

### Integration — 2026-08-13

Merged into `experiments` at **`e6484b16`** (50 commits + merge). Not a fast-forward:
`experiments` had diverged by 6 docs-only commits, four of which were cherry-picked copies of
this branch's own spec, plan and trackers made *before* its execution corrections landed.

Four conflicts, **all docs, zero source conflicts**. Every one resolved to the branch side
after verifying it was a strict superset rather than assuming it — for
`reconnaissance-patterns.md` the set difference against `experiments` was computed and came
back empty, so nothing was dropped. Detail in the merge commit message.

Gate on the **merged** tree (not the branch): 3704 passed / 0 failed / 49 ignored with real
ONNX weights, clippy clean on `--workspace --all-targets --features local-embed`,
`cargo fmt --check` clean. Release binary rebuilt from the merge and re-verified end to end.

`experiments` is now **51 commits ahead of `origin/experiments`, unpushed**. Promotion to
`master` is a separate decision and has not been made. PR #13
(`feat/local-onnx-embedder` → `experiments`) is still open and now superseded by content
that reached `experiments` without it — its disposition is undecided.

**The branch is complete and unmerged. One decision is outstanding: how to integrate it.**
*(historical — resolved above)*

- Branch `feat/local-onnx-query-path`, 32 commits, `b9a67d1d..cde42860`. Working tree clean.
- Upstream is `origin/feat/local-onnx-embedder` — PR #13's branch — because this branch was cut
  from that head and is a descendant of it. The human's pre-flight ruling was to **repoint PR #13**
  to this work rather than open a new PR, so the PR keeps its number, thread and CI history and the
  diff simply changes. No force-push is needed.
- The eventual merge target is `experiments` (what PR #13 targets).
- Full suite verified on the exact tree to be integrated:
  `CODESCOUT_SKIP_ONNX_TESTS=1 cargo test --workspace --features local-embed` → **3701 passed,
  0 failed, 49 ignored**. Bare `cargo clippy -- -D warnings` clean. The `CODESCOUT_SKIP_ONNX_TESTS=1`
  prefix is required on any machine without ONNX weights — see CONTRIBUTING.md § Local Embedding.
- Final whole-branch review verdict: **merge as-is**. Its one Important and one Minor were folded
  in at `cde42860`; nothing is outstanding from it.

**Next action:** present the three finishing options (merge locally / push + repoint PR #13 /
keep as-is) and execute the human's choice. Do not merge without asking — the integration
decision is theirs and has not been made.

**Do not re-run the work.** The SDD scratch directory
(`.superpowers/sdd/2026-08-11-local-onnx-embedding-query-path/`) is gitignored and may be gone;
everything durable from it is in this file, in `docs/trackers/reconnaissance-patterns.md` R-73/R-74,
and in git history. Trust the ledger and `git log` over recollection.

### Verification pass — 2026-08-13

The earlier "3701 passed" figure was obtained with `CODESCOUT_SKIP_ONNX_TESTS=1`, and that
skip is an early `return` **inside** the test body rather than `#[ignore]` — so the two ONNX
tests passed without ever loading a model, and the totals were identical either way. Closed:

- **Real ONNX suite**, `CODESCOUT_TEST_ONNX_DIR` pointed at this host's AllMiniLM snapshot,
  no skip flag: **3704 passed, 0 failed, 49 ignored**. Falsified by pointing at a bogus
  weights dir — the tests **fail**, so they are genuinely bound to the model.
- **Clippy** `--workspace --all-targets --features local-embed`: clean. The earlier bare
  `cargo clippy` resolves to the root package under default features and lints neither
  `codescout-embed` nor any local-embed code.
- **`--features local-embed,retrieval-e2e`** compiles — [[knowledge-log-local-onnx-embedding-session-log:F-5]] stays fixed.
- **All four `--no-default-features` combos** build, including the network-free
  `local-embed`-only shape.
- **End-to-end on the release binary:** `resolve_weights_dir` descends into the lone
  snapshot, the `vec0` table is created `FLOAT[384]`, 5 chunks index in 38 ms with
  `backend=sqlite-vec` / `sparse=SKIPPED` and no network, and `semantic_search` over MCP
  stdio ranks `distance()` first for "distance between two points on a plane" with the auth
  functions last — so the vectors are semantically meaningful, not zeros or noise.

**One defect found and fixed** (`38e0980b`): a configured url silently discarded a
`local-dir:` model, inverting the offline guarantee. See [[knowledge-log-local-onnx-embedding-session-log:F-7]], [[knowledge-log-local-onnx-embedding-session-log:F-8]], [[knowledge-log-local-onnx-embedding-session-log:W-5]] above and
`docs/issues/2026-08-13-url-silently-overrides-local-dir-model.md`. `cargo rb` was also
widened to include `local-embed`, since that alias **is** the live-MCP build and a routine
rebuild otherwise strips the capability from a running setup.

**Still open, filed not fixed:**
`docs/issues/2026-08-13-tests-leak-sqlite-vec-dbs-into-real-home.md` — every
`cargo test --lib` run leaks 144 sqlite-vec databases into `~/.codescout/embeddings/`;
69,429 files / 23 GB accumulated on this host. Unrelated to this branch (timestamps run back
to June) and deliberately not fixed here.
