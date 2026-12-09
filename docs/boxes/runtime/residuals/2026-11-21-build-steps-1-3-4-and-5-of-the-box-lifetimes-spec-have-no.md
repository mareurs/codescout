---
kind: entry
status: open
title: Build steps 3, 4 and 5 of the box lifetimes spec have no plan; step 1 is built (2026-11-22) and its open items are filed on their own
created: 2026-11-21
direction: box
entry_kind: residual
log:
- '2026-11-21 open created codescout:150acfa9-7af0-461a-b307-7948c276939a'
- '2026-11-24 edited:title codescout:0f3e4e37-cd57-4998-b432-92250011c889'
source: docs/superpowers/specs/2026-11-21-box-lifetimes-templates-promotion-design.md
status_since: 2026-11-21
---

**Open. Step 1 is built (2026-11-22, `e4c389e4e..19b9e87bb` on `experiments`, not pushed; its Outcome is in the plan; open after it: the catalog re-key in `end` and the same-day key collision, two entries of this box). Steps 3, 4 and 5 still have no plan. Step 1 had a plan (2026-11-22): `docs/superpowers/plans/2026-11-22-box-promote-and-end.md` (`3ed332604`), five tasks, four rulings, to run after box core part 2. Not reviewed by the operator; steps 3, 4 and 5 still have none.** Build step 2 of the spec (templates and `codescout box new`) is on `experiments` (`8b2c903ca`). The other steps have no plan:

1. **`promote` and `end`, the three terminal statuses (`done`, `promoted`, `dropped`), and the rename of the frictions verb `promote.py` to `admit`.** This needs box core part 2 (the verbs `add`, `now`, `edit`, `close` in the binary). Part 2 waited for door-text. Door-text is on `experiments` (`72b0156ab`), and only the part 1 plan and its residuals plan exist, so the part 2 plan can be written now.
3. **The scratch box**: a box that lives for one session, outside git, and only promoted content enters git. See the open entry on the temp-write guard before it starts.
4. **Migration of the 17 live work logs** with `codescout trackers apply`. This is operational, not code: 17 of the 82 flat trackers measured on 2026-11-21 are live work logs, 11 of them quiet for 28 days or more.
5. **Second-wave templates** (`issues`, `research`, `lessons`). The rule of the plan stands: a template enters the binary only with two or more existing instances and the measurement that counted them.

**Checked 2026-11-27 (step 4 does not hold as written).** 14 flat `*-session-log.md` trackers remain in docs/trackers. Only 1 is quiet for 28 days or more (local-onnx-embedding-session-log, status done, last commit 2026-09-14); 13 have a commit on 2026-11-21 or later, 2 of them on 2026-11-26 and 2026-11-27 (architecture-boundary, context-injection). `codescout trackers apply` deletes the sources, so a migration now would collide with the sessions that still append to them. Migrate the quiet ones first, and each live one at the end of its own work. Step 1 (`promote`, `end`) is built: both verbs are in the core verb list. Steps 3 and 5 still have no plan. The quiet tracker is migrated (c9c427e48, 2026-11-28): local-onnx-embedding-session-log is now the ended stream docs/boxes/knowledge-log/local-onnx-embedding-session-log/ (13 entries), and TEMPLATE_EXEMPT in append_entry.rs is empty. What the run cost: `trackers apply` refuses while any codescout server holds the old catalog (about 18 servers on 2026-11-28; it needs every one stopped, then PRAGMA wal_checkpoint(TRUNCATE), and no /mcp until apply ends); the binary wants target.collection, target.ended = true with lifetime = "stream" and an exit_when in [schema], not the manual's key and archived; and staging with --pathspec-from-file reads as a blanket add to the commit guard, so stage the names one by one. Three live mentions of the old path remain: .codescout/memories/conventions.md, docs/trackers/capability-proposals.md, docs/trackers/tracker-hygiene-log.md.

**What would close it.** A plan for each step, in the order 1, 3, 4, 5. Step 1 first, because the other steps use the terminal statuses and `promote`.

**Triage 2026-12-08 (verified at the bytes).** Step 3 is built: a `scratch` template is a builtin (`src/cli/boxes/templates.rs`), `src/cli/boxes/scratch.rs` exists, and the plan `docs/superpowers/plans/2026-11-29-scratch-box.md` exists (its frontmatter still says `status: draft`). Step 5 is partly built: an `issues` template is a builtin; the `research` and `lessons` templates were not looked for. Step 4 (migration of the live work logs) was not re-checked since 2026-11-27. The title ("steps 3, 4 and 5 have no plan") is therefore stale for step 3.
