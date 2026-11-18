# A-102 — `workspace(activate)` says "Returned to home project" when the project was already home

- **Kind:** friction
- **Severity:** low
- **Surface:** `workspace(action="activate")` hint text
- **Date:** 2026-11-16
- **Build:** afac1bb72

**Did:** In a session where the private project was already the home and active project (no
foreign activation had happened), called `workspace(action="activate", path="<project>")`.
Repeated once more later in the same session.

**Expected:** A hint that matches what happened, e.g. "Already the active home project;
re-activated" or no hint at all.

**Got:** `"hint": "Returned to home project. CWD: <project>. Run workspace(action='status') to check memory staleness."`
both times. "Returned" implies the server had been pointed at another project, which it had not.

**Repro:** 2/2. Fresh session, home project active, call activate on the same path.

**Evidence:** none saved in raw/ (hint quoted above).

**Cost:** small: the agent has to reason about whether some other caller had moved the active
project (the workspace-state guide warns about that race), and may run an extra status call.

**Known?** no open issue found in a quick search.

**Idea:** Distinguish "re-activated (already home)" from "returned to home from <other project>".
