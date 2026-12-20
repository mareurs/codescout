---
kind: entry
status: fixed-verified
title: 'box check drops an unknown flag or word silently, where box list says ''note: ignored --bogus'' and names the flags it takes'
closed: 2026-12-20
created: 2026-12-20
entry_kind: friction
friction_kind: other
log:
- '2026-12-20 inbox created codescout:b979af4a-f3a8-4f06-8bc8-df209a3f70e3'
- '2026-12-20 inbox -> fixed-verified codescout:b979af4a-f3a8-4f06-8bc8-df209a3f70e3'
session: b979af4a-f3a8-4f06-8bc8-df209a3f70e3
severity: low
status_since: 2026-12-20
tool: box
---

**What happened:** 2026-12-20, codescout checkout, binary of 19:23. `codescout box check --bogus` printed the full root check with no line that names `--bogus`. `codescout box knowledge/adr list --bogus` printed `note: ignored --bogus: `list` takes --all, --full, --status S, --tag T, --kind K and --<field> V; `find <text>` looks for a text`.

**Cost:** an agent that types a flag or a key that `check` does not read gets a normal answer and takes it for the check it asked for. Same family as [[2026-12-20-box-check-key-verb-order-codescout-box-check-knowledge-adr]] (the word after `check` is dropped too).

**Fix wanted:** `check` says what it ignored, in the form `list` uses (ADR [[2026-11-23-a-box-verb-does-what-the-agent-meant-and-says-what-it]]).

## Closed

Fixed in 97862b1f5, merged into experiments as 3df596ffb: with no check.py, `check_with` adds "ignored <words>: `check` takes no argument; only a box's check.py reads the words after it" (`--json` not counted). Test `check_says_which_words_it_ignored_when_the_box_has_no_check_script`. Live replay 2026-12-20 with a debug build of 3df596ffb: `box check --bogus` and `box runtime/residuals check --bogus` each printed that note.
