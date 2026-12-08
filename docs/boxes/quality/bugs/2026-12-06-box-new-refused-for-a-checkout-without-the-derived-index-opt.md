---
kind: entry
status: fixed
title: box new refused for a checkout without the derived-index opt-in still leaves .codescout/write.lock and write.lock.holder
closed: 2026-12-08
created: 2026-12-06
entry_kind: bug
log:
- '2026-12-06 open created codescout:e3a26c2d-0ae0-44fb-8117-42e084102d9f'
- '2026-12-07 open -> done codescout:932ac8e9-8d09-4045-a04b-882f544e2e6a'
- '2026-12-08 done -> fixed codescout:75ee41c9-b84a-45d5-a2bd-58ade40328ea'
severity: low
status_since: 2026-12-08
---

**Symptom (reproduced 2026-12-06, installed binary at 7e1c0a3f0+):** in a fresh git repository with one empty commit and no `.gitignore`, `codescout box new --project <repo> <template dir> probe/recon --title Probe` prints `NOT DONE — this checkout has not opted in to the derived index, ...` and exits 2. Afterwards `.codescout/` exists and holds two empty files, `write.lock` and `write.lock.holder`; `git status` shows both untracked. `codescout box help` says "Exit 2: refused, nothing written". Reported by session overseer-bb, which met it while probing `box new` in a scratch repository.

**Repro:** `R=$(mktemp -d /dev/shm/x.XXXX); git -C $R init -q; git -C $R -c user.email=t@t -c user.name=t commit -q --allow-empty -m init; codescout box new --project $R <codescout-companion>/skills/reconnaissance/recon-box probe/recon --title Probe; git -C $R status --short --untracked-files=all`

**Cause:** `src/cli/call.rs::run_tool` called `write_lock::take` before `inner.call(ctx, input)` for every `doc` write. On an un-opted-in checkout, `write_lock::take` created `.codescout/`, `.codescout/write.lock`, and `.codescout/write.lock.holder` before `create` ran `derived_checkout_for_write(ctx)` and refused with exit 2.

**Related:** [[2026-11-21-a-make-in-a-fresh-repository-leaves-codescout-write-lock-and]] (done) covered a SUCCESSFUL make, fixed by the activation writing the ignore lines. Here the call is refused before any activation wrote them, so the files land untracked.

**Fix (2026-12-07):** `src/cli/call.rs::run_tool` now runs `derived_checkout_for_write(ctx)?` before `write_lock::take` for `doc` writes without a `repo` argument (preserving E7c-1 R8 when `repo` is set). Added regression test `cli::boxes::new::tests::box_new_refused_without_opt_in_leaves_no_write_lock` verifying exit 2, opt-in refusal text, and no `.codescout/` directory created. Verified with `cargo test --lib -- cli::call:: cli::boxes::new:: link_scan::derived_report_tests:: create_derived_tests::` (`139 passed; 0 failed`) and `cargo clippy` (default + `--no-default-features`).

## Closed

Verified 2026-12-08: the fix commit is in HEAD and its regression tests pass (scripts/with-slot.sh cargo test --lib: 67 passed, 0 failed).
