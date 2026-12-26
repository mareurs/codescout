---
kind: entry
status: done
title: 'Review the removal of read-only activation on 2026-12-12: count write refusals, writes into unintended roots, and the 22 ignored tests'
closed: 2026-12-11
created: 2026-11-28
direction: box
entry_kind: residual
log:
- '2026-11-28 blocked created codescout:74b857c4-d809-420d-b1d1-0a30928138a6'
- '2026-12-11 blocked -> done codescout:22d18c64-6c1b-4f9f-89ef-29efcb9a43bd'
source: docs/usage-reports/2026-11-28-usage-analysis.md
status_since: 2026-12-11
---

Commit `bf8c92f64` on branch `fix/no-read-only-20261128` (not yet on `experiments`; the SHA changes if rebased, so cite it by patch-id too) makes `AgentInner::resolve_read_only` (`src/agent/mod.rs`) return `false` for every root and every request. Operator decision 2026-11-28, temporary: "revisit in 2 weeks to see whether it broke anything".

**Why.** `write_blocked_read_only` refused 127 writes in 28 sessions over 2026-11-09 .. 2026-11-28, none with a `workspace=` pin: 68 with the main checkout active (61 explicit `read_only=true` activations from 32 sessions), 59 with a worktree active (the foreign-root default). 42 of the 127 fell on 11-26 or later. The ruling [[2026-11-26-bl-46-decision-2-the-write-root-split:BL-46]] (2026-09-14) keeps refusing an unpinned write under a read-only activation; this change does not overturn it, it makes the state unreachable.

**Day 0 found (2026-11-28):** `target/release/codescout` was built at 11:32:13 (+0200), after the merge (patch-id commit `99651c3fb`, now on `experiments` at `5ba962285`). Checked by behaviour at home only: `workspace(activate, read_only=true)` answered `read_only: false`. A session that started before 11:32 or has not run `/mcp` since still runs the old code. Count rows from 2026-11-28 11:32 on. The first sentence's `bf8c92f64` was the pre-rebase SHA.

**Clock.** Day 0 is the first release binary that holds the commit (after `./scripts/rb.sh` and `/mcp`). `revisit_by` 2026-12-12 is 14 days from the decision. If day 0 is later than 2026-11-28, move `revisit_by` to day 0 + 14.

**What to measure, after day 0**
- `write_blocked_read_only` rows: expect 0. A row means a session on the old binary.
- Writes that landed in a root the agent did not mean: a foreign root that used to be read-only is now writable. Look for `edit_file`/`create_file`/`edit_code` rows after a `workspace` activation of a path other than the session's home, and for `git status` changes in repositories that are not the session's own. The probe `scripts/friction-probe.py` does not count this; say so in the measurement.
- Peers: the `peer` tool and `codescout peer-serve` keep their own read-only flag and are untouched.

**What it cannot see.** A model that no longer receives a refusal does not report the write it would have regretted. Native `Edit`/`Write` calls are not recorded.

**What closes it.** Either (a) delete the dead code (the `read_only` field, `WriteBlockCause::ActivatedReadOnly`, the pin-consent path, the 22 `#[ignore = "read-only activation is off …"]` tests: `grep -rn "read-only activation is off" src`), or (b) restore the rule: return `read_only.unwrap_or(!is_home)` in `resolve_read_only`, remove the ignores, and add a note to the agent guidance. Decide, file the measurement, close this entry.

**Measurement read 2026-12-09 20:00 UTC (11.5 days after day 0 of 2026-11-28 09:32 UTC; `.codescout/usage.db` of this checkout; the operator asked for a proposal, no decision is taken here):**
- Write refusals, all repositories (read of 2026-12-10, a throwaway script, not committed (per file: count `err_family='write_blocked_read_only'` before and after day 0, split by whether `codescout_sha` holds `5ba962285` through `git merge-base --is-ancestor`; sum write-tool rows by `project_root`), over every `.codescout/usage.db` under `~/work` and `~/.codex`: 85 files, 15 with data, 9 with an older schema that lacks `err_family`, which the script skips): rows with `err_family = write_blocked_read_only` before day 0: 178 (123 in this checkout, 17 in claude-plugins, 20 in report-poc, 10 in extended-crawler, 5 in ie-pal-engine, 2 in edproj-backend, 1 in researcher); after day 0: **0**, from any binary. Every write row after day 0 (15,099) carries a `codescout_sha` that holds `5ba962285`, except 5. Correction of the first version of this paragraph (`cd67ff6f9`): its filter also matched 319 refusals of `worktree_activate_required`, a different refusal, and gave 449 before; ignore that number. Three rows of 2026-12-04 say `Read-only file system (os error 30)` from a `call:box` run: a sandbox error, not this refusal.
- Writes in a root outside the database's own repository (`edit_file`, `create_file`, `edit_code`, outcome not `error`, new binary): the roots are named like sibling worktrees or scratch directories of the same project (`claude-plugins.worktrees/*`, `wt-companion-mod`, `codescout-wt/e8-*`, `consumer-*`, `~/.codex/worktrees/*/<repo>`, `/tmp/codescout-*`, one session scratchpad in report-poc: 8 writes). I confirmed with `git worktree list` only some of them (`claude-plugins.worktrees/native-delivery`, the Codex worktrees); `codescout-wt/e8-*`, the `/tmp` directories and `consumer-*` are not in a live worktree list, and I did not check what they held. I found no root that names a different repository. Limits: `project_root` is the session's active root, not the path written; the script reads only the `usage.db` files that exist and have the column; native `Edit` and `Write` are not recorded.
- Tests: 22 `read-only activation is off` ignores remain in `src`.

