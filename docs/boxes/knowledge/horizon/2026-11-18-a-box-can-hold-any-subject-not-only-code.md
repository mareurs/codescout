---
kind: entry
status: adopted
title: A box can hold any subject, not only code
closed: 2026-12-20
created: 2026-11-18
entry_kind: direction
log:
- '2026-11-18 open created codescout:65d9443f-3f79-48a6-b3a9-0aaf1d44c2d2'
- '2026-12-20 open -> adopted codescout:f15b9203-02f0-428e-ac81-156fa0824b45'
source: conversation with the operator, 2026-11-18, session 65d9443f
status_since: 2026-12-20
when: later
---

**Claim:** a box is a unit of durable working memory for any subject: a research theme, a customer, a record of decisions. Code and language servers are one use of the system, not a condition of it.

**What it rests on (read 2026-11-18):**

- The box contract names no code and no symbol. A box needs git, a `readme.md` with a schema, and `codescout py` for its verbs (`docs/superpowers/specs/2026-11-17-box-pattern-design.md`, sections 1 to 4).
- The repository already keeps subjects that are not code, by hand. The memories `artifact-identity-state`, `box-pattern-state` and `lifecycle-session-state` are prose logs that correct themselves: a later paragraph tells the reader to ignore the "NOT merged" wording of an earlier one.
- The box spec lists bugs, frictions, session logs and memories as families that become boxes later (its projects 4 and up).

**What it costs:** a subject that lives in no code repository needs a host. Every project must have git (operator decision, 2026-11-18), so that host is a git repository of its own. Not checked: how onboarding behaves on a repository with no source code.

**What would show it is wrong:** the first box for a subject that is not code needs a rule that neither the lifecycle layer nor the write door can express, so the rule goes back into prose.

## Closed

Operator decision, 2026-12-20: the direction is adopted. It became practice: boxes whose subject is not code (context-engineering, knowledge/harnesses, measures, knowledge-log), and the host question is settled by the operator's decision log entry 2026-12-20-a-subject-that-crosses-repositories-is-filed-in-one-existing (one existing repository, cited from the others). Decision filed in the operator's decision log: 2026-12-20-a-box-can-hold-any-subject-not-only-code-the-direction-is (commit 5d5141ec7227). The falsifier stays to watch; first candidate for a box that crosses repositories: /home/marius/work/mirela.
