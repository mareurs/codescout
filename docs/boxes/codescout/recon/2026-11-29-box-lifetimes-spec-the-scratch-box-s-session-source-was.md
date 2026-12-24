---
kind: entry
status: done
title: 'box-lifetimes spec: the scratch box''s session source was named as HARNESS_SESSION_VARS, but the box verbs resolve owners through Session::from_env'
closed: 2026-12-24
created: 2026-11-29
entry_kind: friction
log:
- '2026-11-29 open created codescout:8c541498-0714-4837-82e3-307dbc08b5d7'
- '2026-12-24 open -> done codescout:f89fb351-d513-4860-a36f-08913d1233cd'
status_since: 2026-12-24
---

**What happened:** the spec `docs/superpowers/specs/2026-11-21-box-lifetimes-templates-promotion-design.md` (D4, "A caller with no session id") said the scratch box reads `HARNESS_SESSION_VARS`, which holds only `CLAUDE_CODE_SESSION_ID` (`src/tools/session_key.rs:36`), so a Codex thread gets no scratch box. The box verbs resolve their owner through `Session::from_env()` (`src/cli/boxes/core.rs:211`), which already accepts `CODEX_SESSION_ID` and maps a Codex child to its root session. The amending session also first proposed `CODEX_THREAD_ID`, from memory, before it read the code.

**What I did:** the 2026-11-29 amendment (commit `5ae8c49ca`) names `Session::from_env()` as the source and adds test 10 (Codex owner, Codex child into its root's box).

**Worth keeping:** a spec's line about which env var names the session goes stale fast; read `Session::from_env` before you write one.

## Closed

The work it describes has ended. Spec amendment landed. (commit 5ae8c49ca)
