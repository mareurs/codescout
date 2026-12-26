---
kind: entry
status: done
title: Post-overview stabilization, bootstrap alignment and hygiene (6-track plan)
closed: 2026-12-24
created: 2026-12-23
entry_kind: stream
log:
- '2026-12-23 open created codescout:9bb52739-139c-415c-b94d-93334dcc2d2c'
- '2026-12-24 open -> done codescout:9bb52739-139c-415c-b94d-93334dcc2d2c'
status_since: 2026-12-24
---

## Now

**All 6 tracks (Tracks 1–6) and local binary/companion releases completed (2026-12-24); stream closed `done`.**

- **Track 5 (done, 2026-12-24, operator split verdict & `runtime/carbon-migration` ended):**
  - Audited live telemetry and box logs in the external Gate 2 consumer repository (`G2-use: PASS`, `57 >= 20` distinct sessions since `2026-12-02` across `34` collections / `1,165` entries, satisfying the *"real use outside codescout"* revisit trigger of [[2026-12-08-the-box-boundary-is-the-versioned-json-contract-not-a-crate]]; `G2-S2: FAIL / SUPERSEDED` by [[2026-12-21-s2-experiment-anchored-box-entries-arrive-at-the-edit]] after the 2026-12-19 restore rolled `.codescout/` back to ~`2026-07-29`, with historical Dec 9 sensitivity `16/22 = 72.7%` and post-restore live `(a) = 0/0` / S1–S5 `<= 66.7%`, `(b)` pass at `1,149 B` delivered / `361 B` all pairs).
  - Filed newly discovered MCP `.worktrees/<wt>/<path>` anchor-matching blind spot (`0/328` deliveries in `Tool::call_content` vs working `codescout box at`) as [[2026-12-24-mcp-tool-call-content-fails-to-match-anchored-box-entries]] (`e24acbd65`).
  - Recorded the operator split verdict on [[2026-12-07-gate-2-on-report-poc-the-rule-is-fixed-before-its-data-is-read]] and [[2026-12-08-validation-backlog-stage-4b-hard-task-eval-non-codescout-box]], closed the sole remaining `runtime/carbon-migration` entry `done`, and ran `codescout box runtime/carbon-migration end` (`ended: 2026-12-24`, `check`: `0` findings).
- **Track 6 (done, 2026-12-24, private off-machine backup):**
  - Audited `origin` (public, `8,077` commits behind `experiments`) and ran `python3 scripts/pre-commit-private-tokens.py --all`, which detected pre-existing private-token hits in `docs/boxes/runtime/residuals/` — ruling out a direct push to public `origin` without history sanitization; confirmed `scripts/hold-publish.sh list` was empty (`0` active holds).
  - With explicit operator authorization, created a **private** off-machine GitHub backup repository (`backup` remote, verified `isPrivate: true` / `visibility: PRIVATE`) and pushed the authorized prefix by explicit SHA refspec (`9eff7b723c086511d8b88c92e300d4b3799abaf2:refs/heads/experiments`), leaving public `origin/experiments` untouched (`034e4783f`) and excluding commits landed after the authorization window; verified `git ls-remote --heads backup` == `9eff7b723c086511d8b88c92e300d4b3799abaf2`.
