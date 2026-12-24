---
kind: entry
status: done
title: A plan had the door create usage.db in any project, and no test looked at what the door leaves behind
closed: 2026-12-24
created: 2026-11-18
entry_kind: friction
log:
- '2026-12-24 open -> done codescout:9bb52739-139c-415c-b94d-93334dcc2d2c'
status_since: 2026-12-24
---

## F-11 — A plan had the door create usage.db in any project, and no test looked at what the door leaves behind

**Status:** mitigated. The plan has R9; the code is not written.

**Valid:** dated 2026-11-18

**Observed (2026-11-18, scouting the plan [[2026-11-18-door-records-usage]] before dispatch):** the plan had the door write its row through `usage::db::open_db`. That function creates `.codescout/` and `usage.db` when they are missing. The door is the one caller that can run in a project where the server never ran.

**Reality:** this repository ignores `/.codescout/usage.db` and its `-wal` and `-shm` files in its `.gitignore`. In another project, the first activation by the server writes a `.gitignore` for them (named in the doc of the pin fix in `src/agent/mod.rs`). The door writes none. In a project with no such ignore, the first door call would leave three untracked files. The runner spec and the box spec both list "a regenerable file shows as untracked" as an anti-goal.

**Why no test would have said so:** every test of the plan runs in a fixture and checks rows. None checked what the door leaves in a project that had no database. The existing tests stay green for the same reason: `tests/cli_py.rs` (the listing of `.codescout` is `project.toml`) and `tests/cli_box.rs` (`git status --porcelain` is empty) run no door call in those cases. That was read in the code, not run.

**Cost:** a command that looks read-only would add untracked files to a user's repository. Not shipped; found before dispatch.

**Fix:** the plan gains R9. The door writes a row only when `<db_root>/.codescout/usage.db` is already a file, and never creates it. `record_call` returns `Ok(false)` in the other case. A test pins that a project with no database gets no file. What the fix costs: a project where the server never ran has no door rows.

**Counterfactual:** without the scout, Task 2 would have passed its own tests and landed.

**Index row:** | F-11 | 2026-11-18 | med | process-gap | mitigated | **A plan had the door create `usage.db` in any project** — the file is ignored here but not in a project where the server never ran, and no test of the plan looked at what the door leaves behind |

## Closed

Swept 2026-12-24: R9 shipped in `src/usage/door.rs` (`record_call` checks `db_root.join(".codescout").join("usage.db").is_file()` and never creates `usage.db` in a project where the server never ran).
