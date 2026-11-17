# Box pattern for trackers: state (written 2026-11-17, read this first after a compaction)

Written by session `9ba5c9a4-0aa8-42a4-9b85-cb26912f6230` (`codescout-e9`, account `.claude`). Nothing is pushed.

## What this is
The operator wants tracker and document management moved from agent attention into harness mechanisms. A "box" is a lifecycle collection folder (index `readme.md`, entries) plus the code and state that belong to it under `.codescout/` (`.codescout/scripts/<box-key>/<verb>.py`, `.codescout/state/<box-key>/`), joined by the box key. One CLI command (working name `codescout box`) opens a box, runs a verb through `codescout py`, and checks it. `.codescout/` is the root box; its index is `.codescout/harness.md`. `CLAUDE.md` describes the system only. Sources of the idea: Anthropic "Scaling Managed Agents" and Claude Code "code mode" (memory `research/managed-agents-interfaces-20261115`).

## Where everything is
- Spec (approved 2026-11-17): `docs/superpowers/specs/2026-11-17-box-pattern-design.md`, id `c0073a29db1053a4` (§ Operator decisions, 9 items; § The calls I made; § Amendments from plan reconnaissance).
- Plan 1 of 2 (entry log): `docs/superpowers/plans/2026-11-17-entry-log.md`, id `2a106608a484804b`. **DONE and MERGED** (below).
- Plan 2 (the `codescout box` command, root index `.codescout/harness.md`, `file` verb for `albert-feedback`, the `CLAUDE.md` "Boxes" section with its trim; CLAUDE.md was 5,895 of 5,900 bytes) is NOT written. It waits for the script runner's merge into `experiments` (memory `research/python-script-runner-state-20261117`).
- Bugs filed: `0c3f2e6c9392410e` (the refusal for a reserved field name says declare it under fields), `ab1812958958d04b` (parse_schema accepts a status word the entry log cannot carry).

## Plan 1: merged into `experiments` on 2026-11-17 (fast-forward to `7c5ff722b`, NOT pushed)
- What landed: `src/librarian/lifecycle/log.rs` (item grammar), `log` reserved in `entry.rs` (`RESERVED` has 7 names, `EntryMeta.log`, `EntryError::BadLog`), the write path appends items (`write.rs`; `WriteProblem::StatusNotLoggable` and `StoredStatusNotLoggable`), `event_create`/`link` refuse to write an entry's status, `PARSER_VERSION` "2" -> "3" in `src/librarian/derived/build.rs`, tests. Gate green on the merged tree `7c5ff722b` (LEAN 11167, DEFAULT 11265, python light 0). Heavy Python, server-stack and local ONNX are CI-only.
- Merged route: `experiments` was merged into the feature branch in its worktree, the gate ran on that tree, then `git merge --ff-only` in the main checkout.
- Live sessions need a release build (`./scripts/rb.sh`) plus `/mcp` before their tool writes carry the log.
- Tell `codescout-1f` (identity E4a) when it matters: its branch keeps `PARSER_VERSION` "2" and stays off `experiments` until the cutover window; it re-checks the version ("4" if both bump) and the pinned digest when integration meets this work. It applies the R15 ruling (created_at from frontmatter `created` for an entry) in its own Task 6b.
- Behaviour changes to remember: a readme that declares a field named `log` fails; an entry with a free-form or malformed `log` is unparsed and only a hand edit repairs it (`doc update` cannot delete a reserved name); a status word with `->` or edge whitespace cannot be logged; `event_create` (status_change; field_patch of status/title/tags/reserved names) and `link` supersedes onto a lifecycle entry are refused (remedy `doc(action="update")`).
- Deferred minors (the SDD ledger died with the worktree): interior newline in a status passes `carryable` though the module doc says one-line grammar; year lower bound and the `rendered > 0` guard in `log.rs` tests are weak (`assert_eq` on the count would be exact); `BadLog` interpolates the item text raw (`{text}`, siblings use `{:?}`) and the "not a list of text items" text is not pinned exactly; a redundant `ok` flag in `parse_entry`'s log branch; Task 3: both-statuses-unloggable-and-different untested, `update_entry_appends_the_item_of_a_status_write` pins `log[1]` but not the length; midnight-UTC flake in two same-day tool tests (~1e-7/run); the refusal text of the new event_create guard says "status" even for a field_patch of title/tags/reserved names; only `field_patch` of `status` is tested for it (narrowing the guard would pass all tests: a field_patch of `title` on an entry would bypass the lifecycle path again); the note-on-entry test cannot fail inside that diff; `entry.rs:4` doc line about 130 columns. Pre-existing, found on the way: worktree forks write shadow rows and events before the new refusals; no test asserts that no event or link row exists after a refusal.

## Operator decisions (all 2026-11-17)
1. `CLAUDE.md` describes the system; each box's index teaches the box.
2. Think of the whole tracker system; deliver in stages.
3. Autonomy: mechanisms act on deterministic, reversible things in the working tree and never push. A verb may commit only new entry files it created in that run, through a private index, hooks on, only when the box's readme has `commit: new-entries` (default off).
4. The file is the record, a commit is transport (a squash or a PR must lose no fact).
5. Scripts that belong to the box plus a thin dispatcher in the binary (not rules in Rust, not a skill per box, no MCP tool).
6. Audience is no longer "only us": another user must benefit after `git clone`.
7. Verbs and state live under `.codescout/`, not in the collection folder.
8. The entry log is a `log` list in the entry's frontmatter, not a body section.
9. No backfill of old status history; `cutover export` does not change.

## Open
- Plan 2 (see above). A builder check must read the runner's merged interfaces first.
- Not verified, not filed: session-bridge `ask_session` reported `cost_usd: 560.74` for one fork of session `e4a747a2`, then refused every ask with "daily ask bound reached: 561.35 USD spent today, bound 2.00 USD". The plugin lives in `../claude-plugins/session-bridge`.
- Cleanup due: the worktree `.worktrees/entry-log-20261117` and the branch `feat/entry-log-20261117` (merged; remove with `scripts/worktree-remove.sh`, then `git branch -d`).

## Lessons from this run
- A builder check with the code open found two places where the approved-looking draft could not work. Both fixes moved the new thing to a place that already has one owner.
- Reviews with the code open found a real defect in every task (grammar not injective, null `log` ignored, a test that did not pin what it claimed, two tool paths that bypassed the write path). Verify a reviewer's claim at the bytes before ruling: all checked claims held.
- Brief every implementer: never `workspace(activate)`; pin `workspace=<worktree>` on EVERY codescout call, including `edit_code` (one call without it wrote to the main checkout once).
- Read the clock for a message label; one label time was estimated and was wrong.