- **Track 4 (done, 2026-12-24, Variant A explicit labeling):**
  - Added scoped CLI door `--client <name>` (`lift_door_client` before `<key>`/`<script>` so box script verbs and declared `client` fields are never stolen) and 5-tier `client_name` attribution (`--client <name>` > `CODESCOUT_CLIENT` > `CODESCOUT_CALLER` as `door:<caller>`, disambiguated from `HARNESS_DOOR_CLIENTS` > unambiguous native harness `door:agy` / `door:claude-code` / `door:codex` > `"door"` fallback, propagating `--client` to nested Python/door subprocesses, recording Codex `cc_session_id` across `box`/`call`/`doc`/`py`, and capturing `--json` box notes in `output_json.notes`) across `codescout box`, `codescout call`, `codescout doc`, and `codescout py` (`6d6b06ddd98735c7c5f485cc70f1ad7e8eb6ceb6`, patch-id `28e2b41beefff82d9cb9f67de70aace3f02725e4`; review/fix follow-up `2a61c4af861d87ded22a89141ebf930b7b857bd7`); reaffirmed `memories/core/project-overview` (`9d46dcb25`, `f830ae0a9c154cba3f3666516cddcb27b44fc55d`, `0` suspect anchors).
  - Extended `scripts/friction-probe.py` (`--rows door`) with `--client`, `--exclude-client`, `--agents-only` (explicit `AGENT_DOOR_CLIENTS` allowlist applied before `mark_nested`), `door_clients` (honoring `--exclude-session` and `--since`), and `verify_door_session_key` (live 7-day `.codescout/usage.db` check: `4,095/6,092` = `67.2%` root-session agreement on sole enclosing MCP `run_command` parents, matching the ~31% MCP startup-frozen `cc_session_id` drift); closed [[2026-11-23-door-rows-have-no-client-label-and-the-session-key-of-a-door]] `done` (`bcd44a8f2`).
  - Added `scripts/measure_box_refusals.py` + `tests/test_measure_box_refusals.py` (`6d6b06ddd`, hardened in `2a61c4af8`) for the Dec 26 `FR-19` (`--since '2026-12-19 08:48:41'` UTC) and Dec 27 `default_kind` (`--since '2026-12-20 20:26:00'` UTC) re-measurements filtering interactive agent sessions via the explicit `AGENT_DOOR_CLIENTS` allowlist (`cc_session_id` non-empty, no `input_json.caller`, `client_name` in `{NULL, 'door', 'door:claude-code', 'door:codex', 'door:agy'}`, excluding live-probe rows, separating real grammar repair notes from informational `find`/`edit` notes, and detecting `"kind"` in `>1,000`-char truncated inline JSON `add` args), aligned `docs/boxes/scripts/measure.py` `no collection` refusal filtering to the same allowlist, and updated `FR-19` / `default_kind` entries (`0a9004683`, UTC cutovers corrected in `2a61c4af8`).
  - Tagged the external box-contract consumer's direct `codescout` CLI subprocesses with `CODESCOUT_CLIENT` (without setting it on spawned agent sessions) and updated its journal `callerOf` rule to the same `AGENT_DOOR_CLIENTS` allowlist (`89f0dd28`; `tsc --noEmit` + `173/173` `usage*` tests green; live external daemon confirmed writing its `client_name` in `.codescout/usage.db`).
  - Verified full `./scripts/gate.sh` green on `experiments` @ `0a9004683f3b394ba39cf557df80470bbea34bb0` (`TOTAL=1236s PYTHON=329s FMT=18s CLIPPY=437s DEFAULT=781s`, `15,060/15,060` nextest + doctests + `3,515` Python light tests passed); on review follow-up `2a61c4af8` verified targeted Rust/Python suites, `fmt-mine --check`, both `clippy` lanes, `cargo check --release --features server-stack`, and host Python suites, then rebuilt `~/.cargo/bin/codescout` via `./scripts/rb.sh` (`git_sha: 99589bf36`, `git_dirty: false`).
- **Local releases (done, 2026-12-24, no remote push):**
  - Rebuilt `~/.cargo/bin/codescout` (`target/release/codescout`, `--features server-stack`) via `./scripts/rb.sh` on `experiments` @ `4a665f50f`, `0a9004683`, and after the Track 4 review follow-up @ `99589bf36` (`codescout version` -> `git_sha: 99589bf36`, `git_dirty: false`).
  - Released `codescout-companion` **`1.27.9`** locally (`NO_PUSH=1` equivalent: clean-worktree `CS_TEST_ALL=1 ./tests/run-all.sh` + `buddy` pytest `613/613` + `bump-version.sh`, fast-forwarded onto `claude-plugins` `main` as `claude-plugins:c6d8b71c2647caebc74af45b6554d6158abe7416` / patch-id `36f84486474dbcc454b8089bbb91dff08f0bd028`, then `sync-profiles.sh` across all 6 Claude Code profiles + Codex cache/20 trusted hooks; `check-profile-parity.sh codescout-companion` green; peer unstaged edits untouched).
