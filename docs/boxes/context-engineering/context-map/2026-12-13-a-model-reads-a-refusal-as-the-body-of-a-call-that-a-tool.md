---
kind: entry
status: current
title: A model reads a refusal, as the body of a call that a tool refused
anchors:
- src/error.rs#Guidance sha256:a2231c0810256f7bb653b1430e7dce9eaf0454afc5e7736ace78e64854032233
- src/error.rs#RecoverableError sha256:f911687d214daea3fc5c7cfa2480658372dc0aeebc6dc95d7840f1d5c4e26f0a
- src/error.rs#RecoverableError/to_body sha256:740e8576279617395c9b345852675f1a578ef11ad4ff1625071cdcaa2c2cfbdf
created: 2026-12-13
entry_kind: surface
log:
- '2026-12-13 current created codescout:7b72cbf1-39c2-4d0c-844c-d4d81f0705a3'
- '2026-12-14 edited:ships codescout:5096a360-12a5-4ffd-b225-3ed00704000f'
reader: a model after a refused call
ships: all
status_since: 2026-12-13
---

**When:** when a tool refuses a call for input the caller can correct: the call returns a `RecoverableError`, and the server sends it as `isError: false` with a JSON body, so that Claude Code does not abort the sibling parallel calls (`src/error.rs`). `codescout call` renders the same body (`to_body`, `src/error.rs`).
**Fed by:** the refusing call site, which writes the `message` and the guidance in its own words: `RecoverableError::new`, `with_hint`, `with_warning` and `with_must_follow` (`src/error.rs`), with structured `extra` fields spliced into the top level. This entry holds the shape only; the words live at each call site, and no entry names them.
**Holds / Must not hold:** the body holds `ok: false`, `error`, and one guidance key, `hint` (optional narrowing), `warning` (reconsider) or `must_follow` (an Iron-Law-grade rule): the key carries the register, because an agent reacts to the key more than to the prose (`src/error.rs`). Must not carry a class that the agent must tell apart as words: a caller matches `kind` (`RefusalKind`), which the agent never sees. Must keep `Display` appending the guidance: tests rely on it.
