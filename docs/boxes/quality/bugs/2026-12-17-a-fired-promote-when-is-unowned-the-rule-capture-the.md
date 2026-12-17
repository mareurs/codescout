---
kind: entry
status: fixed
title: 'A fired promote-when is unowned: the rule ''capture the mechanism before designing another comparison'' was never promoted to CLAUDE.md'
closed: 2026-12-17
created: 2026-12-17
entry_kind: bug
log:
- '2026-12-17 open created codescout:28c74d07-82b2-4a16-82e4-2beddb82a7ad'
- '2026-12-17 open -> fixed codescout:28c74d07-82b2-4a16-82e4-2beddb82a7ad'
severity: low
status_since: 2026-12-17
---

## Observed

W-26 of knowledge-log/prompt-surface-measurement-session-log (2026-08-27) says its promote-when fired (three data points, the third against the author's own report) and that it awaits promotion to CLAUDE.md. Grep on 2026-12-17 of `CLAUDE.md`, `docs/conventions/**` and `src/prompts/**` for the rule found nothing, 112 days later.

## The rule

When an investigation has an axis ("A differs from B") but no mechanism, capture the mechanism (one recorded request, one probe) before designing another comparison. A comparison shows that two groups differ. It never names the knob that separates them.

## Fix direction

Give the rule a home: a section of `docs/conventions/testing-discipline.md` (it is a law about reading a result), with a one-line pointer from CLAUDE.md only if a session that opens no other doc would act wrongly without it. Then close W-26 as `promoted` with the `Promoted to` line.

## Why a bug

Session-log entries with a fired promote-when and no owner are the zombie class the template's `promotion-due` check was built for. This one passed the check by staying `open`.

## Closed

Fixed by 95a4d96f6: the rule is now the last law of docs/conventions/testing-discipline.md in its amended form (F-42), and W-26 is closed promoted with its Promoted to line. The unowned-promote-when class itself (a fired promote-when that stays open) is not detected by promotion-due and is not fixed here.

## Fix provenance

- **SHA:** `95a4d96f66af7fbc31f7ef4b7c8649a09b90d019` (`experiments`)
- **patch-id:** `ad56aa6aecc27e2a7e9991670aaf88329f59c518`