- **Track 3 (done, 2026-12-24):**
  - Ran `codescout box runtime/runtime measure` -> filed [[2026-12-24-runtime-experiment-numbers-2026-12-24-30-days]] (`8b163a5bf89b0e22a89b871ca8b147e4f11d903e`, patch-id `4b650fb1e9a59d9e6088874c3b8d2e94a1ef7434`) and recorded the pre-registered 30-day review verdict on [[2026-11-22-review-of-the-runtime-box-on-2026-12-22-worked-failed-or]] (`5513e900486161a7d21490352fb1df109e43b929` / patch-id `303077a0c5b9c22c248659687338c965e75e87d2`, review math refined in `cf468b559db4aae4cfc74686fc0a527cb4d80b76` / patch-id `6ae83be1044f02ffef464c33149d0344a8668f40`): **Extend by 30 days once, with a named change** (`status: blocked`, `revisit_by: 2027-01-23`; named change: weekly `>30d` stale-triage/promotion sweep alongside `measure` + explicit `candidate_min: 5` grown-box or `not_a_box` disposition).
  - Closed the 5 `knowledge/horizon` entries (`cdd278c81133a2165821b751239cc9f5abd4f02a`, patch-id `7b4e303dbd27449b97e6146b7fa3b16e54069df4`): [[2026-12-20-doc-and-librarian-are-door-only-in-every-project-the-staged]] (`adopted`, keeping the decision in force), [[2026-11-18-measure-the-project-2-baseline-without-the-builder-sessions]] (`dropped`), [[2026-11-18-what-each-doc-action-costs-in-the-mcp-tool-surface-per]] (`dropped`), [[2026-11-18-where-the-advertised-versus-callable-split-of-doc-goes-and]] (`dropped`), and [[2026-12-01-semantic-search-over-claude-code-session-transcripts-one]] (`adopted`, `5cec737ab`).
  - Closed the 2 shipped `runtime/work-streams` entries (`0add821e2e92d69d2e5abaa9da3cfd5231826ddc`, patch-id `82b9d3351576126bc734707b17298665aa13d684`): [[2026-12-13-artifact-identity-redesign]] and [[2026-12-13-python-script-runner-the-boxes-and-the-ledger-refactoring]] (`done`).
  - Closed the remaining open findings/frictions (promoting [[a-fix-for-a-race-that-the-server-s-write-guard-already]] and [[a-measurement-fixture-without-a-category-cannot-show-that]] to `knowledge/reference` `in-force`) and ended both finished `knowledge-log` streams (`box-timeline-session-log`, `tracker-organization-session-log` — `4193b3f39b4e3b01478828477607906ee4fe23b3` / patch-id `ea88d2f3b0d13e23b33ee745d7dc6ea869ce72e7`, `F-12` `dropped` disposition + `knowledge/reference` symbol anchors/bodies refined in `cf468b559db4aae4cfc74686fc0a527cb4d80b76` / patch-id `6ae83be1044f02ffef464c33149d0344a8668f40`).
- **Track 2 (done):**
  - Applied operator ruling `F-5` Option A (`codescout box scratch add --kind friction`, auto-promoted to `quality/frictions`) across `CLAUDE.md` and `.codescout/system-prompt.md` (`24c33dd329339f6f386a3ff7c7425185d5e958ea`, patch-id `216a84a0727ef1fa15c8417cc8a85a614d07c9c2`) and in `codescout-companion` (`reconnaissance` `SKILL.md` + `references/tool-friction-routing.md`, `CLAUDE.md`) as `claude-plugins:0e274076bc3a17e73979d5b1e315a2071d28ce3d` (patch-id `b3b012872b458510851620b81208467ba97265fb`); closed `F-5` `done`.
  - Updated `bootstrap-read-memory-topics` and `bootstrap-reminder` (`24c33dd32`, hardened in `245178ef08bed8455420784e3690fb59e3da6346` / patch-id `c5dcdd9d6dd96d14975b07be0f4412cc9394e4f8` so `bootstrap-reminder` survives `--exclude-tool memory` and both use `codescout box memories list`) plus `codescout-companion` `session-start.mjs`, `subagent-guidance.mjs`, `agent-hooks.mjs` (`explore-inject`), and `skills/explore-project/SKILL.md` (`claude-plugins:0e274076` + `claude-plugins:19b44e2412d400b53714bbd8ca5d7bb78ec8851e` / patch-id `868da1b9b78f47211af94cc33b8d26f25074b474`) per `ADR 2026-12-21` to prefer `codescout box memories list` (bounded within the 2,900 B `SessionStart` budget even with >6 nested `memories/*` collections), filter the `.codescout/memories/onboarding.md` marker, and drop deleted hardcoded topic examples (`architecture`, `gotchas`, `conventions`).
  - Audited and reaffirmed all 5 `memories/core` entries (`conventions`, `development-commands`, `domain-glossary`, `project-overview`, `repo-architecture` — `d985b8d860f0e77f48a1d959b3d890d16addd353` / patch-id `f935412cb14ee09dd4e6e12a10c420e7b882898a`, plus `90467cef41ac21ee59ca1bc2cfa1ed69c7ea6570` / patch-id `34e5517ca36eaa12d092ddc6560dfd636854d5ba`): `codescout box memories/core check` reports `0` findings.
