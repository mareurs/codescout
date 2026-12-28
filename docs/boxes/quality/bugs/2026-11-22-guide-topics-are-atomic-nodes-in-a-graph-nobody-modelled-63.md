---
kind: entry
status: investigating
title: Guide topics are atomic nodes in a graph nobody modelled — 63% of the corpus auto-injected in one session, and three guides already cite sections the API cannot serve
created: 2026-11-22
entry_kind: bug
log:
- '2026-11-22 investigating created codescout:5443bcbc-7b96-44df-a06c-1956269648bb'
- '2026-12-08 edited:severity codescout:7e1e8036-5985-4b9b-8ddd-1812f9cf971c'
severity: med
status_since: 2026-11-22
unverified: 'PARTIALLY SHIPPED, and `open` alone does not say so. Phase 1 (section-grain get_guide) SHIPPED 2026-08-27; the USE probe ran the same day. The DISTRIBUTION probe that directions (b)/(c) were gated on RAN 2026-08-31 -- n=166 sessions, two machines, instrument scripts/probe_guide_section_use.py -- so that gate is SATISFIED. It changed the recommendation: the largest lever is subagent delivery (92.5% of delivered bytes never engaged, 2.3x the main-session waste), orthogonal to BOTH Phase 2 blockers. THREE STRATIFICATION CAVEATS, all measured, none optional when quoting a number: (1) main vs subagent must never be blended -- 45% vs 92%; (2) the sample is COMMIT-MIXED, 84% of it predating the 2026-08-27 section-grain ship, and the apparent 49.0%->34.4% improvement is project MIX, not regime -- codescout-project sessions are flat at 28.0%->27.5% while their share moved 38%->57%; (3) project is the dominant stratifier, ~28% waste in codescout sessions vs ~44-62% elsewhere. Still outstanding: the 17,378 B decomposition and cross-topic shape disambiguation (topic_declaring made `serves:` a cross-topic namespace; no_two_topics_declare_an_overlapping_shape fails the build on the collision, deliberately). Also outstanding and explicitly NOT a measurement: `tracker-conventions is really six topics` is an authoring judgement that needs re-costing before anyone builds on it.'
---

## Symptom

`get_guide(topic)` serves a whole topic body or nothing. Topics are the only unit
of addressing, so a session that needs one section of a guide receives all of it,
and a guide that wants to point at part of a sibling can only point at the whole.

Measured on the corpus, 2026-08-27:

```
error-handling.md                  1,857
project-activation-bootstrap.md    2,594
symbol-navigation.md               3,145
untrusted-content.md               5,317
progressive-disclosure.md          5,669
librarian-runtime.md               9,774
workspace-state.md                10,355
iron-laws-detail.md               11,238
librarian.md                      20,545
tracker-conventions.md            34,333   <- 33% of the corpus, one topic
                                 -------
                                 104,827
```

**In a single working session** (claude-plugins, `f6ae2d77`, 2026-08-26/27) the
auto-inject path delivered `project-activation-bootstrap`, `tracker-conventions`,
`librarian`, `symbol-navigation` and `progressive-disclosure` — **66,286 bytes,
63% of the entire guide corpus** — and `project-activation-bootstrap` fired a
second time after an MCP reconnect. The session consumed perhaps five sections of
it. `tracker-conventions` alone (34 KB) auto-injects on the first `artifact` call
of any session, whatever that call was for.

## The graph already exists — in prose, unresolvable

Measured the same day: **18 `get_guide("...")` citations across 7 of the 10
guides.** They are edges. Nothing reads them.

```
librarian            -> tracker-conventions (x4), librarian-runtime
iron-laws-detail     -> workspace-state (x2), progressive-disclosure, error-handling
workspace-state      -> progressive-disclosure (x2), error-handling
librarian-runtime    -> librarian, tracker-conventions
tracker-conventions  -> librarian, librarian-runtime
progressive-disclosure -> error-handling
symbol-navigation    -> progressive-disclosure
```

**Three of the eighteen already cite a SECTION** — a granularity the tool cannot
serve, written by authors who evidently wanted it:

- `librarian.md:139` — `get_guide("tracker-conventions")` § *One entry format, never two*
- `tracker-conventions.md:604` — `get_guide("librarian-runtime")` § *Trackers as cross-session behavior*
- `workspace-state.md:81` — `get_guide("progressive-disclosure")` § *Path-relative annotation*

A reader following one of those gets the whole sibling and has to find the section
by hand. That is the defect in its cheapest observable form: **the documentation's
own cross-references are more precise than its retrieval API.**

## Counterexample — the same delivery rule, the opposite outcome

Added 2026-08-27 from a concurrent session (`77c6f4ae`) in this checkout, which
volunteered the case that cuts against the framing above. **It is the arm the
measurement was missing, and it changes the claim.**

That session took **six** auto-injected guides on the same rule —
`project-activation-bootstrap`, `progressive-disclosure`, `tracker-conventions`,
`symbol-navigation`, `librarian`, `workspace-state`, each on the first call
touching its topic, none requested. Delivery reproduced exactly.

But `tracker-conventions` **earned its 34,333 bytes there.** Archiving two bug
files, the session used the status vocabulary, the archive trigger, the
SHA-plus-patch-id rule, the citation-sweep grep, the `## PREFIX-N — title`
definition rule, and the write-the-index-row-after rule — six or seven sections,
and at least two *changed what it did* rather than confirming it. The
`--include`-list-is-a-hypothesis warning is why it re-ran a citation sweep with
`include_hidden=true` after a clean zero; the definition rule is why it checked a
heading was `## W-71 — ` rather than merely present.

**Why this matters more than either number.** A single high-delivery /
low-utilisation measurement has no resolving power between two hypotheses:
*the guide is too big*, and *the guide is delivered without regard to whether this
session needs it*. Both predict 63% delivered and five sections used. Only a
second arm separates them — and the second arm shows near-full utilisation under
the identical delivery rule. So the size is not the defect. **The absence of
targeting is.**

One corpus, one delivery rule, two sessions, opposite outcomes. That is an
argument for **addressing**, and specifically an argument against shrinking as a
standalone remedy — see the risk now recorded under (b).

(Method note: this is `claude-plugins:W-4`'s shape — a measurement that returns
the same value under every hypothesis reads exactly like a measurement that
settled something. The original text stated the delivered-vs-used limit honestly
but still led with the byte count, which is the interpretation that limit does not
support.)

## The delivery census exists — 91 sessions, and it corrects both anecdotes

Added 2026-08-27. A peer went looking for the per-session record that would fix
the sampling defect and reported it absent from three locations. It is not absent;
the search had the wrong predicate. `.gitignore:49` names `.codescout/guide_hints/`,
but `src/server.rs:438-439` resolves the real path from the XDG **state** dir:

```rust
let guide_hints_dir = env.guide_hints_dir.clone().or_else(|| {
    crate::util::fs::per_user_state_dir().map(|d| d.join("codescout").join("guide_hints"))
});
```

`~/.local/state/codescout/guide_hints/` — not `~/.cache`, not `~/.local/share`.
**91 session ledgers, 2026-08-18 to 2026-08-27.** The keyed tier is live and the
`workspace-state` guide's persistence claim is accurate on this machine.

### What 91 sessions say about delivery

| topic | sessions | % | bytes | × sessions |
|---|---|---|---|---|
| `project-activation-bootstrap` | 89 | 98% | 2,594 | 230,866 |
| `symbol-navigation` | 56 | 62% | 3,145 | 176,120 |
| `tracker-conventions` | 41 | 45% | 34,333 | **1,407,653** |
| `progressive-disclosure` | 41 | 45% | 5,669 | 232,429 |
| `librarian` | 41 | 45% | 20,545 | 842,345 |
| `workspace-state` | 13 | 14% | 10,355 | 134,615 |
| `error-handling` | 1 | 1% | 1,857 | 1,857 |
| `iron-laws-detail` | **0** | 0% | 11,238 | 0 |
| `librarian-runtime` | **0** | 0% | 9,774 | 0 |
| `untrusted-content` | **0** | 0% | 5,317 | 0 |

≈ **3.0 MB of guide text auto-delivered across 91 sessions.**
`tracker-conventions` is **46.5%** of every guide byte ever auto-delivered here;
with `librarian` it is **74.4%**.

### Three findings the anecdotes could not reach

**1. Three topics have never auto-injected — 26,329 bytes, 25% of the corpus.**
And the most telling of them is `librarian-runtime`, the topic `librarian.md:407`
split out by hand *specifically to keep the parent lean*. That split moved 9,774
bytes behind an edge, and in 91 sessions **nothing has ever followed it.** The
hand-split did not redistribute the cost; it made a quarter of the guide
unreachable by the delivery path while leaving the parent's 20 KB intact. This is
direction (b)'s outcome, already run as an experiment, now with a result.

**2. Both anecdotes in this issue are atypical, in the same direction.** Topics
per session: median **2** (38 of 91 sessions received exactly two). The filing
session received 5 — top 24%. The counterexample session received 6 — top 11%.
**Two sessions that found each other interesting were both guide-heavy outliers**,
which is exactly the selection defect `Not yet done` warned about, now measured
rather than suspected. Neither arm was representative; the disagreement between
them was real but it was a disagreement between two tails.

**3. The 63% headline was itself unrepresentative.** The typical session receives
two topics, most often `project-activation-bootstrap` (2.6 KB) plus one other.
The median session's guide burden is small. The cost is concentrated, not diffuse
— which sharpens the case for targeting `tracker-conventions` and `librarian`
specifically, and weakens any argument about the corpus as a whole.

### What this census is NOT

**It measures delivery, never use.** The delivered-is-not-used limit stands
entirely; nothing here says whether any of those 3.0 MB were read. It resolves the
sampling defect for the delivery half only.

And it is a floor, not a history. The ledger is live dedup state with **five**
deletion paths, not an audit log: `persist()` **deletes the file** when the map
empties (deliberately — an empty ledger lacks `SESSION_OPENING_GUIDE`, so the
opener re-fires), `gc()` prunes ledgers idle past `GC_MAX_IDLE_DAYS = 35`,
`clear()` and `rekey()` forget every topic, and `expire_idle()` drops topics past
TTL. So 91 is *sessions whose ledger survived*, biased toward the recent and the
non-empty. Real counts are higher and the true denominator is unrecoverable.

## No topic has ever arrived by citation — which decides the proposal

Added 2026-08-27, from the same peer, verified independently against the ledgers.

### The bundle (confirmed, exact)

`tracker-conventions` and `librarian` are not two costs. Measured over 91:
**38 sessions have both**, 3 have `tracker-conventions` alone, 3 have `librarian`
alone, 47 have neither. By comparison `progressive-disclosure` differs from
`librarian` in 24 sessions, so it is genuinely independent. They arrive by
*different* calls — one session had `artifact(find)` pull `tracker-conventions`
and `artifact_event` pull `librarian` — which is why targeting either alone leaves
the other arriving whole. **54,878 bytes is the real atom for a session that
touches the artifact family.**

