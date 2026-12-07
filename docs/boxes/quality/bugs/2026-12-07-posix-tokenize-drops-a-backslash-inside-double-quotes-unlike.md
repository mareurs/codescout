---
kind: entry
status: open
title: posix_tokenize drops a backslash inside double quotes, unlike a POSIX shell
created: 2026-12-07
entry_kind: bug
log:
- '2026-12-07 open created codescout:e34a79d8-9715-4b16-862a-ad1d3ab66118'
severity: medium
status_since: 2026-12-07
---

**What happens:** `crate::platform::posix_tokenize` strips a backslash inside double quotes (`'\\' if !in_single`). A POSIX shell keeps it before a character other than `$`, backtick, `"`, `\` or newline. `rg "\bretry backoff\b" src` therefore tokenizes to `bretry backoffb`.

**Evidence:** found by the Task 2 review of the concept-grep plan, with a standalone harness over a copy of the function. `bash -c 'printf "%s\n" "\bretry backoff\b"'` prints `\bretry backoff\b`.

**Impact:** every caller that reads a command as the shell does sees a different argument. The doc comment of the function claims it reads commands as the shell does, and callers on the security path rely on that. `src/concept_search/parse.rs` works around it with a local guard (`stage_text`), not a fix.

**Fix direction:** keep the backslash inside double quotes unless the next character is `$`, backtick, `"`, `\` or newline. Check every caller of `posix_tokenize` first.
