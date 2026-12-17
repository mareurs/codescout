---
kind: entry
status: dropped
title: 'TAXONOMY''s `entry_prefix` tradeoff: one horn is false, the other is not a benefit'
closed: 2026-12-17
created: 2026-09-14
entry_kind: friction
log:
- '2026-12-17 open -> dropped codescout:28c74d07-82b2-4a16-82e4-2beddb82a7ad'
status_since: 2026-12-17
---

## F-1 — TAXONOMY's `entry_prefix` tradeoff: one horn is false, the other is not a benefit

**Observed:** 2026-09-14, creating this log. `docs/TAXONOMY.md` carries a standing
warning asking each new session-log author to *"decide it deliberately before adding
more"* whether to declare `entry_prefix: [F, W]`, and states the tradeoff as: *"declaring
F/W makes them dangling-checked but gives one token many definers; leaving them undeclared
keeps ambiguity."*

**When:** About to create the 20th session log — i.e. standing exactly on the trigger the
warning names. (The warning also records that it said *"One session log"* until 2026-09-13
while thirteen more were added, so it is read only by someone already editing TAXONOMY.)

**Expected (TAXONOMY):** a real tradeoff — declaring buys dangling-checks and costs
definer-multiplicity; declining costs ambiguity and saves definers.

**Got (read from the production path):** in `DefinitionIndex::build`
(`src/librarian/tools/link_scan/resolve.rs`), `active_definers` is populated **only**
inside `for def in &ex.definitions` — the `## F-N — <title>` sections. The separate
declaration loop writes to `known_prefixes` and `declared_by` and never touches
`active_definers`. So:

- **Horn 1 is false as written.** Declaring adds **zero** definers. Definers arrive when
  entries do. Corroborating count at this instant: the 5 session logs that declare nothing
  hold **87** `## F/W-N` sections between them (`release-promotion-session-log.md` alone
  defines 51), and every one is already a definer.
- **Horn 2 is not a benefit either.** Declining does not reduce ambiguity: the ~400
  ambiguous citations the resolver's own doc comment cites (49 of 50 sampled being F/W)
  come from 19 logs each defining `F-1`. Declaring changes none of that.

What declaring *does* do is add a **declarer**, which is what makes `prefix_conflicts`
report the prefix — it fires on `declared_by` ∩ (`active_definers` ≥ 2). But F and W are
already reported: the same doc comment records this, measured 2026-09-02 at six declaring
logs, and 14 declare today. A 15th changes the conflict's membership list, not its
existence.

**Probable cause:** the warning was written when the corpus matched the resolver's older
doc comment (*"Eight session logs define `F-N` and none declares `entry_prefix`"*). Both
the corpus and the guidance moved — `get_guide("tracker-conventions")` now instructs every
ledger author to declare — and the tradeoff sentence was not re-derived against either.

**Workaround / decision taken:** declared `entry_prefix: [F, W]` on this log, deliberately.
At this corpus state the choice is ambiguity-neutral and conflict-neutral, so the only live
term is the write guard, and that argues for declaring. Recorded here rather than in
TAXONOMY because changing that warning is a corpus-policy call over 19 files, not this
log's to make.

**Severity:** low — no tool call fails and nothing reds. Not `med` for exactly that reason.
The cost is a wrong decision: an author weighing horn 1 declines to declare, leaving a
ledger unguarded, to avoid a definer cost that declining does not avoid.

**Status:** mitigated (2026-11-04) — the cheap repair landed: `docs/TAXONOMY.md`'s warning now states the live term (the write guard) and says why both old horns were not the tradeoff, after re-reading `DefinitionIndex::build` (declarations still fill only `known_prefixes`/`declared_by`, never `active_definers`). The mechanism it is owed — a check keyed on the `entry_prefix` declaration at write time — is still unbuilt. Was: open — TAXONOMY's text is unchanged; only this file's own decision is settled.

**Valid:** dated 2026-09-14

**Rests on:** reading `DefinitionIndex::build` and `prefix_conflicts` in
`src/librarian/tools/link_scan/resolve.rs`, not on an observed `link_scan` report — I did
not run one. If the builder's population of `active_definers` ever draws on declarations,
horn 1 becomes true and this entry is void.

**Fix idea / Pointer:** the warning asks for a decision it cannot detect being made. The
mechanism it is owed (§ *Observer Blindness* position 3, which the warning names itself) is
a check keyed on the `entry_prefix` declaration at write time. Until then, the cheap repair
is to correct the tradeoff sentence so the next author weighs the term that is actually
live — the write guard — rather than two that are not.

**Index row:** | F-1 | 2026-09-14 | low | plan-prose | mitigated | TAXONOMY's `entry_prefix` tradeoff: one horn is false, the other is not a benefit |

## Closed

Swept 2026-12-17 (D16). The resolver it reads is gone (no link_scan/resolve.rs, no DefinitionIndex in src); the TAXONOMY warning was corrected on 2026-11-04 (docs/TAXONOMY.md:90-98).
