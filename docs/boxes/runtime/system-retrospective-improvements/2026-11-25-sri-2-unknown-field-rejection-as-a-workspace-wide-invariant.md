---
kind: entry
status: open
title: 'SRI-2: Unknown-field rejection as a workspace-wide invariant'
created: 2026-11-25
entry_kind: task
log:
- '2026-11-25 open created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-11-25
---

**Old id:** SRI-2
**Task:** Unknown-field rejection invariant + Args enumeration test
**Status:** open
**Notes:** [[ic-15-accepted-parameter-silently-dropped:IC-15]], 15 instances; enumerate the class, don't fix instances

## SRI-2 — Unknown-field rejection as a workspace-wide invariant

**Why:** [[ic-15-accepted-parameter-silently-dropped:IC-15]] (accepted-parameter-silently-dropped) has 15 instances; archetype is `find::Args` lacking `deny_unknown_fields`, returning page 1 as `count: 50`. The SDD lesson "an instance fixed is not a class enumerated" prescribes the fix shape: one deliberate enumeration, settled for good.

**Shape:** `deny_unknown_fields` (or an equivalent unknown-key `corrections` report, per repair-and-continue ADR 2026-07-10) on every tool Args struct, gated by a test that *enumerates* every Args type so a new tool cannot opt out silently.

**Acceptance:** enumeration test lists all Args structs and asserts the invariant; passing a bogus key to any tool yields either a refusal or a `corrections` note — never silence.
