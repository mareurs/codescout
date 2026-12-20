---
kind: entry
status: inbox
title: 'box check drops an unknown flag or word silently, where box list says ''note: ignored --bogus'' and names the flags it takes'
created: 2026-12-20
entry_kind: friction
friction_kind: other
log:
- '2026-12-20 inbox created codescout:b979af4a-f3a8-4f06-8bc8-df209a3f70e3'
session: b979af4a-f3a8-4f06-8bc8-df209a3f70e3
severity: low
status_since: 2026-12-20
tool: box
---

**What happened:** 2026-12-20, codescout checkout, binary of 19:23. `codescout box check --bogus` printed the full root check with no line that names `--bogus`. `codescout box knowledge/adr list --bogus` printed `note: ignored --bogus: `list` takes --all, --full, --status S, --tag T, --kind K and --<field> V; `find <text>` looks for a text`.

**Cost:** an agent that types a flag or a key that `check` does not read gets a normal answer and takes it for the check it asked for. Same family as [[2026-12-20-box-check-key-verb-order-codescout-box-check-knowledge-adr]] (the word after `check` is dropped too).

**Fix wanted:** `check` says what it ignored, in the form `list` uses (ADR [[2026-11-23-a-box-verb-does-what-the-agent-meant-and-says-what-it]]).
