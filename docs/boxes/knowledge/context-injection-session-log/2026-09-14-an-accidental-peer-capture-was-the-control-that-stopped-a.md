---
kind: entry
status: done
title: An accidental peer capture was the control that stopped a single-field key from shipping
closed: 2026-09-14
created: 2026-09-14
entry_kind: win
status_since: 2026-09-14
archived: 2026-12-01
---

## W-2 — An accidental peer capture was the control that stopped a single-field key from shipping

**Observed:** 2026-09-14, measuring whether `PreToolUse` payloads can identify a subagent.
I registered the probe hook in `.claude/settings.local.json` — **project**-scoped rather
than profile-scoped — because it is gitignored and does not reach other profiles. That
choice also meant peer sessions in this shared checkout were captured. I noted that at the
time as acceptable noise to be filtered out by `session_id`.

**Pattern:** When probing an identifier that will become a **key**, run the probe in a
universe where a second principal of the same kind can appear. A single-session capture
cannot distinguish *"this field identifies a principal"* from *"this field identifies a
principal within a scope I happened to hold constant."*

**Counterfactual — concrete, because it nearly happened.** Each probe call self-labelled
via its grep pattern, so I could group by `agent_id` and check no label family mixed. Four
subagent groups came out clean. The parent group printed **`MIXED -> agent_id
unreliable`** — because two rows had no `agent_id`: mine, and one from a peer session
running a grep I never issued.

The naive reading of that verdict is *"`agent_id` is not trustworthy."* The true reading is
that **absent `agent_id` means *the parent of some session*, not *the parent*** — two
sessions' parents are indistinguishable under an `agent_id`-only key. Regrouped on
`(session_id, agent_id)`, all six groups pass.

Without the peer's call in the capture, every group would have been clean, the control
would have printed OK, and I would have derived a **single-field key** — correct in every
test I ran and broken the first time two sessions shared a server, which is the normal
state of this checkout. The failure would have surfaced as cross-session guide suppression:
one session's parent marking topics delivered for another's.

The corpus already knew: `agentGuideSnapshotFile(sessionId, agentId)` and
`guideRearmFile(dir, pid, agentId)` in the companion's `lib.mjs` are both composite. I would
have shipped a worse key than the one already in use two directories away.

**Confirming data points:**
1. This session — 10 captured calls; the composite key resolves 6 principals cleanly, the
   single-field key conflates 2.
2. Pending: any future probe of a value destined to become a map key.

**Impact:** high — the defect class is a key that passes every test because the probe held
its discriminating dimension constant. Nothing downstream would have failed loudly.

**Promote-when:** a second probe where an accidental second principal changes the derived
key shape. At 2 datapoints, promote to the reconnaissance skill as: *"When the thing you
are measuring will become a key, the probe must contain at least two of whatever it keys
— otherwise a constant reads as an identifier."*

**Status:** validated — single datapoint, caught before any code was written.

**Valid:** dated 2026-09-14

**Rests on:** the peer capture being a genuine second session rather than an artifact of my
own dispatch — confirmed by `session_id`, which differs from this session's in the raw
capture. Note honestly that this win was **accidental in origin**: I chose project scope
for blast-radius reasons, not to obtain a second principal. The lesson is the one to keep;
the foresight is not mine to claim.

**Index row:** | W-2 | 2026-09-14 | high | probe a would-be KEY in a universe containing two of whatever it keys | a single-field `agent_id` key would have passed every test and conflated two sessions' parents the first time two sessions shared a server | validated |
