---
kind: entry
status: open
title: 'Transient entries: the agent marks an entry transient by a rule, or learns the rule from the history of the box'
created: 2026-11-28
entry_kind: idea
log:
- '2026-11-28 open created codescout:9cdd7e7e-6106-4e24-ae0b-afe592be19bb'
source: operator request 2026-11-28, claude-plugins session 9cdd7e7e
status_since: 2026-11-28
when: later
---

## Why

Some entries have a short useful life: a release note, a measurement of one release, a per-session trace, a probe result. Today only a manual `close` takes such an entry out of the hot view. They pile up (at 2026-11-28 `hygiene` has 7 hot entries, `prompt-hamsa` 13, and `hot_cap` hides 13 of the 25 hot entries of this ledger).

The operator asked for this idea on 2026-11-28. The word was "tranzitive"; this entry reads it as **transient**: short-lived, leaves the hot view by itself. Correct the reading if the operator meant something else.

## The idea

1. **Mark by rule.** At filing, or at a hygiene sweep, the agent marks an entry `transient` when a stated rule fits (kind, tag, title pattern). The mark carries an expiry rule, for example "leaves the hot view 14 days after the last edit".
2. **Learn the rule.** After some time the agent proposes a rule from the history: which entries of a kind or tag were closed fast and never edited. For a tracker, the traces are the `log:` lines of each entry (`created`, `edited:*`, `closed`, each dated) and the `timeline` verb.
3. **Human gate.** A learned rule is a proposal. The operator approves it before it marks anything, as every finding of `tracker-hygiene` is human-gated.
4. **Transient is not deleted.** At expiry the entry leaves the hot view and goes to an archive status. A reader can still find it with `find --all`.

## What exists today

Read at `codescout` on 2026-11-28:

- The `horizon` readme lists the statuses `open`, `exploring`, `parked` (with `revisit_by`), `adopted`, `dropped`, `superseded`. None is "transient" or "expires".
- The hot view is bounded by a fixed `hot_cap`, not by an entry's expected life.
- Each entry front matter keeps a dated `log:` of its state changes. A rule could read it.
- `codescout box help` lists a `timeline` verb. Not read yet: whether it gives the per-entry durations that a rule needs.
- A search of this ledger for "transient expire close automatically" and "learn rule from history timeline" returned 0 live entries.
- Related, by title only (not read in full): `2026-11-18-project-2-goes-in-steps-and-the-door-records-usage-first` and its step 6 decide from usage over 14 days, so a rule learned from history has one precedent in this ledger.

## What is missing

A `transient` mark and its expiry field, the place where a rule is stored, and a reader of the `log:` history that proposes a rule.

## What would show it wrong

- Entries closed fast because they were trivial, not because they were transient. A learned rule would then hide entries that still matter. Measure first: list entries closed within 14 days and check by hand how many were read again.
- A rule that needs more than the dated `log:` lines. Then the idea needs a second source, and its cost rises.