### The delivery observation

`error-handling` is 1 of 91. It is the most heavily *pointed-at* topic in the
corpus:

- `server_instructions` — in every main agent's system prompt: *"error-handling —
  RecoverableError vs anyhow::bail"*
- `CLAUDE.md:241` — *"Full error decision tree: `get_guide("error-handling")`"*
- **three guides cite it, two of which auto-inject**: `progressive-disclosure:116`
  (delivered to 41 sessions), `workspace-state:158` (13), `iron-laws-detail:228` (0)
- eight plans/specs and a tracker cite it

So in at least 41 sessions the pointer was *already in context*, inside a body the
substrate had just delivered. One session in 91 fetched it.

`iron-laws-detail` is the same shape at 0 — advertised in `server_instructions`,
applies to every session using these tools, never fetched.

### What this does and does not establish

**Name the confound, because it is real and it is the same shape this issue keeps
catching.** A low count is equally consistent with *citations are not followed*
and with *most sessions did not need that topic*. `error-handling` is about this
repo's Rust conventions, and an unknown share of the 91 are sessions in other
repos with no reason to want it. Need is unmeasured, varies by topic, and the
ledger cannot see it. **So "agents ignore citations" is NOT established here**, and
anyone quoting the 1/91 as proof of that is doing what the 63% headline did.

What *is* established needs no assumption about need, because it is a statement
about observed paths rather than about intent:

> **Every topic that reaches sessions reaches them by auto-injection. No topic has
> ever reached sessions by citation.** Six topics auto-inject and land in 13-89
> sessions each. Four do not auto-inject and land in 0, 0, 0 and 1. The split is
> bimodal with a 13× gap and nothing in between.

Whether the citation path fails because unneeded or because unfollowed, **it has
not demonstrated delivery in 91 sessions**, and no proposal should assume it will.

### Consequence — direction (a) is reframed, (c) is promoted

This is the row that answers any proposal ending *"and agents will call the
sections they need."* Rewriting the directions accordingly:

- **(a) section addressing is still worth doing, but NOT as a delivery fix.** Its
  value is precision *for the auto-inject path* — letting the substrate deliver
  the right section — not enabling callers to fetch what they need. Framed the
  latter way it inherits the 0/0/0/1 track record. The three `§` citations
  resolving is a legibility win, not a delivery win.
- **(c) declaring the edges is the load-bearing one**, and it must be traversed
  **by the substrate, not by the model**. An edge only a reader can follow is
  exactly what `librarian.md:407` already is, and that edge has been followed 0
  times in 91 sessions. Edges have to be something the auto-inject path walks.
- **(b) remains contraindicated**, now for a second independent reason: splitting
  produces edges, and edges are not a delivery mechanism here.

## Phase 1 SHIPPED — 2026-08-27, branch `sdd/get-guide-section-grain`

The proposal this file frames is implemented for one topic. Spec:
`docs/superpowers/specs/2026-08-27-get-guide-section-grain-design.md`. Plan:
`docs/superpowers/plans/2026-08-27-get-guide-section-grain.md`. 25 commits, ten tasks, each
reviewed; final whole-branch review clean.

**What shipped.** The section is now the unit of delivery, selected by declarations the
guide markdown carries: `<!-- serves: artifact.append_entry -->` under a heading declares
which call shapes it answers, `<!-- requires: … -->` pulls in a section whose context it
depends on. `Tool::selector_key(&input)` projects a call shape *before* `call()` consumes
the input — the plumbing change that makes intent visible at all, and which this file's
§ *Symptom* could only work around by reading the response. `GuideLedger` dedups at
`topic#heading`. An unmatched shape gets the topic preamble plus a `get_guide` pointer,
never the whole topic and never silence. Five build gates keep the corpus honest.

**Result, against the spec's falsifiable prediction:**

| | predicted | measured |
|---|---|---|
| `librarian` p50 draw | ~10,000 B | **11,946 B** |
| direction | down | ✅ down, **42%** from 20,545 B |
| injection count | up | ✅ up — 6 slices where there was 1 dump |

**The magnitude prediction missed by ~20%** and is recorded as a miss. Direction and count
landed. A committed 12,000 B ceiling gates it, with a **54 B margin** — the corpus is at
capacity, and repairing the reachability gate is what revealed that (see below).

**Phase 1 containment held.** Only `librarian` declares; the other nine topics are
byte-identical, proven by full-`format!`-string equality rather than a `contains()`.

**What this does NOT close.** The 44.4% `contradicted` rate — guidance that arrives and is
then violated — is untouched, and was declared out of scope in the spec. That is an
enforcement problem, not a grain problem. Phases 2 (`tracker-conventions`, blocked on
decomposing a 17,378 B section) and 3 (the remaining eight topics, including the four with
zero auto-injections) are unstarted. **Status stays `open`.**

**One finding worth carrying forward.** Fixing a reachability gate that could not fail
exposed two sections no call shape can reach — and making either reachable was
*arithmetically impossible* at a 54 B margin. The broken gate had been concealing that the
corpus was already at capacity. Both were waived with reasons naming the byte constraint
and the remedy rather than narrowing more guide content; the narrowing pass had already
spent a concrete example out of the guide to buy 385 B. Recorded in
`docs/trackers/archive/sdd-ruling-log-2026-11-24.md`.

## Phase 1.5 — 2026-08-31: two defects in the shipped mechanism, and a second blocker on Phase 2

Phase 1 shipped section-grain delivery for `librarian`. Using it in anger found two defects
**in the mechanism itself**, both fixed the same day, and one of them adds a precondition to
Phase 2 that did not exist when this file was written.

**Defect 1 — a declared section can be unreachable, because the TOPIC is chosen first.**
`serves:` selects sections *within* a topic. The topic is selected earlier and separately by
`Tool::relevant_guide_topic`, a heuristic over the RESULT, and nothing reconciled the two. So
`librarian.md` § *doctor repairs* declared `librarian.doctor`, matched its selector, passed
every gate — and could not be delivered at all, because every `doctor` scan of a real catalog
names tracker paths and routed the call to `tracker-conventions`. Measured live: **39,106 B of
the wrong topic displacing the 1,490 B written for that call — a 26x overshoot**, with the
declaring topic never consulted. Two of Phase 1's own tests were already routing *around* this,
putting fixtures under `docs/specs/` with the comment that a `docs/trackers/` path "would starve
both calls of a section-grain hint".

Fixed at `50590b6c` (patch-id `13b643673b57831244a5ed63a5dce0bf1d43a965`) as a **fallthrough**,
not a precedence flip: the result heuristic still goes first, because it encodes what the call
*touched*, which no unqualified `serves:` shape expresses. "Declaration beats content" was
implemented as an experiment and fails
`an_artifact_call_naming_a_tracker_path_delivers_the_tracker_guide`, reverting `32736ca0`. Full
record: `docs/issues/archive/2026-08-31-a-served-section-can-be-unreachable-via-topic-routing.md`.

**Defect 2 — the ledger charged calls that delivered nothing.** `guide_blocks_for` used
`GuideLedger::insert` as its already-sent *test*, and `insert` refreshes the stamp and persists
on repeats. An all-sections-already-sent call therefore wrote once per matched section and
returned empty. Fixed at `8364e472` with `contains`-then-`insert`. The harms split by tier and
neither tier paid both: identified sessions carry `idle_ttl: None`, so their stamps are never
read for expiry; anonymous sessions carry `path: None`, so `persist` returns early.

### Phase 2 now has a SECOND blocker, independent of the 17,378 B one

The fix introduced `GuideIndex::topic_declaring`, a corpus-wide lookup from call shape to
declaring topic. That makes `serves:` a **cross-topic** namespace for the first time.
`librarian.md` declares nearly every librarian and artifact shape, so the moment
`tracker-conventions` declares `artifact.create` or `artifact.append_entry` the two collide, and
`topic_declaring` would resolve it by `BTreeMap` order — alphabetically, silently.
`no_two_topics_declare_an_overlapping_shape` fails the build on exactly that, deliberately, and
will fire on the first naive Phase 2 attempt.

So Phase 2 is blocked on two independent things: **decomposing the 17,378 B section** (size),
and **cross-topic shape disambiguation** (addressing). This section adds the second.

The resolution is already expressible, and may be worth more than the unblocking. `Shape`
carries a `path_contains` field, so `serves: artifact.create path~docs/trackers/` states
declaratively, at section grain, exactly what `names_tracker_path` states imperatively at topic
grain. Two things must land with it: a **specificity rule** in `topic_declaring` (a
`path~`-qualified shape beats an unqualified one — the same "more specific wins" principle the
fallthrough already encodes), and widening the ambiguity gate to model `path_contains`, which
today over-approximates and would flag that pair. Done together, Phase 2 could **retire**
`names_tracker_path` rather than work around it — which would also close Defect 1's residual.

**Residual, unchanged by the fix.** A session's *first* tracker-path-naming librarian call still
ships `tracker-conventions` whole. Reachability was fixed; cost was not. And **9 of the 10
topics still declare nothing** — only `librarian.md` carries `serves:`, 13 declarations — so any
call routing to one of the nine pays its full body. Phase 1's containment property and the shape
of what is left to do are the same fact.
## The DISTRIBUTION probe ran — 2026-08-31, n=166 sessions, two machines

Directions (b) and (c) were gated on this, because the sessions measured before were
selected by talking to each other. It has now run under a stated rule, on a second
observer, and **it changes the recommendation**.

Instrument: `scripts/probe_guide_section_use.py` (PROBES.md row names its blind spots).
It counts **section-attributable mechanism activity after delivery** — `artifact*` /
`librarian*` calls whose *structural* input matches what a section governs. That is
**relevance, not causation**, and it is asymmetric on purpose: a section with zero
activity certainly was not used, while a section with activity merely might have been.
**Every conclusion below runs in the zero direction.**

### The 2026-08-27 frame could not be re-read, and that is a finding

**76 of its 106 `tracker-conventions` sessions were gone from disk within four days**, and
the attrition is severely structured: 4.8% survival in `.claude` against 71.1% in
`.claude-sdd`, with the guide-heavy tail preferentially dead (max 21 injections among the
gone, max 8 among survivors). **9 of the 10 scored transcripts are gone**, and the
survivor received zero injections of this topic — so the calibration overlap is empty and
PROBES rule 1 cannot be satisfied against that study. Drawing from the survivors would
have run cleanly and returned a ~90%-one-profile convenience sample. This is a fresh
frame reported as its own period, never a continuation.

### Result — main sessions (n=79 across both machines)

