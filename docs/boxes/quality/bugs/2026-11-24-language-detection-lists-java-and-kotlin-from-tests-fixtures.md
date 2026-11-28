---
kind: entry
status: fixed
title: Language detection lists java and kotlin from tests/fixtures/**, so every worktree starts those language servers
closed: 2026-11-28
created: 2026-11-24
entry_kind: bug
log:
- '2026-11-24 open created codescout:d4d7bd93-855c-47ad-ae28-78c029869c34'
- '2026-11-28 open -> fixed codescout:2fafbbf1-9bcd-438a-81f9-de0c81cbbb46'
status_since: 2026-11-28
---

**What happened:** `.codescout/project.toml` listed `java` and `kotlin` in `languages`. The only Kotlin and Java files in the repository are the test fixtures `tests/fixtures/kotlin-library` and `tests/fixtures/java-library`. Every call that names a worktree as its workspace starts one language server per listed language there, so each linked worktree got a Kotlin mux and server (149 to 350 MB each, measured 2026-11-24). `scripts/worktree-remove.sh` then refused to remove the worktree while they ran.

**Expected:** language detection skips `tests/fixtures/**`, so a fixture does not make its language a project language.

**Done so far:** the two languages were removed by hand from the local, git-ignored `.codescout/project.toml`; the 12 `kotlin_lsp` tests still pass. Onboarding may add them again.

**Related:** memory `kotlin-lsp-rogue-investigation`; bug "the language server a linked worktree gets answers its first call after 23 s".

## Closed

Fixed in 5547ba476 (patch-id f727ef7493d3) on experiments, reviewed by an Opus reviewer and green in the gate: Onboarding's detect_languages (src/tools/onboarding.rs) now prunes any directory whose relative path ends in tests/fixtures, via WalkBuilder::filter_entry. Fixture Java and Kotlin no longer end up in project.toml languages. I hardcoded tests/fixtures instead of reusing exclude_projects. I did not ch
