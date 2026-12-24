---
kind: entry
status: done
title: 'plans: a helper, value or file a plan step names must be read in the code before the plan is committed'
closed: 2026-12-24
created: 2026-11-29
entry_kind: friction
log:
- '2026-11-29 open created codescout:8c541498-0714-4837-82e3-307dbc08b5d7'
- '2026-12-24 open -> done codescout:f89fb351-d513-4860-a36f-08913d1233cd'
status_since: 2026-12-24
---

**What happened:** on 2026-11-29 the executing sessions of three plans written by claude-plugins session `8c541498` found four errors in their first tasks, each a code fact the plan named without reading it: `Anchor::parse` refuses `sha256:00` (fixed `7045b0186`); the plan allowed `std::fs` in `resolve_target` and the read-door gate went red on `experiments` (`d0481e56d`); `door_input` lives in `src/cli/boxes/new.rs`, not `templates.rs`; `key_gate::git_raw` strips no git variable, the helper is `crate::util::git_env::GIT_REDIRECTING_ENV` (`a370f27de`).

**What I did:** corrected each plan at the step, after the executor's report.

**Worth keeping:** before you commit a plan, read every helper, constant, test value and file location a step tells the builder to use or copy; name the repository's own gate or helper, never an either-or the gate refuses. Related: [[2026-11-29-box-lifetimes-spec-d1-built-the-scratch-box-on-a-temp]].

## Closed

Learned: the rule or the fact is written where the evidence points. Skill: read the affected symbols and the real shape before a dispatch. (~/work/claude/claude-plugins/codescout-companion/skills/reconnaissance/SKILL.md:12 and :37)
