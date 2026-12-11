---
kind: entry
status: fixed
title: posix_tokenize drops a backslash inside double quotes, unlike a POSIX shell
closed: 2026-12-11
created: 2026-12-07
entry_kind: bug
log:
- '2026-12-07 open created codescout:e34a79d8-9715-4b16-862a-ad1d3ab66118'
- '2026-12-08 open -> landed codescout:f1253ca4-b7e4-4b78-b7ce-04f6573549b6'
- '2026-12-08 landed confirmed codescout:f1253ca4-b7e4-4b78-b7ce-04f6573549b6'
- '2026-12-11 landed -> fixed codescout:97821387-518c-4fff-b9c7-a07bac4fa3ef'
severity: med
status_since: 2026-12-11
---

**What happens:** `crate::platform::posix_tokenize` strips a backslash inside double quotes (`'\\' if !in_single`). A POSIX shell keeps it before a character other than `$`, backtick, `"`, `\` or newline. `rg "\bretry backoff\b" src` therefore tokenizes to `bretry backoffb`.

**Evidence:** found by the Task 2 review of the concept-grep plan, with a standalone harness over a copy of the function. `bash -c 'printf "%s\n" "\bretry backoff\b"'` prints `\bretry backoff\b`.

**Impact:** every caller that reads a command as the shell does sees a different argument. The doc comment of the function claims it reads commands as the shell does, and callers on the security path rely on that. `src/concept_search/parse.rs` works around it with a local guard (`stage_text`), not a fix.

**Fix direction:** keep the backslash inside double quotes unless the next character is `$`, backtick, `"`, `\` or newline. Check every caller of `posix_tokenize` first.

## Fix provenance

- **SHA:** `db4eaad4daa833e9efbc3d9cf9d1e57d99b76476` (`experiments`)
- **patch-id:** `296d92826637b324a493a19b942033a5b82589d2`

## Closed

Verified 2026-12-11 at `285903ea5`: `db4eaad4d` is in HEAD, and the three `platform::tests::posix_tokenize_*` tests pass, among them `posix_tokenize_keeps_a_backslash_in_double_quotes_unless_the_shell_drops_it`.
