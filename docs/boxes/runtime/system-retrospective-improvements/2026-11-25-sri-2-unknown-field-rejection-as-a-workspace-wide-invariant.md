---
kind: entry
status: done
title: 'SRI-2: Unknown-field rejection as a workspace-wide invariant'
closed: 2026-12-17
created: 2026-11-25
entry_kind: task
log:
- '2026-11-25 open created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
- '2026-12-17 open -> done codescout:28c74d07-82b2-4a16-82e4-2beddb82a7ad'
status_since: 2026-12-17
---

**Old id:** SRI-2
**Task:** Unknown-field rejection invariant + Args enumeration test
**Status:** open
**Notes:** [[ic-15-accepted-parameter-silently-dropped:IC-15]], 15 instances; enumerate the class, don't fix instances

## SRI-2 — Unknown-field rejection as a workspace-wide invariant

**Why:** [[ic-15-accepted-parameter-silently-dropped:IC-15]] (accepted-parameter-silently-dropped) has 15 instances; archetype is `find::Args` lacking `deny_unknown_fields`, returning page 1 as `count: 50`. The SDD lesson "an instance fixed is not a class enumerated" prescribes the fix shape: one deliberate enumeration, settled for good.

**Shape:** `deny_unknown_fields` (or an equivalent unknown-key `corrections` report, per repair-and-continue ADR 2026-07-10) on every tool Args struct, gated by a test that *enumerates* every Args type so a new tool cannot opt out silently.

**Acceptance:** enumeration test lists all Args structs and asserts the invariant; passing a bogus key to any tool yields either a refusal or a `corrections` note — never silence.

## Closed

Swept 2026-12-17. The invariant holds in another shape: the test every_registered_tool_names_an_unknown_key in src/server/schema_reads_tests.rs sends a bogus key to every registered tool and fails if any stays silent (07fdac3c4), and Tool::call_content in src/tools/core/types.rs names the key in a notice plus corrections (c967ee440). Nested unknown keys are not enumerated.