- **Track 1 (done):**
  - Removed clean merged `.worktrees/plan1-build` (`9f0bc5c94`) without touching peer worktrees; confirmed `codescout py status` (`current: yes`).
  - Fixed 6 spawned-child test helpers leaking ambient `ANTIGRAVITY_*` / `CODEX_THREAD_ID` env vars (`95d10eb32f3328a7baa5fa0205a09f7cbaf8bb99`, patch-id `bc20e3bc6fc9e9cafc57e40da5a304e044ec546d`).
  - Verified `cargo check --release --features server-stack` (`exit 0`) and full `./scripts/gate.sh` green on `experiments` @ `90467cef41ac21ee59ca1bc2cfa1ed69c7ea6570` (`TOTAL=965s PYTHON=217s FMT=10s CLIPPY=314s DEFAULT=641s`, `15,054/15,054` nextest + doctests + `3,508` Python light tests passed); closed residual `2026-12-23-first-full-gate-with-one-test-lane-not-run-experiments` (`bb7eae0`).
- **Next open track:** None — all 6 tracks completed (`2026-12-24`).

## Tracks

1. **Track 1 — Post-restore gate baseline & stale worktree cleanup**
   - Coordinate via `session-bridge` and do not touch `.worktrees/scratch-handoff-and-agy-liveness` (active peer edits in `src/cli/boxes/liveness.rs` and `src/cli/boxes/scratch.rs`).
   - Remove clean merged worktree `.worktrees/plan1-build` (`9f0bc5c94`, merged via `4ce530caa`) with `./scripts/worktree-remove.sh`.
   - Run `./scripts/gate.sh` (single default-features test lane, clearing residual `2026-12-23-first-full-gate-with-one-test-lane-not-run-experiments`) plus `cargo check --release --features server-stack` (the feature set `rb.sh` ships), and sync `codescout py` if needed.
   - *Done when:* `gate-pool.log` records a green full gate on `experiments`, `server-stack` compiles cleanly, `.worktrees/plan1-build` is removed, and the Dec 23 gate residual entry is closed `done`.

2. **Track 2 — `F-5` friction ruling, memory bootstrap prompt fix & `memories/core` anchor reaffirm**
   - Record operator ruling on `runtime/runtime/2026-12-15-f-5-two-ways-to-file-a-friction-in-this-repo-scratch` (`scratch add --kind friction` with root-view auto-promote vs direct `box frictions note`, per `CLAUDE.md`, `reconnaissance` skill, and `codescout-companion/hooks/scratch-pointer.mjs`).
   - Update `project-activation-bootstrap` (`bootstrap-read-memory-topics`) and `bootstrap-reminder` in `docs/boxes/context-engineering/composition/` (repo-neutral: prefer `memories/*` collections via `codescout box` when present, keeping `memory(action="list")` only for legacy `.codescout/memories/` stores, removing deleted hardcoded topic examples `architecture`, `gotchas`, `conventions` that cause `26.7%` 404 recoverable errors).
   - Align `codescout-companion` `SessionStart` memory/scratch banner in the companion plugin repository with `ADR 2026-12-21` and the `F-5` ruling.
   - Audit and `codescout box memories/core reaffirm` all 5 `SUSPECT` entries (`conventions`, `development-commands`, `domain-glossary`, `project-overview`, `repo-architecture`).
   - *Done when:* `F-5` is closed with the applied ruling across `CLAUDE.md`/companion/skills, `cargo test --lib prompt` and `context-engineering/composition` checks pass with updated snapshots/anchors, and `codescout box memories/core check` reports `0` suspect anchors.

3. **Track 3 — Overdue `runtime/runtime` 30-day review & stale `horizon` / `work-streams` / `knowledge-log` closure**
   - Run `codescout box runtime/runtime measure` for `2026-11-22-review-of-the-runtime-box-on-2026-12-22-worked-failed-or` and record the pre-registered rule verdict (`Extend by 30 days once, with a named change`).
   - Close 4 obsolete Project-2 `when=now` entries (`2026-12-20-doc-and-librarian-are-door-only...` whose Stage-4 short CLI verbs already shipped in `src/cli/doc.rs`, plus three `2026-11-18` `doc`-over-MCP entries) and close `2026-12-01-semantic-search-over-claude-code-session-transcripts` as `adopted` (`5cec737ab`).
   - Close shipped `runtime/work-streams` entries (`2026-12-13-artifact-identity-redesign`, `2026-12-13-python-script-runner-the-boxes-and-the-ledger-refactoring`) and end finished streams in `knowledge-log` (`box-timeline-session-log`, `tracker-organization-session-log` once terminal).
   - *Done when:* `runtime/runtime` 30-day verdict is recorded with its next review date and all 9 obsolete/shipped entries/streams above are closed or ended.

