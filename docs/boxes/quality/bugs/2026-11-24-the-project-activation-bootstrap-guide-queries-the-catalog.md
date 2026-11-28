---
kind: entry
status: fixed
title: The project-activation-bootstrap guide queries the catalog for bugs, which a repository with a bugs box no longer answers
closed: 2026-11-28
created: 2026-11-24
entry_kind: bug
log:
- '2026-11-24 open created codescout:ce0a6936-5650-4ce2-bd20-10d01f955692'
- '2026-11-28 open -> fixed codescout:2fafbbf1-9bcd-438a-81f9-de0c81cbbb46'
status_since: 2026-11-28
---

**Summary:** `get_guide("project-activation-bootstrap")` tells an agent to find the known bugs with `doc(action="find", kind="bug", …)`. A repository that keeps its bugs in a `docs/boxes/quality/bugs` box has no catalog rows of kind `bug` that are live, so the query answers nothing. The agent concludes that no bug is open and files a known bug again.

**Symptom:** In `claude-plugins` the guide text, verbatim: "Bug or regression work: `doc(action="find", kind="bug", filter={"status": {"in": ["open", "taken", "investigating", "zombie"]}})` — the known-bug ledger." The repository holds 3 live bugs in its box (`codescout box bugs list`), and 18 entries were migrated from `docs/issues/` on 2026-11-24.

**Reproduction:**
1. In a repository whose bugs are box entries (here `/home/marius/work/claude/claude-plugins`), call `get_guide("project-activation-bootstrap")`.
2. Run the query from "Phase 0". Box entries have catalog kind `entry`, so `kind="bug"` does not see them.
3. Run `codescout box bugs list`. It lists the live bugs.

**Root cause:** `src/prompts/guides/project-activation-bootstrap.md:10` holds the query as fixed text. The guide is served the same way to every repository, so it cannot tell a repository with a bugs box from one without. The same query shape appears as an example in `src/prompts/guides/scripting.md:13` (`kind="bug", status="open"`). `project-activation-bootstrap-subagent.md` has no such query (checked with grep).

**Evidence:** The `claude-plugins` SubagentStart hook had the same query. Commit `fea0936` in `claude-plugins` branches on `docs/boxes/quality/bugs/readme.md`: with the box it prints `codescout box bugs list`, without it the old query.

**Fix:** Not made. Proposed: the guide names the box verb when the repository has a bugs box, and keeps the `doc find` query when it has none. Either the guide is generated per project, or the text gives both lines with the condition first.

**Tests added:** None. A test should render the guide for a project with and without `docs/boxes/quality/bugs/readme.md` and pin which query it holds.

**Resume:** Decide whether the guide may be generated per project. If it may not, put both queries in the text. Then check `scripting.md:13`.

## Closed

Commit a330b79e2: the project-activation-bootstrap guide sends bug and tracking work to `codescout box` and `codescout box find`. The test the_openers_send_tracking_work_to_boxes (src/prompts/mod.rs:~2045) bans `kind="bug"` in the guide.