**Proposal for the decision of 2026-12-12 (the operator decides):** (a), delete the dead code: the `read_only` field, `WriteBlockCause::ActivatedReadOnly`, the pin-consent path and the 22 ignored tests. Reason: no refusal and no write into an unrelated root in 11.5 days. What the data cannot show: a write the model would have regretted but did not make, and native writes. Cost if wrong: (b) is one line in `resolve_read_only` plus the 22 ignores, but after (a) it is a rewrite. A cheaper step first: keep the code until day 14 (2026-12-12) and re-run the three counts above.

**Decision and execution, 2026-12-11.** The operator chose (a). A check with `references` and `call_graph` corrected its scope: the `read_only` field is not dead, because `peer-serve --read-only` sets it (`src/peer/server.rs`, `build_server_for_with_env`). So `ActiveProject.read_only` and `WriteBlockCause::ActivatedReadOnly` stay, and "delete the field" above is wrong as written. Done in `d53c6f566`: `AgentInner::resolve_read_only` and the `read_only` argument of `Agent::activate`, `activate_within_workspace` and `build_workspace` are gone; the 22 ignored tests are resolved (17 now mark the project read-only the way peer-serve does, so the gate, the pin lift and the ack replay keep their coverage; 5 deleted, among them two that call `doc` and `librarian`, which the server no longer serves). The gate was green. Option (b) now costs more than the one line above: the function and the argument must be written again.

**Done 2026-12-11 (`edb47d3ca`): items (1) and (2).** The `workspace` response has no `read_only`, the compact and text forms print no `(rw)`/`(ro)`, and the read-only switch hint, the access-mode hint and the repo-name branch are gone. The `workspace` schema no longer lists `read_only`; a call that sends it is accepted and changes nothing (`a_leftover_read_only_argument_is_accepted_and_changes_nothing`). The write refusal names `workspace(action='activate', path=…)` without `read_only=false`. A check with `references` found no reader of the response field outside this repository's tests; the companion hooks, external consumer and edproj were searched earlier and read none.

**Item (3) decided 2026-12-11: `peer-serve --read-only` need not resist re-activation; keep the second layer.** The question assumed a peer caller can re-activate. It cannot. `handle_tool_call_inner` (`src/peer/server.rs`) rejects every tool outside `PEER_EXPOSED_TOOLS` before dispatch, and that list holds only read tools (`symbols`, `symbol_at`, `references`, `call_graph`, `tree`, `grep`, `search_by_description`, `semantic_search`, `read_file`, `get_guide`): no `workspace`, no write tool. So a peer caller reaches neither a re-activation nor the gate's read-only refusal text. The allow-list is the wall; `ActiveProject.read_only` set by `build_server_for_with_env` is the second layer, as the comment on `PeerServe` says. Auto-spawned peers are read-only because the `--read-only` CLI default is `true` (`build_peer_serve_args` omits the flag).

Consequence: in production the read-only branch of `check_tool_access` (the `@ack_*` replay, the pin lift, the displaced-default notice, the refusal text) has no live caller. Only tests reach it, through `test_support::mark_default_read_only`. The operator chose to keep it as defence in depth rather than delete it.

**Revisit when:** `PEER_EXPOSED_TOOLS` gains its first write tool or `workspace`. Then the second layer becomes the wall, and it needs an end-to-end test through the peer protocol (today no test reaches it that way). If the operator instead wants the dead branch removed, that is a new stage with a full gate; `ActiveProject.read_only` would stay as an advertised value in `hello`.

## Closed

Read-only activation removed (d53c6f566, edb47d3ca). Item 3 decided 2026-12-11: the peer allow-list is the wall, re-activation is not reachable by a peer; the read-only branch of the gate stays as a second layer. Revisit when PEER_EXPOSED_TOOLS gains a write tool or workspace.