4. **Track 4 — External consumer poll-traffic tagging / isolation in `.codescout/usage.db` before Dec 26–27 reads**
   - Add caller attribution (`client_name` env/flag on CLI doors, addressing `2026-11-23-door-rows-have-no-client-label...`) or an opt-out env flag (`CODESCOUT_NO_USAGE_LOG=1`) for the external box-contract consumer's ~88s and ~230s polling loops (`~177.6k` null-session `call:box` rows/7d).
   - Ensure Dec 26/27 re-measurements (`FR-19` box refusal classes and `default_kind` refusals) filter `cc_session_id IS NOT NULL` (or exclude poller labels).
   - *Done when:* automated external consumer polling is distinguishable or excluded in `.codescout/usage.db`, and Dec 26/27 measurement scripts filter real agent sessions.

5. **Track 5 — External consumer repository Gate 2 ruling & `runtime/carbon-migration` closure**
   - Obtain operator ruling on pre-Dec-9 deleted-worktree delivery rows in the external Gate 2 consumer repository (exclude pre-snapshot rows vs include via sensitivity ruling) and run `s2_live_measure.py` against `.codescout/s2-roots/`.
   - Close the open Gate 2 entry in `runtime/carbon-migration` once `>=20` authoring sessions and `G2-S2` criteria are evaluated, then run `codescout box runtime/carbon-migration end`.
   - *Done when:* Gate 2 verdict is recorded and `runtime/carbon-migration` (`17/18` closed today) is ended.

6. **Track 6 — Off-machine git backup durability (`8,036` local-only commits on `experiments`)**
   - Re-derive publishable range (`scripts/hold-publish.sh list` and `docs/RELEASE.md` § Concurrent-Work Rules) and push an off-machine backup ref/branch (noting `desktop` points to `/home/marius/restore-staging/...` on the same local disk).
   - *Done when:* committed work since `2026-11-10` (`034e4783f`) has verified off-machine backup durability.

## Decisions

- **2026-12-23 (operator):** Record the full 6-track post-overview plan first so nothing is lost; proceed with Track 2 and Track 1.
- **2026-12-23 (operator, `F-5` ruling):** Option A — one method everywhere: `codescout box scratch add --kind friction` (auto-promoted to `quality/frictions`), updating `CLAUDE.md` (and matching repo prompt surfaces) and the `reconnaissance` skill.
- **2026-12-23 (operator, Track 2 scope):** Update both `/home/marius/work/claude/codescout` and `/home/marius/work/claude/claude-plugins` (`codescout-companion` `SessionStart` & `reconnaissance`) now.
- **2026-12-23 (operator, execution order):** Execute Track 2 first, followed immediately by Track 1 (`./scripts/gate.sh` + `cargo check --release --features server-stack` + removing `.worktrees/plan1-build` without touching `.worktrees/scratch-handoff-and-agy-liveness`), so one full gate run validates Track 2 as well.
- **2026-12-24 (operator):** Proceed (`go`) with local binary + `codescout-companion` (`NO_PUSH=1`) releases and Track 3 hygiene/review closures.
- **2026-12-24 (operator, Track 4 ruling `1. A`):** Variant A (explicit `client_name` labeling via `--client` / `CODESCOUT_CLIENT` + harness/hook `door:<label>` attribution on CLI doors, addressing `2026-11-23-door-rows-have-no-client-label...`, plus interactive agent-session filtering for the Dec 26–27 `FR-19` and `default_kind` re-measurements); proceed with Track 4 immediately.

## Where it is

- Branch: `experiments` @ `0a9004683` (read from git on 2026-12-24); companion repo `/home/marius/work/claude/claude-plugins` `main` @ `c6d8b71c` (`codescout-companion` `1.27.9` local release).
- Main checkout: `/home/marius/work/claude/codescout` (`~/.cargo/bin/codescout` rebuilt via `./scripts/rb.sh` at `0a9004683` following green full gate on `0a9004683`).

## Closed

All 6 tracks (Tracks 1-6) and local binary/companion releases completed on 2026-12-24.