| section | bytes | % of topic | laptop | desktop | **both** |
|---|---|---|---|---|---|
| Entry-level standard | 17,323 | 44.6% | 56% | 61% | **59%** |
| Bug files | 11,319 | 29.1% | 56% | 61% | **59%** |
| Declaring an augmentation | 4,098 | 10.5% | 33% | 21% | **24%** |
| Cross-linking | 2,086 | 5.4% | 39% | 48% | **46%** |
| **Querying with the librarian** | **1,965** | **5.1%** | **89%** | **82%** | **84%** |
| Tracker artifacts | 1,416 | 3.6% | 50% | 49% | **49%** |

**Never engaged: 45.2% of delivered bytes** (laptop 47.1%, desktop 44.6%). Median session
engages 4 of 6 sections; 9 of 79 engage none.

**The size ranking and the use ranking are inverted.** The most-engaged section is the
second-smallest — 1,965 B, 5.1% of the topic, engaged by 84% — while the two giants
carrying 73.7% of the bytes are engaged by 59%. Any decomposition argument reasoning from
size alone would target the wrong section first.

### Result — subagents (n=87) are a different population, and the biggest lever

**92.5% of delivered bytes never engaged** (laptop 90.1%, desktop 93.5%). Median 1 of 6
sections; **38 of 87 engage nothing at all**; `Cross-linking` is engaged by zero.

Subagents are **half the population** and their waste is **2.3× the main-session waste**
— 3.13 MB of 4.52 MB total across this corpus. **And that lever is orthogonal to both
Phase 2 blockers**: not injecting (or minimally injecting) `tracker-conventions` into
subagent sessions needs no decomposition and no cross-topic addressing. Iron Law 6
already assigns briefing to the parent, so the guidance path exists.

### What it decides

1. **Do the subagent lever first.** Largest saving, no blocker, no new mechanism.
2. **`Querying with the librarian` is the section worth serving at section grain** — 84%
   engagement for 5.1% of the bytes. And it is exactly the collision case: verified live
   this session, `librarian.md` declares `<!-- serves: artifact.find -->` and
   `<!-- serves: artifact.get, artifact.create -->`, which are the very shapes that
   section governs. So the highest-value section to serve is the one that most needs the
   `path~` specificity rule — the two findings meet on the same fix.
3. **Decomposing `Entry-level standard` is NOT the first move.** It is the biggest
   section, but at 59% engagement it is neither the least-used nor the best return.

### What this is not

Section grain still flatters — the 08-27 study measured ~0.06 utilisation at *subsection*
grain against 0.469 at section grain, and nothing here reaches inside a section. A 17 KB
section scored "engaged" on one `append_entry` call is credited whole. So **45.2% is a
floor on main-session waste**, not an estimate of it.

And a near-miss worth recording: blending the two populations gives 71.7% never-engaged,
which matches the 08-27 study's 71% for this topic almost exactly and reads as a striking
cross-instrument convergence. It is not one — split, the populations are 45% and 92%, and
the agreement is an artifact of the mix. The blend was checked only because the project
breakdown looked odd.
### The headline is a BLEND across a regime change — stratify before quoting it

Checked because the sample spans our own refactors: section-grain delivery shipped
**2026-08-27** and the routing/ledger fixes landed **2026-08-31**, so these sessions were
injected by at least three mechanism versions. Dating them by the transcript's own first
`timestamp` (never mtime — a copied corpus need not preserve it): **140 of 166 sessions,
84%, predate the section-grain ship**, and only 2 are from today.

Main sessions, split at 2026-08-27:

| slice | n | never engaged |
|---|---|---|
| pre-2026-08-27 | 58 | 49.0% |
| post-2026-08-27 | 21 | **34.4%** |

That looks like the mechanism working. **It is not.** Holding project constant:

| stratum | pre | post |
|---|---|---|
| codescout-project sessions | 28.0% (n=22) | **27.5%** (n=12) |
| non-codescout sessions | 61.9% (n=36) | 43.7% (n=9) |

The codescout stratum is **flat**; what moved was the *mix* — codescout's share of main
sessions went **38% → 57%**. A 15-point aggregate shift over a 0.5-point within-stratum
one: Simpson's paradox, and quoting either single number without the other misleads.

**The mechanical prediction agrees, which is what makes this more than a caveat.**
`tracker-conventions` declares **no** `serves:` sections — only `librarian.md` carries them
— so section-grain delivery never changed *this topic's* delivery in any regime. It has
always arrived whole. Prediction from the code and measurement from the data now say the
same thing, and that is stronger evidence than either alone.

**What the check actually bought: a confound that matters more than the one it tested
for.** Project drives far more variance than time. Waste is ~28% in codescout-development
sessions and ~44–62% elsewhere — the guide is most wasted exactly where the librarian is
least used. That is a third lever, independent of both Phase 2 blockers and of the
subagent one, and it says any evaluation of a decomposition must be stratified by project
or it will measure our own workload back at us.

`--split-at` is now in the instrument and prints this stratification warning with the
numbers, so the next reader cannot take a period difference for a regime effect.
## Measured — USE, 2026-08-27 (the probe `Not yet done` asked for)

This section answers the question the rest of the file could only frame: delivery
was measured, use never was. **n = 81 injections across 10 sessions**, plus a
corpus-scale delivery census at n = 1,705 unique sessions.

Raw data, rubric and per-session results:
`docs/evals/data/2026-08-27-guide-injection/` (10 agent result JSONs,
`corpus-frame.json`, `truebytes.json`, `rubric-BRIEF.md`).
Reusable instrument: `docs/boxes/quality/probes/files/2026-11-26-how-many-bytes-of-guide-does-auto-injection-push-per-session/probe_guide_injection.py` (PROBES.md row names its
blind spots).

### Was it used

| class | n | share |
|---|---|---|
| `U0_UNUSED` | 54 | **66.7%** |
| `U2_PRESCRIBED_CALL` | 20 | 24.7% |
| `U3_CITED` | 7 | 8.6% |
| `U1_ECHO` | 0 | 0.0% |
| **`contradicted`** | 36 | **44.4%** |

`contradicted` = the session violated a rule of the guide that had just arrived.
Specific, not impressionistic: `pytest … | tail -N` ten times after
`progressive-disclosure`; native `Read("@tool_…")` — that guide's own named
anti-pattern — seven turns after it landed; hand-written `| F-1 |` row tables 114
turns after `librarian`'s *"don't hand-maintain the table"* section.

### How much of it was used

**15.5% at section grain, and that is an UPPER BOUND. Median per-injection
utilisation is 0.0%.**

| topic | injected | in touched sections | **never touched** | util |
|---|---|---|---|---|
| `tracker-conventions` | 274,664 B | 80,211 B | **71%** | 29.2% |
| `librarian` | 205,450 B | 11,429 B | **94%** | 5.6% |
| `project-activation-bootstrap` | 108,948 B | — | — | 8.3% |
| `progressive-disclosure` | 85,035 B | — | — | 8.4% |
| `symbol-navigation` | 12,580 B | 1,032 B | 92% | 8.2% |

Section grain flatters badly. Two agents quantified it independently: a 10 KB
`Bug files` section credited on ~15 lines of contact with six of seven sections
never touched; and one clean win scoring 0.469 at section grain and **~0.06 at
subsection grain**. True utilisation is low single digits.

### Was it at the right time

- **89% genuinely late**, median **320 turns** after the session's first contact
  with the class that guide governs.
- **51% `TRIGGER_ONLY`** — the governed class never recurs after the injection.
  The guide arrives for a call already made.
- Only **11%** arrived at first contact.

(The literal `LATE` verdict in the raw results is degenerate — the trigger's
`tool_use` precedes its `tool_result` by one turn, so the inequality is true by
construction. The figures above use the corrected rule
`gap = turn_index − first_opportunity_turn`, late iff `gap > 1`.)

### Share of context

Median **14.0%** of a session's readable content is auto-injected guide text
(range 5.9% – 25.2%).

### Delivery at corpus scale (n = 1,705 unique sessions)

Today's clean figure — post-fix, no `/mcp`, no compaction, n=33:
**31,899 B per session, median 3 injections, 8% duplicate.**

- Duplication is largely SOLVED: 80% of delivered bytes were repeats pre-fix,
  **8% post-fix**. The dominant mechanism was the known, fixed
  `workspace(activate)` ledger clear
  (`docs/issues/archive/2026-08-19-mcp-reconnect-leaves-rendezvous-inactive-so-activate-clears-the-ledger.md`).
  Sessions running the `cargo rb` → `/mcp` rebuild loop are 34% of main sessions
  but carried 81% of all delivered bytes — a development artifact, excluded.
