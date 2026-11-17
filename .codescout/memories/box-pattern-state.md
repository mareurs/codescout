# Box pattern for trackers: state (written 2026-11-17, read this first after a compaction)

Written by session `9ba5c9a4-0aa8-42a4-9b85-cb26912f6230` (`codescout-e9`, account `.claude`). Nothing is built. Nothing is pushed.

## What this is
The operator wants tracker and document management moved from agent attention into harness mechanisms. A "box" is a lifecycle collection folder (index `readme.md`, entries) plus the code and state that belong to it under `.codescout/` (`.codescout/scripts/<box-key>/<verb>.py`, `.codescout/state/<box-key>/`), joined by the box key. One CLI command (working name `codescout box`) opens a box, runs a verb through `codescout py`, and checks it. `.codescout/` is the root box; its index is `.codescout/harness.md`. `CLAUDE.md` describes the system only. Sources of the idea: Anthropic "Scaling Managed Agents" and Claude Code "code mode" (memory `research/managed-agents-interfaces-20261115`).

## Where everything is
- Spec (approved 2026-11-17): `docs/superpowers/specs/2026-11-17-box-pattern-design.md`, id `c0073a29db1053a4`. § Operator decisions (9 items), § The calls I made (15), § Amendments from plan reconnaissance.
- Plan 1 of 2 (entry log, status `draft`, NOT yet reviewed by the operator, no execution method chosen): `docs/superpowers/plans/2026-11-17-entry-log.md`, id `2a106608a484804b`. Five tasks: `lifecycle::log` module; `log` reserved in `entry.rs`; `write.rs` appends items (actor argument); tool-layer tests; identity and lifecycle spec amendments plus the gate.
- Plan 2 (the `codescout box` command, root index, `file` verb for `albert-feedback`, the `CLAUDE.md` "Boxes" section) is NOT written. It waits for the script runner's merge into `experiments` (memory `research/python-script-runner-state-20261117`).
- Commits on `experiments`: `ed25461dd` (spec), `c0cca33d2` (plan 1, spec amendments, `W-7` in `docs/trackers/tracker-organization-session-log.md`).
- Notices posted through session-bridge: 9 (design decided) and 10 (spec approved).

## Operator decisions (all 2026-11-17)
1. `CLAUDE.md` describes the system; each box's index teaches the box.
2. Think of the whole tracker system; deliver in stages (program table in the spec).
3. Autonomy: mechanisms act on deterministic, reversible things in the working tree and never push. A verb may commit only new entry files it created in that run, through a private index, hooks on, only when the box's readme has `commit: new-entries` (default off).
4. The file is the record, a commit is transport (a squash or a PR must lose no fact).
5. Approach: scripts that belong to the box plus a thin dispatcher in the binary (not rules in Rust, not a skill per box, no MCP tool).
6. Audience is no longer "only us": another user must benefit after `git clone`.
7. Verbs and state live under `.codescout/`, not in the collection folder (the lifecycle layer reports non-markdown files in a collection as `collection_invalid`).
8. The entry log is a `log` list in the entry's frontmatter under a reserved key, not a `## Log` body section.
9. No backfill of old status history; `cutover export` does not change.

## What other sessions said (replies, not approvals)
- `71d13fb6` (identity E4a): the git-history cache `doc_history` is landed (plan E2, `src/librarian/derived/history.rs`); E4a rule R15 takes `created_at`/`updated_at` from it. It waits for the word that the ruling stands: for a lifecycle entry `created_at` comes from frontmatter `created`, `updated_at` stays a cache value (spec § 8). It was told the spec path while the spec was a draft; it has NOT been told that the spec is approved except through notice 10.
- `e4a747a2` (cutover): `cutover export` drops `status_change` events and never reads `catalog_audit` (3 events, 317,483 audit rows on this machine); a frontmatter `log` list needs no cutover change.
- `305b2f32` (script runner): `codescout py` clears no environment variable; a `run_command` child has `CLAUDE_CODE_SESSION_ID`; a real `git commit` from a script is in its Task 7 live check. Its Task 6 guide no longer names `.codescout/scripts/` as the only place for a kept script.
- The lifecycle line (SID `31731474`, reply came from the socket of pid 3996259): asked that `docs/trackers/tracker-organization-session-log.md` be written only through `doc(append_entry)`, and that its memories under `.codescout/memories/` stay in place. A direct message to pid 913367 was HELD by that session and never delivered.

## Execution state of plan 1: FINISHED, awaiting the operator's merge decision (2026-11-17)
- Worktree `/home/marius/work/claude/codescout/.worktrees/entry-log-20261117`, branch `feat/entry-log-20261117`, from `experiments` at `2b003f838`, head `4c1a72cd5`, 9 commits. NOT merged, NOT pushed. Full gate GREEN on `4c1a72cd5` (FMT, CLIPPY, LEAN 11165, DEFAULT 11263, python 1842; heavy Python, server-stack and local ONNX are CI-only).
- Tasks 1 to 6 and one final fix wave done, each reviewed (opus); the final whole-branch review and its scoped re-review are clean. Task 6 (added during execution): `PARSER_VERSION` "2" -> "3" in `src/librarian/derived/build.rs` (peer `codescout-1f` found the need). Final fix wave: `event_create` and `link` refuse to write an entry's status (they bypassed the lifecycle path).
- SDD ledger (git-ignored; keep it until the merge, the rulings list lives there): `<worktree>/.superpowers/sdd/2026-11-17-entry-log/progress.md`. Deferred minors and the rulings are in it.
- Docs already on `experiments` (docs only): spec `ed25461dd`, plan and amendments `c0cca33d2` and `b6770f764`, bugs `0c3f2e6c9392410e` and `ab1812958958d04b` in `ef40717e5`.
- Open decisions for the operator: merge `feat/entry-log-20261117` into `experiments` (never push without the word); then tell `codescout-1f` (it checks `PARSER_VERSION`, which may need "4" if its branch also bumps); release build plus `/mcp` before sessions write logs. Plan 2 (the box command) waits for the script runner's merge.
- Known caveats (also in the final report): an entry whose `log` is malformed or whose collection declares a field `log` fails until edited by hand; a status word with `->` cannot be logged (bug `ab1812958958d04b`); only `field_patch` of `status` is tested for the new event_create refusal.

## Open
- The operator reviewed plan 1 (answer "da, reflecta, continua, subagent driven").
- Tell `71d13fb6` when plan 1's Task 5 lands (it may then change R15).
- The trim in `CLAUDE.md` (5,895 of 5,900 bytes on 2026-11-17) that pays for the "Boxes" section: plan 2.
- Not verified, not filed: session-bridge `ask_session` reported `cost_usd: 560.74` for one fork of session `e4a747a2`, and then refused every ask with "daily ask bound reached: 561.35 USD spent today, bound 2.00 USD". The plugin lives in `../claude-plugins/session-bridge`.

## Lessons from this run
- A builder check with the code open found two places where the approved-looking draft could not work (a `scripts/` folder inside a collection; a body section that three write paths can remove). Both fixes moved the new thing to a place that already has one owner.
- Verify a reviewer's claim at the bytes before ruling: all six checked claims held this time.
- Read the clock for a message label; one label time was estimated and was 11 minutes in the future.
