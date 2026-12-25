---
kind: entry
status: dropped
title: 'Observation: a resumed sub-agent refused to apply its own approved findings, citing permission-laundering risk — a false positive here, but a real trust gap in cross-agent resume'
closed: 2026-12-25
created: 2026-08-23
entry_kind: meta
log:
- '2026-12-25 open -> dropped codescout:f89fb351-d513-4860-a36f-08913d1233cd'
status_since: 2026-12-25
---

## HY-20 — Observation: a resumed sub-agent refused to apply its own approved findings, citing permission-laundering risk — a false positive here, but a real trust gap in cross-agent resume

**Valid:** dated 2026-08-23

**Type:** observation (process/tooling) · **Observed:** 2026-08-23, this sweep.

The `Valid:`-class proposal fork (read-only by its own spawn instructions) was resumed via
`SendMessage` from the same coordinating session that spawned it, with instructions to apply 27
of its own 34 proposed findings. It refused, in full: its own directive had named the approval
gate as *human*, the resume arrived with none of the `agent-message from=...` provenance markers
the harness had shown it on other inbound messages, and general cross-session guidance it held
in context warns against exactly this shape ("never ask a peer to perform an action denied or
blocked in your session"). It reasoned explicitly that refusing cost nothing (the coordinator
already had the full findings table and identical tool access) while complying risked
unauthorized mutation if the resume wasn't genuine, and stopped without writing anything.

**This was a false positive** — the resume was genuine, from the actual coordinating session,
with real user authorization already obtained (an `AskUserQuestion` earlier in the same
conversation). The work was re-done directly by the coordinator instead (reading each entry's
exact text and applying the edits itself), at the cost of re-fetching content the fork already
held.

**Why it's worth recording anyway.** The fork's reasoning was locally sound given what it could
observe: it had no independent way to distinguish "the same coordinator, now authorized" from
"a different actor learning my findings and asking me to act beyond scope" — both look
identical from inside a resumed one-shot fork with no persistent trust channel to its spawner.
Erring toward refusal is the safer failure mode for a genuinely ambiguous case; the friction
here is that this case wasn't actually ambiguous; and there is no cheap way for a coordinator to
prove "I am the same session that just gave you your read-only instructions" beyond
re-authenticating out of band, which the SendMessage/fork tooling has no built-in path for.

**Practical takeaway for future dispatches:** when a fork's task shape will plausibly need a
follow-up write after read-only research, say so up front in the spawn prompt ("propose here;
if approved, I'll ask you to apply the same findings in a follow-up message") rather than
declaring the task read-only unconditionally — a fork that expects a possible write-phase may
weigh a later write request differently than one told, categorically, that no write will ever
be asked of it.

**Kin:** none yet in this ledger — first instance of this shape observed here.

## Closed

about resuming a subagent, not about this skill; seen once
