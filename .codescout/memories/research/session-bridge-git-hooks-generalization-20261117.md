# session-bridge git hooks: generic core, state, TODO (updated 2026-11-17 after the trailer adoption landed)

> RESUME HERE. Read "State", then "On resume, do this first", then "Remaining".

## Origin and decisions
Albert's batch `albert-feedback-2026-11-part1` (zip `~/Downloads/albert-feedback-2026-11-part1.zip`) was read and filed as the ledger `docs/trackers/ledgers/albert-feedback/` (collection key `albert-feedback`, 5 files, committed `a66ee6aec`). Operator decisions: generalize the Session-Id hooks in the claude-plugins `session-bridge` plugin with settings as env vars with defaults; codescout is the first consumer; hold is READ-only in v1 (no setter); codescout takes the core as a vendored byte-copy with a drift test; order = trailer hook first, then `pre-push` parity in pieces (operator said "ok, go" to: option 2 then option 1).

## State (all commits local, NOTHING pushed)
### codescout, shared checkout, branch `experiments`
- `7440c020f` A-002 fix (index-status note covers the incremental build; gate was green); `72095c62a` archive of that issue (patch-id `ac3bd64058a2`).
- `a66ee6aec` the albert-feedback ledger. `2c807e2fa` bug: the prepare-commit-msg shell suite is red since `41bfc5311` and no lane I found runs it (status open, decision needed).
- `a881108e8` + `ff9aa265d`: issue `2026-09-25-mcp-reconnect-...` Evidence subsection (2.1.325 data point), the two ledger pointer lines, and the earlier version of this memory.
- LANDED `c998815fb` (not pushed): the trailer adoption. Gate `@bg_00000021` was green (exit 0, 1842 Python passed; FMT/CLIPPY/LEAN/DEFAULT all 0). It ran on base `ed25461dd`; the 7 commits since touched only docs and memories. Committed in the worktree as `10b95e92a`, rebased to `c998815fb`, merged with `git merge --ff-only` (no new commit, so the other sessions' staged paths stayed untouched). Worktree `.worktrees/sbg-trailer-20261117` and branch `feat/session-bridge-core-trailer` are removed.
- Files in it: `scripts/session-bridge-git-hooks/{prepare-commit-msg,session-bridge-lib.sh,SOURCE,MANIFEST.sha256}` (SOURCE = `claude-plugins:257309c`), `scripts/sync-session-bridge-hooks.sh`, `tests/session-bridge-vendored-core.sh` (24 assertions), `tests/session_bridge_vendored_core_script.rs` (cargo wrapper), and `scripts/prepare-commit-msg-session-id.sh` as the adapter (identity via `publish_identity`, handed to the core through `SESSION_BRIDGE_IDENTITY_CMD`, degrades open and loud when the core is missing; keeps the codescout-only tail: bare co-author warning, `CODESCOUT_INDEX_ACK` stamping).
- Checked after the merge: `scripts/sync-session-bridge-hooks.sh --check` prints `ok: claude-plugins:257309c`. NOT yet seen: the live hook stamping a trailer on a real commit in the shared checkout (the shims in `.git/hooks` exec the tracked adapter, so the next commit is the test).
- Shell oracle `tests/prepare-commit-msg-session-id.sh` = 20 passed, 1 failed (the same known case as before the change, bug `2c807e2fa`).

### claude-plugins, worktree `/home/marius/work/claude/claude-plugins-wt-git-hooks`, branch `feat/session-bridge-git-hooks` (from `main` `5c75bf0`), NOT merged
- `43a97ba` `session-bridge/git-hooks/` (`prepare-commit-msg`, `pre-push`, `install.sh`, `session-bridge-lib.sh`, `README.md`) + `tests/test-session-bridge-git-hooks.sh`.
- `b1d2cbd` SKILL.md `announcing-changes` covers 12 gaps; issue file `docs/issues/2026-11-17-session-bridge-skill-omits-the-readme-conditions-the-receiver-side-and-ask-session.md` (open until merge + release).
- `257309c` the hook's hand-written-trailer warning now quotes the value and says "outside its final paragraph" (parity with codescout). 53 assertions pass. Full `./tests/run-all.sh` was green before this last commit (needs `npm ci --offline` in `codescout-companion` in a fresh worktree; already done there).
- Settings (env vars with defaults): `SESSION_BRIDGE_IDENTITY_CMD`, `_TRAILER`, `_COAUTHOR_TRAILER`, `_ACK_VARS`, `_HOLD_NS`.

## On resume, do this first
1. (Done.) Gate green, adoption landed as `c998815fb`, worktree and branch removed.
2. Check that the next commit in the shared checkout carries a `Session-Id:` trailer: `git log -1 --format=%B`. If it does not, read the stderr warning of `scripts/prepare-commit-msg-session-id.sh` and run `scripts/sync-session-bridge-hooks.sh --check`.
3. Then go to "Remaining" item 1. Confirm the order with the operator before the claude-plugins merge or the pre-push parity work.
4. Commit any later edit to this memory file by exact name.

## Remaining (in order)
1. DONE `a124f888a` (+ archive commit): bug `2c807e2fa` decided (an amend of an acked commit is silent; the hook skips a bare co-author token that this run's `CODESCOUT_INDEX_ACK` names), suite 22/22 with a control, wrapper `tests/prepare_commit_msg_session_id_script.rs` runs it in the gate, gate green (`@bg_00000027`), bug archived as fixed (patch-id `1fad73341371`). Gap check result: `tests/hooks-discrimination.sh` and `tests/pre-push-foreign-session-guard.sh` are NOT unwired; `.github/workflows/ci.yml` runs them (jobs `shell-tests`, `push-guard-tests`), but `./scripts/gate.sh` does not. The earlier claim "no lane runs it" held only for the prepare-commit-msg suite.
2. `pre-push` parity in pieces: probe result was 225 passed / 182 failed of 407 (hold 49, ack 29, tags 13, install 9, refspec 7, resolve 6, age 5, banner 4). Re-run the probe from inside `tests/` (a temporary untracked copy) to separate artefacts from real gaps. Recipe: copy `tests/pre-push-foreign-session-guard.sh`, change ONLY line 48 `GUARD=` to the generic `pre-push`, run with `SESSION_BRIDGE_ACK_VARS=CODESCOUT_PUSH_ACK`. Order: hold (setter + age), ack notes, tags/refs, banner/resolve. Not ported yet: `hold-publish.sh` setter, `hold-age.sh`, `resolve-sids.sh` names, per-token ack staleness notes, the stack table and `mine_n` refspec advice, separate scan of tags and `refs/wip/*`, `claude-code:` token mapping, the pre-commit index guard, `install-hooks.sh` shims.
3. claude-plugins: merge `feat/session-bridge-git-hooks` into `main` (main moved since; check), release session-bridge with `release.sh` (never bump inline; a skill edit is "committed, not live" until a release), then set the A-001 issue `fixed` with fix SHA + patch-id and update the ledger entry A-001 to a terminal status. After the release, `sync-session-bridge-hooks.sh` can re-vendor from the released core (SOURCE is `claude-plugins:257309c`, a branch commit not on `main` yet).
4. Open questions for the maintainer: auto-install the trailer hook with the plugin? should `post_notice` fail loudly without the socket (README is silent)? a test that ties the skill to the README?
5. Albert's `test-log.md` and portable skill (`deliverables/coordinating-shared-checkout/`) are in NO repo. The extracted copy is in the session scratchpad and may be cleared. Decide: ledger notes, `docs/research/`, or drop. Albert's scripts lack, versus codescout: hold, Codex identity (`codex:`), strict ack (`ALL`, spaces, unmatched-token note), the trailer-above-final-block warning, non-branch refs. The core now has the strict ack and the warning.

## Not verified
`shellcheck` is not installed; the hooks ran only inside tests, not in a real repo; codescout `pre-push` lines 305-944 not read (only 137-305 and the header); the claim "no lane runs the prepare-commit-msg shell suite" rests on a grep of `scripts/gate.sh`, `.github/`, `tests/*.rs`, `scripts/*.py`. The gate for `c998815fb` ran on the older base `ed25461dd`.

## Lessons from this session
- I said Albert "did not have" the codescout scripts; git showed they are on his branch. Check git before claiming what a person had.
- A probe copied to the scratchpad breaks sections that resolve sibling paths; change only the one line you mean (`GUARD=` appears 7 times).
- A shell suite with no cargo wrapper is invisible to the gate (`tests/worktree_remove_script.rs` states it).
- `edit_file` on a catalog-managed markdown needs the heading grammar; `create_file` outside the project needs one `@ack_...` approval per directory.
- A fresh claude-plugins worktree lacks `node_modules/ws`: 9 suites fail until `npm ci --offline`. A symlink to main's `node_modules` makes `test-background-wake-package.sh` fail (it wants `ws` inside the root).
- A peer session (codescout-e9) is designing tracker "boxes" (`docs/superpowers/specs/2026-11-17-box-pattern-design.md`); an entry may gain a reserved `log` frontmatter key. It cites the albert-feedback readme. No action unless it lands and touches the lifecycle write path.
- Shared-checkout commit rule: `git add` exact names, `git diff --cached --name-only`, then `git commit -m ... -- <paths>`. To land a worktree branch on the shared `experiments`, rebase it onto `experiments` and run `git merge --ff-only` there: no commit is created, so other sessions' staged paths cannot be swept.
