---
kind: entry
status: duplicate
title: 'RC-54: Step 5''s tests gave both menus one gate-ability value and never drove run_checkpoint to a PASS'
closed: 2026-11-25
created: 2026-11-25
entry_kind: catch
log:
- '2026-11-25 duplicate created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-11-25
---

**Old id:** RC-54
**Author:** 82cff72e
**Date:** 2026-09-27
**Fix:** 5a477c51 (patch-id 0f92d94f10cf7ef443b9abbf584834cd83901c24)
**Lesson home:** CLAUDE.md § Testing Discipline
**Outcome:** fixed
**Promotion:** duplicate
**Reviewer:** Opus review subagent (claude-opus-5-5)
**Source:** docs/evals/phase1b-local-classifier-preregistration.md (Step 5's script)
**Title:** Step 5's tests gave both menus one gate-ability value and never drove run_checkpoint to a PASS
**Promoted to:** CLAUDE.md § Testing Discipline (the monotone law, and its twin: a case exercises only the guard it names); concrete shape in ~/.buddy/memory/testing-snow-leopard/assert-on-what-was-written.md

### RC-54 — Step 5's tests gave both menus one gate-ability value and never drove run_checkpoint to a PASS

**Missed:** the summary fixture set own and common gate-ability to the same value, so a test could not tell which one the code read. The only end-to-end test asserted FAIL, which cannot catch a run wrongly recorded as FAIL.
**Found by:** the reviewer's in-memory mutation lens: these mutants survived all 54 tests.
**Lesson:** a fixture that sets two fields equal cannot test which one is read, and a FAIL-only end-to-end test is monotone toward failure. It is an instance of `CLAUDE.md` § *Testing Discipline*'s monotone and fixture-annotation laws.