- **Four topics have 0 auto-injections across 1,705 sessions** —
  `iron-laws-detail`, `librarian-runtime`, `untrusted-content`, `error-handling`:
  **28,186 B, 27% of the corpus**, compiled in and never pushed. (Predicate counts
  auto-injections only, not explicit `get_guide()` fetches — so this agrees with
  the 91-ledger census's `error-handling` 1/91, which was a fetch.)
- Largest single trigger pair: `project-activation-bootstrap` ← `workspace`, 1,722.

### Limits — none of these are hedges, all were measured

1. **Thinking text was unavailable for this study's transcripts — but that was a
   fixable defect, not model behaviour, and it is now fixed.** All 10 sampled
   transcripts store `thinking` signature-only (1,185 blocks, all zero-length), and
   Langfuse showed the same at the time (150 observations, 39 thinking blocks, 0
   non-empty). **Cause, found 2026-08-27 (`llm-proxy:6f3cb62`): two request-side
   settings, either sufficient alone** — Claude Code sends `anthropic-beta:
   redact-thinking-2026-02-12` (a client-side terminal-UI choice, not an Anthropic
   restriction), and `thinking: {"type": "adaptive"}` with no `display` key, which
   several current models default to `"omitted"`. With the beta stripped and
   `display=summarized` set, live traces carry readable thinking on both
   `claude-opus-5` (mean 1,188 chars) and `claude-sonnet-5` (mean 316), **and CC's
   own JSONL began carrying it within minutes** — so the transcript redaction was
   downstream of the same cause.

   **For these results:** `U1_ECHO` and `U3_CITED` are floors, so **66.7%
   `U0_UNUSED` is an UPPER BOUND on non-use**. `U2_PRESCRIBED_CALL` and
   `contradicted` read tool calls and are unaffected — which is why the two
   decision-relevant numbers rest entirely on behaviour.

   **For a re-run:** thinking is now visible in both instruments, so a repeat of
   this study can measure what this one could not. That is the single highest-value
   change to the method, and it costs nothing but re-running it.

   *(An earlier version of this section concluded the absence was irreducible
   Anthropic behaviour. That was wrong. The error: a proxy has a request side and a
   response side; only the response side was verified, and the whole component was
   then treated as excluded. Recorded as `prompt-surface-measurement-session-log:F-37`.)*

2. Section-grain utilisation overstates. Two independent subsection-grain estimates
   put the real figure at low single digits.

3. Half the sampled sessions predate the 2026-08-19 ledger fix. Post-fix the
   contradiction rate falls 76% → 12% and utilisation rises 5.8% → 20.1%.

4. n = 10 sessions, deterministic hash draw from 128 eligible main sessions; the
   draw's topic mix was checked against the population's before any analysis.

5. One session (OPUS-1) is confounded — it edited `tracker-conventions.md` and
   rebuilt the binary mid-session, so two of its citations are
   guide-as-rebuild-evidence rather than guidance.
### What this decides

- **(b) splitting stays contraindicated, now for a third reason.** 51%
  `TRIGGER_ONLY` means most injections have no follow-on call in which a caller
  could request a missing fragment.
- **More bytes cannot fix compliance.** 44% contradicted is delivery landing and
  being violated anyway.
- **`librarian` is the pilot target**: 5.6% utilisation, 94% of bytes never
  touched, and in normal sessions it arrives ALONE in 35 of 93 versus bundled with
  `tracker-conventions` in 18 — so it can be addressed without touching the other.
  (This qualifies § *The bundle (confirmed, exact)* above, whose 38/91 co-occurrence
  was measured on a ledger population dominated by dev sessions.)
- **`symbol-navigation` is the existence proof to generalise.** 3,145 B landed on
  a turn-29 result; the agent's very next symbols call adopted the guide's verbatim
  `name_path=` form — absent from the prior 30 turns — and held it for 15 of the
  remaining 21 calls. Small and targeted is adopted immediately; large and general
  is not.
## Root cause

Bodies are `include_str!`'d and dispatched by a hardcoded match on topic name:

- `src/prompts/mod.rs:503-513` — one arm per topic in `topic_body`
- `src/server.rs:1486` — `librarian.md` embedded a second time for `static_doc_sources`
- `src/prompts/mod.rs:1629` — the test `guide_topics_have_bodies` enforces the arm

So the topic name is simultaneously the file name, the cache key, the API surface,
and the only addressable unit. Adding a topic means editing Rust and rebuilding;
splitting one means renaming the API. Consequences worth stating plainly:

- **Granularity is frozen at whatever the file happens to contain.** `tracker-conventions`
  is really about six topics (bug files, tracker frontmatter, ledger declaration,
  entry ids, citations, compaction/archival) that grew into one file.
- **`R-89` applies twice.** Guides are fixed at build time and again at process
  start, so a long-lived MCP session serves a stale body after any rebuild.
- **Auto-inject is all-or-nothing per topic**, and it is the dominant delivery
  path — the 66 KB above arrived unbidden, not through explicit `get_guide` calls.

## Proposal — model the guides as a graph

This mirrors work happening on the `claude-plugins` side for buddy specialists,
where the same shape was found: a real schema, a latent edge set, and composition
expressed only in prose. That design settled on **primary + advisors** — one node
owns the voice and output contract, others contribute subordinate sections via a
projection rule — deliberately generalising the one composition primitive that
already worked (`_<lens>.md` addenda) rather than inventing merge semantics.

**That design explicitly scoped guides OUT as reference-only**, on the grounds
that they are compiled into this binary and served atomically. The buddy graph can
route *to* a guide; it cannot slice one. This issue is the codescout half, and it
is a prerequisite for the guide corpus ever participating in that composition.

Three directions, in increasing cost. They are not exclusive — (a) is a
prerequisite for the others and worth doing alone.

### (a) Make sections addressable — no restructuring

Add an optional `section` parameter: `get_guide(topic, section="Entry ids")`,
resolving against the body's headings the way `read_markdown` already does for
files. Nothing moves; the match arm stays; the three section-qualified citations
above start resolving. Cheapest real progress, and it converts the prose `§` into
something a caller can act on.

Open question: whether the auto-inject path can pick a section, which requires a
trigger to say what it is *about*, not merely that it fired.

### (b) Split the oversized topics

`tracker-conventions` (34 KB) and `librarian` (20 KB) are 52% of the corpus
between them. Splitting them into the topics they already contain shrinks the
atom without changing the mechanism.

**Do not do this before (a), and possibly not at all.** The counterexample above
is a session that used six or seven sections of `tracker-conventions` in one
sitting. Auto-inject fires on *the first call that touches a topic* — so after a
split, that session receives whichever fragment its first `artifact()` call maps
to, and must then know that five more exist and request them by name. **Splitting
without addressing does not reduce cost; it moves the cost onto the caller and
converts a silent over-delivery into a silent under-delivery**, which is the worse
failure because nothing in the transcript shows what was missing.

The precedent is already in the corpus and it is not encouraging.
`librarian.md:407` ends by routing to `get_guide("librarian-runtime")` — an
operational reference split out by hand, explicitly to keep the parent lean. That
split already happened, and what it produced was **an edge nothing reads**: a
reader who needs both now needs two calls and has to know to make the second. That
is the outcome (b) generalises, absent (c).

Remaining costs if it is done anyway: more match arms, and **every existing
citation of the old topic name breaks** — including shipped prompt surface and
downstream repos' skills. Sequence it after (a) so section addressing serves as
the compatibility shim.
### (c) Declare the edges

Give each guide frontmatter naming its `requires` / `see-also` / `supersedes`
edges, and have the 18 prose citations derive from that rather than restate it.
Enables: "pull this topic and its prerequisites", a lint for dangling topic
references, and a graph a router could traverse. This is the piece that makes the
corpus composable rather than merely sliceable.

## Explicitly NOT proposed

- **Moving bodies out of the binary.** Considered and rejected for now on the
  claude-plugins side: `include_str!` is what makes a guide always present with no
  install step, and that property is worth more than rebuild-free editing. The
  staleness it causes is `R-89`'s problem, not this one's.
- **A resolver that assembles guides into one payload.** The buddy design chose
  no-resolver on YAGNI grounds — load the pieces, let the model compose. Same
  reasoning applies here until something proves it insufficient.

## Not yet done

The 63% figure measures what was **delivered**, not what was **used** — stated as
a limit when this was filed, and now partly answered from the other direction by
the counterexample above, which supplies a high-utilisation arm under the same
delivery rule. Together they establish that utilisation *varies by session*, which
is precisely the case for targeting.

**RESOLVED 2026-08-27** — the probe ran; see § *Measured — USE, 2026-08-27* above.
The sampling concern below was addressed by a deterministic hash draw from a
stated eligibility filter, with the draw's topic mix checked against the
population's before analysis. The "`tracker-conventions` is really six topics"
premise remains an authoring judgement, but is now bounded by measurement: six of
its seven sections were never touched in the one session that used it most.

What was still unmeasured when this was written — the **distribution**: two sessions is two points, and
they were selected by being the two that happened to be talking to each other, not
by any sampling rule. Neither is evidence about the typical session. The probe
worth running before (b) or (c) is which sections of `tracker-conventions` are
cited back or acted on across a real sample — and note that the two arms here
would both survive a bad sampling design, so the sample is the thing to get right.

"`tracker-conventions` is really six topics" remains an authoring judgement, not a
measurement. It is the kind of premise that reads as settled because it is stated
by someone who knows the file, and it deserves re-costing before anyone builds on
it.

## Re-verified at HEAD 2026-10-30 (Group F pass) — what holds, what is stale, and the plan

Verified at the bytes in `src/prompts/guides/*.md`, `src/prompts/guide_index.rs` and `src/tools/guide.rs`; nothing was changed and no guide was restructured.

**Stale in this file (do not quote):**

- *"`tracker-conventions` declares no `serves:` sections"* (§ *The headline is a BLEND*, § *Phase 1.5*). It now declares about 30, in the `doc.<action>(path~docs/issues/|docs/trackers/)` form (`tracker-conventions.md` L14-L1071). The Phase 2 blocker "cross-topic shape disambiguation" is therefore resolved: `path_contains` specificity is modelled (`Shape::path_contains`, `guide_index.rs:112`; `ambiguous_across_topics` L722 treats a qualified shape beside an unqualified one as a narrowing, test `a_path_qualified_shape_beside_an_unqualified_one_is_a_narrowing_not_an_ambiguity`). Reachability and size are gated by `tracker_conventions_ships_sections_to_each_shape_that_routes_to_it`, `no_tracker_conventions_section_is_reachable_without_a_result`, `declared_sections_are_within_the_size_cap`, `WRITE_CEILING_APPEND_ENTRY` / `WRITE_CEILING_UPDATE_ENTRY` (`guide_index.rs:291,293`).
- *"9 of the 10 topics declare nothing"* is now 8 of 10: only `librarian.md` and `tracker-conventions.md` carry `serves:` (grep over `src/prompts/guides`; `src/prompts/README.md` mentions the syntax only).

**Still true:**

- `get_guide` takes `topic` only (`src/tools/guide.rs`); there is no `section` parameter, so direction (a)'s explicit addressing was never built. Section grain exists only as server-side auto-inject selection by call shape.
- Section-qualified citations still cannot be followed by a caller: `librarian.md:145`, `:423`, `librarian-runtime.md:133`, `tracker-conventions.md:1068`, `workspace-state.md:89` (five now, was three) write `get_guide("x")` § *Section* and the tool returns the whole topic.
- The citation edges (direction (c)) are still prose; no lint or router reads them.
- `names_tracker_path` still exists (`src/librarian/adapter.rs:708`, used at L591), so Phase 2's stated payoff, retiring it, has not happened.
- Eight topics (error-handling, iron-laws-detail, librarian-runtime, progressive-disclosure, project-activation-bootstrap, symbol-navigation, untrusted-content, workspace-state) still deliver whole.

**Plan (ordered; each step is separately shippable and none needs a restructure):**

1. *Cheapest, closes the file's "cheapest observable form".* Give `get_guide` an optional `section` argument resolving a heading with the same `split_sections` the auto-inject path uses (`guide_index.rs:33`); an unknown heading returns a `RecoverableError` listing the topic's headings. Add a build test that every `get_guide("t") § *H*` citation in the guides resolves to a real heading of `t` (it fails today for any citation whose heading was renamed; run it first to see the true count). Prompt-surface change: follow `src/prompts/README.md`.
2. *Largest lever by the 2026-08-31 probe: subagent delivery* (92.5% of delivered bytes never engaged). Needs the delivery path to know it is serving a subagent; that signal is an open question, so spike it before designing.
3. Extend `serves:` to the next topic by delivered bytes after measuring with `scripts/probe_guide_section_use.py`, stratified by project and by main/subagent as § *The DISTRIBUTION probe* requires. Do not decompose `Entry-level standard` first (59% engagement).
4. Direction (c): derive the citation edges from a declared `requires`/`see-also` and lint dangling ones. Only after 1 shows whether callers use section addressing.

Explicitly not done and not proposed here: splitting topics (still contraindicated, see (b)), moving bodies out of the binary. Status stays `open`; the Phase 2 and `topic_declaring` text above predates the shipped work and the first bullet list is the correction.


## Plan step 1, citation half, landed 2026-10-31 — the lint exists, and the count is 0 dangling of 5

The build test `every_section_citation_in_the_guides_resolves_to_a_heading` (`src/prompts/guide_index.rs`, commit 55bfa87fb on experiments) checks every `get_guide("t") § H` citation in `src/prompts/guides/*.md` against the headings of `t`. A heading resolves by exact match (case-insensitive), else by a prefix of exactly one heading. The run the plan asked for ("run it first to see the true count") found **5 citations and 0 dangling**: `librarian.md:145`, `:423`, `librarian-runtime.md:133`, `tracker-conventions.md:1068`, `workspace-state.md:89`. The earlier worry that "three guides cite sections the API cannot serve" is therefore about the tool, not about broken links: every cited heading exists, but a caller cannot fetch it with `get_guide`.

Two things the first version of the lint got wrong, both caught by mutation-checking on the real corpus:

- It missed 4 of the 5 citations. They are written `` `get_guide("t")` § *H* ``, with a closing backtick between `)` and the section sign. A rename of a cited heading in `librarian-runtime.md` passed the first version. The scanner now accepts the backtick, a test pins the form, and the test asserts `checked >= 5`, so a scanner that loses a citation form fails.
- `Bug files` is cited for the heading `Bug files (docs/issues/)`, so the prefix arm is needed.

Gate green (FMT/CLIPPY/LEAN/DEFAULT/PYTHON_LIGHT = 0) on the tree before the last rebase; the rebase pulled in three docs-only commits.

**Not done, and not decided:** the `section` argument on `get_guide`. It adds schema bytes to `tools/list` on every request of every session, which the tool-surface budget treats as a per-request cost (`src/prompts/README.md`, the `tools/list` entry; gated by `tool_surface_under_budget` and `TOOL_SURFACE_CHAR_BUDGET` in `src/server.rs`; `docs/PROGRESSIVE_DISCOVERABILITY.md` has no such section, so the first version of this line cited the wrong file), so it needs an owner decision. The lint shows only 5 section-qualified citations exist; a caller that holds the guide body can read the heading there. Steps 2 to 4 are untouched.


## Decision 2026-11-01 — no `section` argument on `get_guide` now

The operator asked for a choice. The choice is **not to add `section` now**. Plan steps 2 to 4 stay open.

What the choice rests on, read at the bytes this session:

- **Cost is permanent and gated.** `GetGuide::input_schema` (`src/tools/guide.rs:52`) declares one property, `topic`. A second property adds its name, type and description to `tools/list` on every request of every session. `tool_surface_under_budget` fails the build when the total passes `TOOL_SURFACE_CHAR_BUDGET` (57,688 in `src/server.rs`). Raising it is allowed only with a log entry that says what the bytes bought. The headroom was not measured here.
- **Demand is not shown.** Only 5 section-qualified citations exist, and the lint pins that count. A caller that has the guide body can read the heading there.
- **Order.** Plan step 4 says to derive citation edges only after step 1 shows whether callers use section addressing. Step 1 cannot show that without the argument. The 2026-08-31 probe puts the larger lever in subagent delivery (step 2).

Reopen when one of these happens:

- A usage query shows sessions calling `get_guide` for a whole topic and then using one section, at a rate the DISTRIBUTION probe can state with its stratification.
- Citations of the form `get_guide("t") § H` grow well past 5.
- The measured headroom under `TOOL_SURFACE_CHAR_BUDGET` is larger than the cost of the property, and nothing else claims it.

Nothing was run for this decision and no code changed.


## Measured 2026-11-07 — what subagents were delivered, and layer 1 of whether it was used

Window: sessions that started 2026-10-08 to 2026-11-07 (30 days, capped at the operator's instruction). Transcripts of this machine, profiles `.claude`, `.claude-sdd`, `.claude-kat`. Instruments, both committed: `scripts/census_guide_deliveries.py` (`0f0e943cc`) and `scripts/score_guide_engagement.py` (`c44bb5ff0`), with tests under `tests/`.

**Delivery census** (one row per injected block, real bytes, deduplicated). Two defects of the first version were found by checking it, and both are fixed and tested: markers quoted inside another result (96 rows, 0.2 MB) and the same session present in two or three profile directories (316 of 1,298 subagent transcripts, 23% of subagent bytes).

| who | delivered blocks | bytes | transcripts | bytes per transcript | repeats inside one transcript |
|---|---|---|---|---|---|
| subagent | 3,999 | 20.0 MB | 1,299 | 15.4 KB | 16% of bytes |
| main thread | 3,007 | 10.5 MB | 169 | 62.2 KB | 59% of bytes |

Subagent bytes by topic: `progressive-disclosure` 9.93 MB (whole topic, 791 of 1,299 transcripts), `project-activation-bootstrap` 5.67 MB (whole, 1,296 of 1,299), `symbol-navigation` 3.07 MB (whole, 785), `workspace-state` 0.64 MB (whole), `librarian` 0.49 MB (by section), `tracker-conventions` 0.22 MB (by section). 18.9 of the 20.0 MB are whole-topic deliveries. So the two topics `probe_guide_section_use.py` can measure are under 4% of what subagents receive, and the earlier "92.5% never engaged" figure assumed whole-topic delivery for topics that are now delivered by section; it is an upper bound.

**Layer 1, mechanical predicates** (did the behaviour the guide teaches appear in the next K tool calls?).

| topic | events | K=10 | K=50 |
|---|---|---|---|
| `progressive-disclosure` | 917 | 57% [54-60] | 76% [73-79] |
| `symbol-navigation` | 893 | 48% [45-51] | 68% [65-71] |
| `symbol-navigation`, subagents with a `symbols` call and no delivery | 38 | 50% [35-65] | 63% [47-77] |

The strong evidence is the zeros. Events with no taught behaviour in 50 calls hold 2.34 MB (`progressive-disclosure`, 11.7% of subagent bytes) and 0.98 MB (`symbol-navigation`, 4.9%): at least 3.3 MB, 16.6%, was not used. The rest cannot be judged from this layer.

**Limits, none optional when quoting a number.** (1) Relevance, not causation: a non-zero is an upper bound. (2) The `symbol-navigation` comparison group is not a clean control; those subagents were mostly seeded with the parent's ledger or resumed, so the guide was probably already in context. It shows only that the behaviour is as common without a fresh delivery. (3) `progressive-disclosure` is confounded by the situation: after a buffered result the agent must read the handle anyway, and the response already carries a hint. By trigger, K=10: `run_command` 426 of 638, `grep` 50 of 186, `symbols` 14 of 56. That is an inference from these counts, not a measured cause. (4) 159 events have fewer than 10 calls after the delivery and 859 fewer than 50, so the window is cut by the end of the session. (5) The predicates are the author's and are not yet validated. (6) `project-activation-bootstrap`, `librarian`, `tracker-conventions` and `workspace-state` have no honest mechanical predicate and are not scored. (7) One machine, three profiles. (8) Against `usage.db`: the probe subagent has exactly the two expected deliveries (3,316 B each; `usage.db` says 3,317 B with the leading newline), and the codescout-project total is close but not equal, because the two sources classify main thread and subagent differently.

**Layer 2, as planned before it ran (the result follows below).** A reader judges a stratified sample of events (bootstrap first, then `progressive-disclosure` triggered by `grep` or `symbols`) and validates the predicates, with a shuffled-pairing negative control. It needs model calls and a budget; neither is set. Recorded for the split of sections: the data point to cut is the whole-topic delivery, not the sectioned topics.


### Layer 2 result, one reader only (2026-11-07)

264 packets: 240 real and 24 shuffled controls (a block paired with another event's continuation), 60 per stratum. Reader A was Haiku 5.5. It read each delivered guide and the next 10 calls (tool results cut at 300 chars, other fields at 600), under rubric v2, which says that generic good practice does not count as use. Tooling: `scripts/build_reader_packets.py`, `scripts/judge_guide_use.py` (commit `a9d8a94ad`). Cost: 11 reader runs, 1.62M subagent tokens (about 148K per run of 24 packets, against the 2.1M-for-two-readers estimate that assumed about 4K per packet and ignored context growth), plus about 0.41M for four calibration runs. The labels and packets are in the session scratchpad, not committed: they hold text from other projects.

**What the labels are worth (controls first).** A control should be labelled `NOT_USED`. Called used, any kind: 7 of 24 (29%): progressive-disclosure 4 of 12, symbol-navigation 3 of 6, bootstrap 0 of 6. Called `USED_EXPLICIT`: 1 of 24 (4%, all in progressive-disclosure, 1 of 12). The 24 controls leave a wide interval (1 of 24: about 1% to 20% at 95%). Under rubric v1 the calibration shard called 3 of 4 bootstrap controls used, on generic verification; v2 removed that for bootstrap. So `USED_PLAUSIBLE` is not evidence of use for progressive-disclosure or symbol-navigation, and `USED_EXPLICIT` is the only label that stands.

**Layer-1 predicate against the reader** (reader said used, any kind, K=10): progressive-disclosure predicate yes 51 of 60, no 4 of 60; symbol-navigation predicate yes 17 of 30, no 2 of 30. They agree in direction.

**Reader rate on real packets, weighted to the population** (strata with a predicate were sampled half yes, half no; weights are the layer-1 shares: symbol-navigation 0.48, progressive-disclosure by `run_command` 0.67, by anything else 0.34):

| stratum | any kind used | `USED_EXPLICIT` |
|---|---|---|
| symbol-navigation | 31% | 2% (1 of 60) |
| progressive-disclosure, triggered by `run_command` | 59% | 12% |
| progressive-disclosure, triggered by anything else | 35% | 10% |
| project-activation-bootstrap (random draw, no weights) | 5 of 60 = 8% [4-18] | 3 of 60 = 5% [2-14] |

**Reading.** Specific use of the delivered text is rare. `USED_EXPLICIT` is 2% to 12%, at or near the control floor of 4%. For symbol-navigation the data shows no demonstrated use: the any-kind rate (31%) is below the control rate on that topic (3 of 6). Progressive-disclosure may be above the floor when triggered by `run_command`; the sample cannot settle it. For bootstrap, 57 of 60 deliveries show no specific use in the next 10 calls and the control rate is 0 of 6. The layer-1 behaviours (48% and 57% to 76%) happen, but a reader attributes them to the guide in a small share of cases.

**Limits, none optional.** (1) One reader and one model; there is no inter-reader agreement yet. (2) 24 controls. (3) A 10-call window and truncation can hide use that comes later or in a cut field. (4) "Would a competent agent have done it anyway" is the reader's judgement. (5) `USED_EXPLICIT` is the strict reading; the true use is between it and the any-kind rate minus the false-positive rate, and this data cannot narrow that. (6) The strata are not all of the population: whole-topic deliveries only, one machine, 30 days. (7) Rubric v2 was written after the calibration controls were seen; the calibration shard is excluded from the totals above by being re-run under v2.

**Done afterwards, see the next section.** A second reader (Sonnet 5.5) on the bootstrap packets, all controls and the 28 real packets where predicate and reader A disagree; no Opus pass, because the remaining disagreements are "plausible" labels that a stronger model cannot make evidence.


### Layer 2 result, second reader (2026-11-07)

Reader B, Sonnet 5.5, same rubric v2, on 112 packets chosen by a stated rule: all 60 bootstrap packets, all 24 controls, and the 28 real packets where the layer-1 predicate (K=10) and reader A's any-kind label disagree. Cost 555K subagent tokens (the first reader's 11 runs were 1.62M, calibration 0.41M; total about 2.59M). `scripts/judge_guide_use.py score --common-only` (`6852cd568`). The ids and the rule are in the session scratchpad.

**Controls again.** Reader B called 8 of 24 controls used (33%) and 1 explicit, the same packet as reader A: progressive-disclosure 5 of 12 (4 plausible, 1 explicit), symbol-navigation 3 of 6, bootstrap 0 of 6. The two readers have the same false-positive floor.

**Bootstrap: the two readers agree on 60 of 60.** 55 not used by both, 5 used by both (8%, 95% interval 4% to 18%). Explicit: A 3, B 1; the one B marked is also A's, an exact ledger query `doc(find, kind=bug, filter status in [open, taken, investigating, zombie])`. A's other two explicit are a `memory(read, gotchas)` and a `get_guide(error-handling)` call; B marked them used but plausible. Controls 0 of 6 for both. This is the result that survives two models: at most about 18% of bootstrap deliveries to subagents show use of the guide's specific content in the next 10 calls, and most likely 5% to 10%.

**Symbol-navigation and progressive-disclosure: not resolved.** The two readers disagree on 23 of 112 packets (kappa 0.36 three-way, 0.43 used or not). That figure is biased by the selection: the 28 packets were chosen because A contradicted the predicate, and B agrees with the predicate on 22 of them. On symbol-navigation B called 14 of 15 used and none explicit, against a control false-positive rate of 3 of 6, so those labels are not evidence. Explicit labels do not reproduce either: 4 (A) and 3 (B) real packets, 1 in common.

**What this supports.** (1) Bootstrap to subagents is rarely used in a way that shows. It is also small: about 3.3 KB, roughly 830 tokens, per subagent, and 1,296 of 1,299 subagents got it. (2) For symbol-navigation and progressive-disclosure, "was the delivered text used" cannot be answered by reading 10 calls: a reader, human or model, cannot separate use of the guide from what a competent agent does anyway. A different instrument is needed, such as withholding the guide from some subagents, which was the option C rejected earlier for cost and sensitivity.

**What it does not support.** It does not show that the guides are worthless. A guide can shape behaviour that does not appear in 10 calls, or prevent a failure that never happens. The result is about visible use, in one machine's transcripts, over 30 days.

## Shipped 2026-11-09 — a subagent's session opener is a short body

Decision (operator, 2026-11-09, "ok, go" on the recommendation): of the three bootstrap options the layer-2 readers left open, a subagent gets a short variant of `project-activation-bootstrap`. Spec `docs/superpowers/specs/2026-11-09-subagent-bootstrap-short-variant-design.md`, plan `docs/superpowers/plans/2026-11-09-subagent-bootstrap-short-opener.md`.

**What the short body keeps.** Only what the 5 "used" subagents (both readers agree, 5 of 60) actually did: a memory read, the exact open-bug `doc(find ...)` query, `get_guide` of a named contract topic, and the Phase 1 lookup routing. It also keeps the one `ALWAYS VERIFY` line (operator rule, pinned by an existing test), although no reader saw it used.

**How it is selected.** `dispatch_tool_call` sets a per-call `caller_is_subagent` flag on the call's ledger from `asserted_agent.is_some()`. `emit_session_opener` reads it. The ledger stamps the same bare topic key on both paths, so an explicit `get_guide("project-activation-bootstrap")` still returns the whole guide. The shape is `GuideDeliveryShape::Short`, because `Whole`'s hint ("do not re-call get_guide") would forbid the fetch the short body recommends (`context-injection-session-log` F-20).

**Bytes** (computed from the two format strings in `src/tools/core/guide_emit.rs`; the same computation reproduces the 1,278 B the unit test measures for the short block):

| Block | Body | Wrapped |
|---|---|---|
| whole guide (parent, explicit fetch) | 3,107 B | 3,338 B |
| short body (stamped subagent) | 992 B | 1,278 B |

Saving per stamped subagent: 2,060 B. The census counted 1,299 subagents in 30 days, 1,296 of them delivered the bootstrap, so the saving is at most about 2.7 MB a month, and only for subagents that carry the companion's principal stamp.

**Commits:** `24cb43ce4` (server), `cacad722d` (census learns the `subagent` marker form), `e7eff4c76` (byte budget pinned: wrapped short block <= 1,300 B and under half the whole one), `afeb9b40b` (two review findings, below).

**Verification.** All lanes of `./scripts/gate.sh` are green on `afeb9b40b`: Python 1,765 passed, LEAN 6,329, DEFAULT 9,227, clippy (both variants) and fmt clean. One gate run was red twice for reasons outside this change: a peer's archive commit moved a tracked issue file mid-run (`every_tracked_issue_file_has_wellformed_frontmatter`), and a peer's uncommitted edit of `src/tools/semantic/semantic_search.rs` failed fmt and clippy. Each passed when re-run alone.

**Review.** A fresh Opus reviewer found no Critical issue and three Important ones. Two were fixed with tests proved against mutants (the `Whole`-shape mutant fails `a_subagent_caller_gets_the_short_block_with_the_short_shape` and `a_subagent_opener_ships_the_short_body`; a set-only-true mutant fails `a_never_seen_principal_without_an_agent_is_not_served_as_a_subagent` while the older `the_subagent_flag_does_not_leak_to_the_parent` still passed it, so that test was blind). The third was re-graded to Minor by effect and is deferred:

- After the short opener, a later explicit `get_guide("project-activation-bootstrap")` takes the repeat branch in `src/tools/guide.rs`, so its `note` says the guide "was already delivered once to this ledger" and that a caller holding its earlier copy can skip re-reading. The subagent holds a SHORT copy. The full body is still returned in the same response, so nothing is withheld; the cost is a misleading sentence. A fix is a marker key for a short stamp, or a note variant.

**Deferred minors** (not fixed): stale prose in `session_opening_guide_never_declares_sections` (says the opener "always reports Whole"), in the `guide_block` doc comment, and in the `census_guide_deliveries.py` docstring; and a possible cross-read of the per-call flag by concurrent calls in the anonymous tier (a ledger shared by an unstamped parent and a subagent, no rendezvous). The race is not shown reachable. A `task_local!` per call would remove it.

**Not shipped yet.** The running server binary predates these commits. A stamped subagent in the review session still received the whole guide on `workspace(activate)`. It ships with `./scripts/rb.sh` and `/mcp`.

**Still open from this issue:** the guide-withholding experiment (the only way to separate guide use from generic competence for `symbol-navigation` and `progressive-disclosure`), and a section-split pilot for the whole-topic deliveries (18.9 of 20.0 MB in the census). Also open: the companion's `SubagentStart` hook injects an exploration-protocol block that nearly duplicates the short body, so a stamped subagent now gets both.

## Correction 2026-11-09 — every subagent in the census also received the same protocol from a hook, so "8% used the bootstrap guide" does not isolate the guide

**Found by:** reading the companion hook `claude-plugins/codescout-companion/hooks/subagent-guidance.mjs` after the short opener shipped, then checking the 30-day census transcripts (`scratchpad/census-30d.jsonl`, the same 1,296 own-block bootstrap deliveries to subagents).

**What the hook does.** On `SubagentStart` it injects "codescout EXPLORATION PROTOCOL": the same Phase 0 (memory topics, the exact open-bug `doc(find ...)` query, the `get_guide` topic list), the same Phase 1 routing line, a Phase 2 "verify at the bytes" block, and a report contract. It also names the memory topics available in the project, which the bootstrap guide cannot.

**Measured.** In 1,296 of 1,296 subagent transcripts that received the bootstrap guide, the hook text is present. It is a `hook_success` attachment on transcript line 2 to 6 (318 at line 2, 941 at line 3, 30 at line 4, 3 at line 5, 4 at line 6), so it precedes the guide's delivery in every case. By profile: `.claude` 788/788, `.claude-sdd` 135/135, `.claude-kat` 373/373. The attachment text is 3,020 to 13,456 B, median 7,309 B. It also carries other hook output, so the protocol alone is smaller; that split was not measured.

**What this changes.**

- The layer-2 result "5 of 60 subagents used the bootstrap, 8% (95% CI 4-18%)" measured whether a subagent took a step that BOTH the hook and the guide state. All 5 uses (a memory read of `gotchas` or `onboarding`, the open-bug query, `get_guide("error-handling")`, `references` for callers) are named by the hook text too. The readers judged against the guide's steps and could not tell the two sources apart. So the 8% is an upper bound on the guide's own effect, and its marginal effect over the hook is not measured and may be near zero. The 0/6 shuffled-pairing controls are unaffected.
- The short opener shipped today (`24cb43ce4`) is, for a stamped subagent, mostly a duplicate of text the same companion plugin delivered a moment earlier. The stamp that selects the short body comes from the companion's `principal-stamp.mjs`, so a stamped call implies the companion is installed and the hook ran (the census shows the hook ran for every delivery). What the short body adds over the hook is the literal `ALWAYS VERIFY` line and a pointer to the full guide.
- The earlier decision to reject option C (give a subagent nothing) rested on "8% used it". That premise does not hold.

**Not established.** Whether the hook text is read at all: this checks delivery, not use. Whether a subagent without the companion hook would use the guide as its only source: the census cannot show it, because every delivery in it had the hook.

**Decision and result (same day).** The operator chose "a pointer only" over keeping the short body or giving a stamped subagent nothing. Commit `6faee93b4`: the stamped subagent's body is 292 B, 578 B wrapped, against 1,278 B for the first short body and 3,338 B for the whole guide. Saving per stamped subagent against today's whole guide: 2,760 B. **Count correction:** the census holds 1,711 own-block bootstrap deliveries to subagents (5.67 MB, 18.6% of the 30.5 MB delivered in 30 days), in 1,296 transcripts; a re-armed subagent receives the guide again. The saving over the census is therefore up to 1,711 x 2,760 B = 4.7 MB, not the 3.6 MB (1,296 x 2,760 B) this paragraph first gave, and not the 2.7 MB in "Shipped 2026-11-09". Both earlier figures counted transcripts, not deliveries. Only subagents that carry the companion's principal stamp are counted in the saving. The pointer names the hook's "EXPLORATION PROTOCOL" block by its title. `subagent_opening_body_is_a_pointer_and_keeps_always_verify` pins only that the pointer contains the title. The title is defined in the companion repo (`subagent-guidance.mjs`), and no test spans the two repos, so a rename there would leave a stale pointer unnoticed. Gate green on `6faee93b4` in one run: Python 1,765, lean 6,330, default 9,228, clippy and fmt clean. The "Shipped 2026-11-09" section above describes the first short body; its byte table is superseded by these numbers.

## Pilot, part 1 (read and measure) 2026-11-09 — `progressive-disclosure` is 45% of delivered bytes; the mechanism can split it by overflowing tool only

Nothing was built. Source: `scratchpad/census-30d.jsonl` (own-block whole deliveries), `scratchpad/pd_sections.py`, `src/prompts/guide_index.rs`, `src/engines/emitters.rs`.

**What is delivered.** 1,250 whole deliveries of `progressive-disclosure` in 30 days: 917 to subagents (9.93 MB), 333 to parents (3.78 MB), 13.7 MB in all, 45% of the 30.5 MB the census holds. Block size is 7,731 to 14,178 B, median 10,040 B (the guide changed during the window; six sizes cover most deliveries). Today's file is 14,115 B.

**Sections (current file, bytes):** preamble 118; Output budgets 901; The @ref buffer 4,231 (of which the `.err` subsection 989); Background jobs 2,847; Path-relative annotation 2,068; Anti-patterns 2,877; Related 84. Over the 2,500 B declared-section cap (`MAX_DECLARED_SECTION_BYTES`): The @ref buffer, Background jobs, Anti-patterns.

**Mechanism limit (read at `Shape::matches`).** A declared shape is `tool`, an optional `action`, and an optional `path~` substring of a path named in the RESULT. It cannot see call arguments, so a `run_command` that starts a background job is not distinguishable from any other `run_command`. There is no "overflow" shape either: `emit_guide_sections` gates this one topic on the `overflowing` boolean, whichever tool overflowed. So the finest split available is by the OVERFLOWING TOOL.

**Who overflows (917 subagent deliveries):** `run_command` 638 (70%), `grep` 186 (20%), `symbols` 56, `doc.get` 26, the rest under 10. For the 333 parent deliveries: `run_command` 204, `grep` 67, `doc.get` 26, `doc.find` 17.

**Layer-1 predicates, next 30 calls after delivery (relevance, not cause; no control group).** Subagents / parents:

- a `@cmd_`/`@tool_`/`@file_`/`@bg_` handle in the NEXT call: 38% / 33%;
- a handle anywhere in 30 calls: 65% / 66%;
- `run_in_background` or `@bg_`: 16% / 39%;
- the `.err` suffix on a buffer: 2% (17 of 917) / 2% (7 of 333). Zeros and near-zeros are the strong evidence in this instrument: the `.err` subsection is almost never followed by its use.
- The handle figures are confounded the same way the bootstrap figure was: the overflow envelope's own `hint` names the follow-up call, so handle use is explained by the result alone. They do not show that the guide's body was used.

**Scenario, stated assumptions.** If the topic declared a core section of about 2.7 KB (preamble, Output budgets, the envelope and query forms) served on any overflow, and `run_command` overflows also got the `.err` subsection and Background jobs trimmed to the 2,500 B cap (about 6.2 KB in all), the saving over the census would be 5.23 MB for subagents and 2.17 MB for parents: 7.4 MB, 54% of this topic and 24% of all delivered bytes. Path-relative annotation and Anti-patterns would become pull-only. The 2.7 KB and 6.2 KB are assumptions, not measurements of a built guide.

**Redundancy seen while reading (no mechanism needed).**

- The Anti-patterns bullet about piping an unbounded `run_command` was 1,484 B and restated the IL-3 text that `get_guide("iron-laws-detail")` already owns (its capture keys, the `timeout_secs` behaviour and the refused forms).
- Path-relative annotation (2,068 B) is the detailed form of a rule that `workspace-state` cites as canonical (`workspace-state.md` points at `progressive-disclosure` § Path-relative annotation). A split must keep that citation resolvable: the API cannot serve a section by name (decision 2026-11-01), so it stays reachable only as part of the whole topic.
- Trimming Path-relative annotation is NOT possible as first written: three places cite it as the canonical statement (`workspace-state.md:87`, a comment at `src/server.rs:317`, `docs/conventions/cross-machine-catalog-resume.md:462`). That figure was wrong. Only the pipe bullet was a duplicate.

**Not established.** Whether any section's absence changes behaviour: no control group exists for this topic. Whether the first overflow in a session is also the one where the guide would matter. Whether making this topic declare sections interacts badly with the `overflowing` gate and `every_observed_shape_of_a_declaring_topic_has_a_section` (read, not run). The 7.4 MB figure rests on the two assumed section sizes.

**Options.** (1) Trim the two redundant passages, no mechanism change. (2) Build the split by overflowing tool as a pilot, then re-run the census to confirm the delivery pattern (it shows what is delivered, not whether behaviour changes). (3) Both, trim first. (4) Stop here.

## Pilot, step 1 done 2026-11-09 — the pipe-capture bullet is a pointer (831 B shorter per delivery)

Operator chose option 3 (trim first, then the split by overflowing tool). Commit `f34fbc8b3`.

- The Anti-patterns bullet went from 1,484 B to 653 B. It keeps what a reader of an overflow needs: the `unfiltered_output` handle, `grep FAILED @cmd_id`, that a pipe the capture cannot serve is refused, and that every pipe under `run_in_background` is refused. The terminal filters, the capture's limits, the refused forms and the response keys are left to `get_guide("iron-laws-detail")`.
- The guide went from 14,115 B to 13,284 B. Over the census's 1,250 deliveries the saving is about 1.04 MB, 7.6% of this topic's 13.7 MB. This is the real size of the trim; the earlier estimate of 2.5 to 3 MB was wrong (see above).
- New test `progressive_disclosure_guide_points_at_iron_laws_detail_for_the_pipe_capture_mechanics`: `capture_incomplete`, `filter_not_run` and `unfiltered_truncated` must stay in `iron-laws-detail` and must not reappear in `progressive-disclosure`, and the pointer must be present. It failed first on `capture_incomplete` being restated. The two existing pins (`..._states_the_foreground_pipe_capture`, `..._states_the_background_job_recipe`) still pass.
- Gate green in one run on the committed tree: Python 1,816, lean 6,366, default 9,266, clippy and fmt clean.

**Next:** step 2, the split by overflowing tool. It needs a design first: how a topic that declares sections interacts with the `overflowing` gate in `emit_guide_sections`, and a `serves:` shape for "any overflow".

## Pilot, step 2 built 2026-11-10 — `progressive-disclosure` ships the sections for the overflowing tool

Commit `281ff16b3`. Spec `docs/superpowers/specs/2026-11-09-progressive-disclosure-split-by-tool-design.md`, plan `docs/superpowers/plans/2026-11-09-progressive-disclosure-split-by-tool.md`, builder check done before the plan.

**What shipped.** The topic declares `serves:` on eight tools (`run_command`, `grep`, `read_file`, `tree`, `semantic_search`, `symbols`, `references`, `call_graph`). Sections: `Output budgets` and `Reading a buffer` (core, 1,003 and 2,200 B); the `.err` suffix section (1,018 B), `Background jobs: start...` (1,229 B) and `Background jobs: when no wake arrives...` (1,750 B), served to `run_command` only. Pull-only, each with a `SECTION_WAIVERS` row: `Buffer internals` (2,155 B), `Path-relative annotation` (2,068 B, still cited by three places), `Anti-patterns` (2,046 B), `Related` (84 B). The preamble (395 B) now carries the minimum for an overflow whose shape no section serves (`doc`, `librarian`): the 643 B wrapped block names the `output_id` handle and the read forms. The guide text itself changed only by added headings and comments.

**Measured delivery (wrapped, with markers):** `grep` and the other six core tools 3,703 B; `run_command` 8,730 B; `doc` and `librarian` preamble 643 B. The spec's 3.6 KB and 8 KB targets were estimates that left out about 250 B of markers per section; the byte-budget test pins 3,900 B and 9,200 B (measured plus 5%).

**Saving over the census, with real sizes.** `scratchpad/census-30d.jsonl`, 1,250 deliveries, 13.7 MB: subagents 9.93 to 6.49 MB (3.44 MB, 35%); parents 3.78 to 2.11 MB (1.66 MB, 44%). Total 5.1 MB, 37% of this topic and 16.7% of the 30.5 MB the census holds. That is below the 7.4 MB first estimated, because a `run_command` overflow (842 of the 1,250 deliveries) still ships 8.7 KB against a median delivered block of 10 KB. Counted as min(old block, new block), so older shorter versions are not credited. The 70 `doc` and 8 `librarian` overflows get the preamble only.

**Verification.** Eight delivery tests, three emitter and index tests, one `get_guide` test and one end-to-end `run_command` test. Gates 2, 5, 6 and 7, the collision test and the size-cap test pass. A test that passed before the change (`a_later_grep_overflow_after_run_command_ships_nothing`) was strengthened so that it fails on the old behaviour. `./scripts/gate.sh` was green in one run on `281ff16b3`: Python 1,816, lean 6,377, default 9,279, clippy and fmt clean.

**Not measured.** Whether an agent that overflows via `grep` or `doc` behaves differently without the background-job recipe and the buffer internals: no control group exists for this topic. Revisit when buffer-read errors rise (a `json_path` on a `@cmd_*` handle, a `.err` on a `@bg_*` handle, a re-run instead of a buffer query) against the 30 days before deployment. The change ships with `./scripts/rb.sh` and `/mcp`.

**Accepted costs.** A persisted ledger that holds the bare topic key from before the split receives the core sections once (pinned by a test). An explicit `get_guide` stamps only the bare key, so a later overflow can deliver sections the agent just read, as for `librarian`.

**Open lever, a decision for the operator.** `run_command` overflows are 842 of 1,250 deliveries and each ships 8.7 KB. The `.err` and `Background jobs` sections (4 KB of that) are served to every `run_command` overflow, because a shape cannot see whether the call was a background job. Layer 1 found the `.err` suffix used within 30 calls in 2% of cases and background jobs in 16% (subagents) and 39% (parents). Making those three sections pull-only would cut a `run_command` overflow to the 3.7 KB core, about 4.2 MB more over the census, at the cost of the recipe not arriving unprompted. Not done.

## Pilot, step 2 review and live check 2026-11-10

A fresh Opus reviewer read `281ff16b3` read-only and found no Critical issue and two Important ones. Each was verified at the bytes before it was acted on. Fixes are in `9bf54db9b`.

**Fixed.**

- *Important 1.* `workspace-state.md` said the Path-relative section "auto-injects the first time a call overflows into a buffer and so is usually already in context". That section is pull-only now, so an agent that believed the sentence would not fetch it. The sentence now says an overflow does not deliver it. A first rewrite broke `every_section_citation_in_the_guides_resolves_to_a_heading` (the citation lint ends a cited heading at a comma, and my period let it run on); the final text keeps the comma. The comment in `src/server.rs` that said the same was corrected.
- *Important 2.* The first `doc` or `librarian` overflow of a session shipped this topic's 643 B preamble and returned, so the librarian section for the shape waited for the next call; the old code delivered it at once when the bare topic was already held. `emit_guide_sections` now sets a declaring topic aside while a later candidate remains if no section of it serves the shape, and uses it only when nothing else ships. Test `a_doc_overflow_ships_its_librarian_section_before_the_overflow_preamble` failed first.
- *Minor 3 and 4 (the parts this change falsified).* The Gate 7 doc said two files declare `serves:` and that the overflow probe was inert; it is three files and the probe is live. *Minor 5 (part).* The preamble test ceiling is 700 B, not 900. *Minor 6.* The end-to-end test now asserts the three pull-only parts are absent and both background sections are present. *Minor 7.* A registry-derived test, `every_tool_that_routes_an_overflow_to_progressive_disclosure_is_served_a_core_section`, replaces trust in the hand-written list; removing `tree` from the `serves:` lines made it and the older list test fail (mutant run, guide restored byte-identical). *Minor 9.* The Anti-patterns waiver reason now says that the pipe note and the note that handles resolve only through codescout tools no longer reach an overflow reader.

**Deferred minors (not fixed).** The shared `Section` hint says other sections may arrive on later calls, which is false for the four pull-only parts. If one of the eight served tools later implements `is_destructive`, its first destructive call would be held and shown the buffer sections; nothing pins this. The spec's test that a subagent's ledger behaves the same, and a test for the 450 B preamble limit, were not written. Stale lines older than this change: the `topic_declaring` doc (it says the trait default is None), and comments near `prompts/mod.rs` and the overflow hint test in `server.rs`.

**Live check on the rebuilt server (the operator rebuilt and reconnected).** A `grep` overflow shipped exactly the two core sections, with the hint that sections of this topic were auto-injected. A later `run_command` overflow in the same session shipped only the `.err` section and the two background sections, since the core was spent. A `doc.find` overflow shipped the 643 B preamble. That is correct but does not show whether that binary has the emitter fix: the librarian `doc.find` section was already in this session's ledger, so the fallback was the right answer under either build. Not yet checked live: a first `doc` overflow in a fresh session.

## Follow-up check, due about 2026-11-17 — did buffer misuse rise after the split?

The split went live on 2026-11-09 23:03 UTC (the first `usage.db` row with a `progressive-disclosure#` section key, build `ea44079c4`, which contains `281ff16b3`; the trim build `f34fbc8b3` does not). Script `scripts/measure_buffer_misuse.py`, tests `tests/test_measure_buffer_misuse.py`, commit `978d898e2`.

**Run it:**

```
python3 scripts/measure_buffer_misuse.py --since 2026-10-11
python3 scripts/measure_buffer_misuse.py --since 2026-10-11 --agent subagent
python3 scripts/measure_buffer_misuse.py --since 2026-10-11 --agent parent
```

**What it counts.** Exposure: `SUM(overflowed)` in `tool_calls`. Events: rows whose `err_family` is `json_path_key_miss`, `json_path_unsupported`, `json_path_wrong_buffer_kind`, `json_path_shape_mismatch` or `buffer_ref_expired`. Rate: events per 1,000 overflowed calls. Cohorts are by build, from `git merge-base --is-ancestor 281ff16b3 <codescout_sha>`: many builds write to this database at once, so a date cutoff would mix them. Dirty builds are kept (68% of all rows are dirty, and a committed commit stays in a dirty binary).

**Baseline on 2026-11-10 (before cohort, 137 builds, since 2026-10-11):** 6,814 overflowed calls, 95 events, **13.9 per 1,000**. By family: `json_path_key_miss` 58, `buffer_ref_expired` 25, `json_path_unsupported` 6, `json_path_wrong_buffer_kind` 5, `json_path_shape_mismatch` 1. After cohort at that moment: 1 build, 9 overflowed calls, so "not enough data".

**Decision rule, fixed before the data exists** (`verdict` in the script):

- Fewer than 1,000 overflowed calls in the after cohort: `not-enough-data`. Wait and re-run. At about 230 overflowed calls a day over all builds, expect this around 2026-11-17, later if most sessions have not reconnected.
- Rate at least 2x the before rate, exact p below 0.05, and at least 10 events: `alarm`. Read the families first. The `json_path_*` families point at the grammar details that moved into `Buffer internals`; `buffer_ref_expired` points at the handle-lifetime text. Consider serving `Buffer internals` to the tools involved.
- Otherwise `no-change-detected`. This is not "no effect": at the baseline rate a week holds about 20 events, enough to see roughly a doubling and not a 30% change. Re-run after 30 days.

**Limits.** Not randomised: other changes ship in the same builds. The `.err` suffix and the background-job recipe have no error family, so their loss is not measured here. The metric counts errors, not wasted calls, so an agent that re-runs a tool instead of querying its buffer is invisible. A flat result does not clear the `run_command` lever (making `.err` and the background sections pull-only), which this check cannot see.

**Row loss in `usage.db`, measured 2026-11-10** (bug `e7d3378f19e93a7a`, `docs/boxes/quality/bugs/2026-11-22-concurrent-calls-that-carry-a-workspace-pin-leave-no-usage.md`). A call whose write waits longer than the 5 s `busy_timeout` leaves no row. `.codescout/usage-dropped-rows.log` held 106 such lines from 2026-11-09 13:12 to 2026-11-10 11:05, against 12,728 rows stored since 2026-11-09: about 0.8% of calls. By tool, drops over stored rows: `grep` 19 of 647 (2.9%, small count), `symbols` 20 of 1,596, `read_file` 20 of 1,861, `run_command` 32 of 4,988, `doc` 4 of 1,429. The cause is lock contention, not the overflow or the error family, so a loss of this size moves both cohorts the same way and cannot make a 2x ratio. Three limits stay: the drop log began on 2026-11-09, so the loss in the before cohort is unknown; the bug does not name who holds the lock, so independence from the build under test is not shown; and per-tool counts from pinned subagent sessions are lower bounds (the bug's own workaround note). Read the `--agent subagent` split with that last limit in mind.

## Pilot, step 3 2026-11-10 — an overflowing `run_command` ships the core and no-wake sections; stderr and background-start are pull-only (commit `bbbda3868`)

**What shipped.** A `run_command` overflow went from 8,730 B (five sections) to 5,811 B (`Output budgets` 1,251 B, `Reading a buffer` 2,452 B, and `Background jobs: when no wake arrives, and waiting on another process` 2,108 B). The two removed sections are `### Reading the stderr of a buffered command: the .err suffix` (1,356 B) and `## Background jobs: start, end the turn, read after the wake` (1,563 B): 2,919 B per delivery, about 2.4 MB over the census (scaled from the 4.2 MB figure for the full lever, not recounted). Both have a `SECTION_WAIVERS` row with the reason. The gate was green: FMT, CLIPPY, LEAN 6,385 tests, DEFAULT 9,288 tests, Python 1,827.

**Why these two, measured on 2026-11-10 from `usage.db` (layer 1: relevance, not cause).**

- **Polling vanished with the wake hook, not with the recipe.** Polls are `run_command` calls whose command holds `sleep` and `@bg_`. The completion record and the wake hook shipped on 2026-10-29 between 13:16 and 14:46; the recipe commit `4cf0c15d8` came at 19:12. Polling fell to about 0 per day for every session from 2026-10-30. Among sessions on builds that contain `4cf0c15d8`, the rate was 0.5 polls per 100 background starts without the recipe delivered (436 starts, 19 sessions) and 0.8 with it (929 starts, 51 sessions). The unmatched comparison (0.8 against 34.2) is a calendar effect.
- **`tail --pid` came from the no-wake section.** It had 0 uses on every day before 2026-10-29 and 120 uses after, by 36 sessions with first use on 12 different days. No other agent-facing source names it (checked in `claude-plugins` and the tool responses). 26 of the 36 had the guide delivered first. So that section stays.
- **`.err` is taught where it applies.** A run_command response that cuts stderr prints `--- stderr: 1553 of 18893 bytes shown; all of it: output_id.err ---` (read live). 37 sessions used a `@cmd_*.err` handle and 32 had the guide first, but every one of them had an overflow, which delivers the guide and the marker together. The measure cannot separate them. The redundancy is shown by mechanism, not by data.
- **The `pgrep -f` warning did not change behaviour.** `pgrep -f` or `pkill -f` calls were 172 in all: 5.5 per day before 2026-10-29 and 9.3 per day after. Whether they were harmful is not measured.

**Limits.** Not randomised: exposure follows build and date, and the same-build control removes the date but not session style. The poll definition is narrow. Some groups hold fewer than 20 sessions. An earlier note of mine gave the section sizes in the wrong order; the sizes above are checked against the measured delivery (1,251 + 2,452 + 2,108 = 5,811 B).

**Re-check, fixed now.** After the build with `bbbda3868` has served at least 1,000 background starts, count polls per 100 starts among sessions on builds that contain `bbbda3868` (poll = `sleep` and `@bg_` in a `run_command` command; group by `git merge-base --is-ancestor bbbda3868 <codescout_sha>`). The same-build baseline is 0.5 to 0.8 per 100. If the rate is 5 or more per 100 and at least 10 polls, serve `Background jobs: start, end the turn, read after the wake` again (add its `serves: run_command` line and drop its waiver). Also compare `tail --pid` calls per 100 background starts: the baseline is 7.1 to 8.9 per 100 on recipe builds. A fall below 3 per 100 means the no-wake section lost its reader, and the delivery must be re-examined. The 2026-11-17 buffer-misuse check now has an after cohort that holds both changes; this step cannot move a `json_path_*` family, so read any rise in `buffer_ref_expired` first.

**Re-check run, 2026-12-28.** Local `usage.db` journals of two projects, codescout one of them: `run_command` of agents and subagents, Europe/Bucharest, 2026-12-14..19 and 2026-12-21..26. All background starts in both windows ran on builds that hold `bbbda3868`. Polls (`sleep` and `@bg_` in a foreground command) per background start: 27 on 1,156 (2.3 per 100), then 115 on 1,182 (9.7 per 100), in 34 sessions, at most 20 in one, none by a subagent. `tail --pid`: 1 on 1,156 (0.1 per 100), then 12 on 1,182 (1.0 per 100). Both tests above are met. A met threshold does not prove the remedy: this entry measured 0.5 polls per 100 without the section and 0.8 with it. Nothing was changed; a proposal for an answer at the poll is in progress on branch `polling-proposal`.
