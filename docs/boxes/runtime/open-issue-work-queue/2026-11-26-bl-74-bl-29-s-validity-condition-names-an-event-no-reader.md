---
kind: entry
status: done
title: 'BL-74: BL-29''s validity condition names an event no reader can check'
closed: 2026-11-26
created: 2026-11-26
entry_kind: task
log:
- '2026-11-26 done created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-11-26
---

**Old id:** BL-74
**Next:** Nothing owed — [[2026-11-26-bl-29-append-entry-writes-catalog-only-state-so-the:BL-29]]'s own section carries the chain and the re-declaration.
**Phase:** 2
**Status:** done
**Status note:** **done** 2026-09-12 — intent recovered from the record: the condition was a TRANSCRIPTION ARTIFACT, not an open requirement. `0dbfd0ee` shipped majority coverage 2026-08-16; the status line describing what the gate *requires* was transcribed into an event the entry *awaited*, inverting the verb. Re-declared on what is still owed
**Task:** [[2026-11-26-bl-29-append-entry-writes-catalog-only-state-so-the:BL-29]]: its `**Valid:**` conditional names an unobservable event ("until the snapshot gate reaches majority coverage") — the discriminator already existed when the entry was declared, so re-declare on a checkable condition

### BL-74 — BL-29's validity condition names an event no reader can check

`BL-29` declares `**Valid:** conditional — until the snapshot gate reaches majority coverage`, and
that event has no observable.

The discriminator landed at `0dbfd0ee` (2026-08-16), whose subject is *"snapshot drift needs
MAJORITY coverage, not one anchored id"* — `body_keeps_snapshot` in
`src/librarian/catalog/augmentation.rs`, which gates the drift note on the body line-anchoring a
majority of claimed ids. `BL-29` was declared **2026-09-01**, sixteen days later, and says *"the
gate still needs majority coverage"*. Since the discriminator already existed at declaration,
*"reaches majority coverage"* cannot mean *"adopts majority coverage"* — that was already true when
the sentence was written — which leaves no reading a reader can test.

So the entry re-fires `doctor`'s `entry_conditional_past_due` on every run and will forever,
regardless of what the code does.

**RESOLVED 2026-09-12 — done. The intent WAS recoverable, from the commit record rather than from
the entry, and the condition turns out to be a TRANSCRIPTION ARTIFACT.** Four commits, in order:
`0dbfd0ee` (2026-08-16) made the gate require majority coverage — subject *"snapshot drift needs
MAJORITY coverage, not one anchored id"*; `af2508b4` the same day recorded the fix while correcting
`BL-29`'s own false positive on `provenance-subsystem`; `0d101eb8` (2026-08-18) wrote `BL-29`'s
status line *"the gate still needs majority coverage"*, describing what the gate now **requires**;
and `40c53197` (2026-09-01) transcribed that clause into a conditional while declaring decay
classes for thirteen undeclared entries, noting *"its own status line names it"*.

**The transcription inverted the verb.** *Needs* — present tense, what the gate demands of a body
before it will report drift — became *until … reaches*, a future event the entry was waiting on.
That is why no reading could be checked: the event had already happened two days before the
sentence it was copied from was written.

**Re-declared on what is actually owed:** `append_entry` writing the body snapshot itself rather
than reporting it stale. Both write paths currently return `snapshot_missing` / `snapshot_stale`
and leave the body edit to the caller — a warning this very task triggered while closing itself,
which is `BL-29`'s claim demonstrating itself.

**The lesson is about bulk declaration passes, and `40c53197` anticipated it**: it wrote *"the
reasoning is written at the declaration so a later reader can overrule it rather than inherit it as
settled"*. Thirteen entries were declared in one sweep by reading each entry's own prose, which is
the right method and is exactly what carried this one's verb across unexamined. A transcription is
not a judgement, and only the transcriptions are worth re-reading.
