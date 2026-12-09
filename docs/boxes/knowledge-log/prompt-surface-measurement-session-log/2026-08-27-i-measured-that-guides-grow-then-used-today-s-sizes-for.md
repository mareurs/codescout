---
kind: entry
status: done
title: I measured that guides grow, then used today's sizes for historical injections — overstating every byte figure 1.17x
closed: 2026-08-27
created: 2026-08-27
entry_kind: friction
status_since: 2026-08-27
archived: 2026-12-01
---

## F-35 — I measured that guides grow, then used today's sizes for historical injections — overstating every byte figure 1.17x

**Observed:** 2026-08-27, guide-injection use study, corpus-scale delivery census
over 1,705 sessions.

**When:** Computing total delivered guide bytes. I looked up each topic's size on
disk *today* (`wc -c src/prompts/guides/*.md`) and multiplied by its injection
count.

**Expected:** A faithful byte total.

**Got:** A **1.17× overstatement** — 34.4 MB reported against 29.5 MB actually
delivered. Per topic the error is worse and uneven: `tracker-conventions` injections
have a median as-delivered size of **24,836 B against today's 34,333** (ratio 0.72),
`librarian` 17,146 vs 20,545 (0.83). The minimum observed `tracker-conventions`
injection is 10,395 B — the pre-growth size.

Caught by OPUS-5 on its own transcript: *"the byte table overstates old transcripts
~26% … guide mtimes postdate this 2026-07-28 session. Likely systemic."* It was
systemic. SONNET-1 independently reported the same for its 2026-08-25 session
(28,032 B as-injected, not 34,333).

**Probable cause:** This is the part worth keeping. **I had measured the growth
myself, earlier in the same session, and then used current sizes anyway.** The
growth measurement is `W-22`'s third confirming datapoint —
`tracker-conventions` 10,377 → 34,333 B in ten days — and I wrote it up as a
finding roughly an hour before building the byte table. Knowing that a quantity
varies over time did not stop me treating it as a constant, because the two facts
were used for different purposes: growth was *a finding about the corpus*, size was
*a lookup for arithmetic*, and nothing connected them.

**Workaround:** Re-measured the bytes actually present **between the opening and
closing markers** of each injection (`scripts/probe_guide_injection.py`, and
`truebytes.json` in the eval's data dir). Every published figure now uses
as-delivered bytes. The instrument's docstring and its PROBES.md row both name this
trap explicitly, because the naive lookup is the obvious thing to do.

**Severity:** med — corrected before publication, but it touched every byte figure
in the study, and the correct method costs no more than the wrong one.

**Status:** fixed-verified — all figures recomputed; the probe measures inter-marker
bytes by construction, so the mistake is not re-expressible through it.

**Valid:** invariant

The general form — a measurement of a *current* value is not valid for *historical*
events of the same kind — does not decay. The specific ratios are dated 2026-08-27.

**Rests on:** guide files being edited over time while transcripts record what was
delivered at the moment of delivery; any append-only log of a mutable artifact has
this shape.

**Kin:** `W-22` (this log) — whose own evidence supplied the growth figure that
should have prevented this. `reconnaissance-patterns:R-89` — freshness is a
property of the copy that served you; this is its retrospective twin, where the
copy that served the *past* is the one you must reconstruct.

**Index row:** | F-35 | I measured that guides grow, then used today's sizes for historical injections — overstating every byte figure 1.17x | fixed-verified |
