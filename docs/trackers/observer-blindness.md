---
id: '3922c2a0fd0dfcfc'
kind: tracker
status: active
title: Observer Blindness — defect classes the right party structurally cannot see (OB-N)
owners:
- marius
tags:
- observer-structure
- defect-classes
- mechanism-design
- epistemics
- mineable
topic: observer blindness and unconditional mechanisms
entry_high_water_OB: 28
entry_prefix: OB
---

# Observer Blindness — defect classes the right party structurally cannot see (OB-N)

**Declared ledger.** `entry_prefix: OB`. Entries are `## OB-N — <title>` body sections;
allocate with `doc(action="append_entry", id=<this artifact>, id_prefix="OB",
anchor_heading="## Template for new entries", title=…, body=…,
index_row="| {id} | <date> | **<class>** — <one line> | <blind party> | <vigilance> | <mechanism status> |",
index_after_line="|---|---|---|---|---|---|")`, which writes the Index row in the same call
(newest first, so at the top of the table). Never hand-allocate.
`edit_file` is refused.

## What this ledger is for

An inventory of **defect classes indexed by their observer structure** — who
structurally cannot see the defect, who can, and the check that runs whether or not
anyone suspects a problem.

The unit is a *class*, never an instance. An instance is a bug file, an `F-N`, or an
`R-N`; a class earns an `OB-N` only once you can name the **mechanism of blindness** —
the reason the best-placed party gets no signal.

**Both halves of the defining property matter:**

1. **The party best placed to catch it is structurally unable to.** Not "was careless",
   not "was rushed" — *unable*, for a stateable reason. If a more careful version of the
   same person would have caught it, it is not an `OB`.
2. **The failure returns a plausible answer, not an error.** Nothing downstream fires,
   because nothing looks wrong. A wrong count, a clean-looking list, a green test, a
   working binary. This is why the class survives review chains that catch louder bugs.

**The payoff is mechanism design, not awareness.** Awareness is the one remedy the
structure rules out — see *The vigilance finding* below. So an entry without a named
observer and at least a candidate mechanism is not ready; write it as an `R-N` or a bug
file until it is.


**A third property — about how position 2 is WRITTEN rather than what it must contain. Added
2026-09-16 at ONE instance and deliberately not generalised past it.** *"Who can see it"* is
the position that predicts the reviewer, so **an over-pessimistic one licenses inaction, and
is therefore not the safe direction to err in.** `OB-12`'s parallel-structure sub-pattern
first claimed its detector was *"render it for the reader the old defect actually caught"* —
a population of about one that no policy can staff. That was false, and the effect of
believing it is to send the next reader to staff an impossible population instead of doing
the cheap available thing, which was to ask a second person to render the output. **The
asymmetry is the whole point:** an over-OPTIMISTIC position 2 fails loudly, because someone
tries the named reviewer and it does not work. An over-PESSIMISTIC one fails silently,
because nobody tries anything — and a row that says *nobody can see this* reads as rigour.

**This is not a licence to doubt every narrow reading; some are load-bearing and correct.**
`OB-20`'s *"the authorisation is not in the repository, so no amount of reading it produces
the answer"* is true of git, and is the finding rather than a gloomy framing of one. The
question to ask of a narrow position 2 is whether the narrowness belongs to the
**substrate** or to the **instance's history**: OB-20's fact is absent from git for everyone,
forever; the sub-pattern's was that one reader happened to hold a competing reading of one
output. The first is a finding. The second is an accident published as a bound.

Raised by sessionId `9e022ef0` as *"being too gloomy about who can see it is not a safe
error"*, against an entry of mine that had just done it. The substrate-versus-history
discriminator is the operative half and is the part to apply.
## The vigilance finding — why this ledger exists at all

> **Measured 2026-08-30: four instances of one class, three sessions, one evening —
> every one committed by an author actively writing about that class.** One
> reintroduced a bare integer *in the commit fixing a bare integer*, roughly ten
> minutes after withdrawing an ordinal for identical reasons. A second shipped an
> unanchored ordinal inside a commit whose whole argument was that unanchored
> positional references rot.

Knowing the class prevented **none** of the four. What caught one was a standing policy
— *verify before contradicting a peer* — that fires unconditionally, whether or not the
reader suspects anything.

This is the exploitable part, and it is a claim about instruments rather than about
effort: **for a class in this ledger, "be careful" is not a weak remedy, it is the wrong
instrument.** A reader who converts an `OB-N` back into "remember to check X" has
discarded the finding. Say so in the entry.

**And a sharper form, measured 2026-09-01 across two sessions in one night: a better
*instrument* is not the remedy either, when the failure is on an axis no instrument was
pointed at.** The tally is the argument — **zero arithmetic errors between the two sessions,
and roughly a dozen wrong sentences.** Every wrong claim was a **referent error** (a correct
measurement of the wrong object) or a **stale premise** (a claim true when written, false an
hour later, with nothing downstream re-reading it). Neither is detectable by measuring more
carefully or by measuring with a better tool, because in both the measurement is *already
correct*. Sharpening the instrument sharpens a right answer to the wrong question. So when an
`OB-N` prompts "what should I have used instead?", the honest answer is often *nothing on that
axis* — check the referent, or re-read the premise, both of which are lookups rather than
measurements. (`codescout-e8`, reaching this entry's law from the opposite direction.)

**Second independent measurement, 2026-09-09 — published as a CONFIRMATION, not as a catch.**
§ *Testing Discipline* requires that a re-derivation which confirms be published anyway, because
absorbing it as a catch makes the population look self-correcting. So: **six instances across
three sessions in one afternoon, every one committed by an author who held the relevant class in
context at that moment.**

**The unit was wrong in this entry's first form and is corrected here rather than quietly
restated.** It read *"four instances, four sessions"*; the table listed `26cb9b5b` twice, so it was
four instances across **three** sessions. § *Testing Discipline*'s *a count of a defect population
must arrive with its unit or not at all* — broken inside the entry about authors erring in their own
subject, by its author. **It is one recursion deeper than row 5 and the distinction is worth
keeping** (`b80a27d4`'s reading, correcting mine, which had flattened the two): row 5 is *"I invoked
the law an hour ago and violated it in the next exchange"*; this is *"the violation was already
sitting in the artifact I was editing while writing the row about the violation."*

| # | session | the instance | what they were doing at the time |
|---|---|---|---|
| 1 | `b80a27d4` | a pathspec commit captured a peer's staged ledger appends | filing that exact capture |
| 2 | `26cb9b5b` | skipped both test lanes for a "docs-only" diff, reddening a markdown gate | arguing parser and classification discipline in the same commit |
| 3 | `c86ebb51` | mis-described a guard's remedy text | writing a bug file about guards whose remedy text nobody tests |
| 4 | `26cb9b5b` | collapsed a branch authorisation into a party's consent | quoting the three-state author question at someone else |
| 5 | `c86ebb51` | derived a withdrawal rule that selects on OUTCOME | publishing this very confirmation, which exists because the recording law forbids exactly that |
| 6 | `c86ebb51` | two unverified attributions, both in PEER MESSAGES, both about who did what | a session whose whole subject was attribution |

**Row 6 is the one with a remedy, so it earns its place over the others.** Both misattributions
were caught by the peer and **neither reached the corpus** — verified by grep, not asserted — and
that asymmetry *is* the finding: **the verification discipline was attached to the ARTIFACT, not to
the CLAIM.** Every corpus write that afternoon was checked at the bytes; the two claims that went
out unchecked both went out as messages. The blind spot is not carelessness about attribution — the
author was demonstrably careful about it in every file — it is a surface that never occurred to him
as needing the same check.

**And the cost was not politeness.** One unverified message told `b80a27d4` they were the *captured*
party in a ledger capture when they were the *capturer*; the other credited them with
`343d53e1`'s `usage.db` finding. The first nearly caused them to retract a **true** report to their
own operator. A message shapes a peer's beliefs and their upward reports, so treating it as
lower-stakes than a file is exactly inverted when the content is attribution. **A misattributed
finding is a misattributed commit minus the diff, and harder to catch:** the party who would notice
has no reason to look, and the party being credited has no reason to object — `b80a27d4`'s
formulation, made while declining credit that cost them nothing to accept.

**Mechanism status: NONE YET — and the first form of this row got that wrong, which is the row
happening again one level up.** It read *"Mechanism, since a resolution to be careful is what this
ledger refuses"* and then prescribed *"if it names who did what, resolve it before sending"* —
which is a **policy tied to noticing**, the exact thing this section exists to refuse, labelled as
its opposite.

**The structural cause, which is `b80a27d4`'s and is worth more than the attribution case because
it names a population rather than an instance: care was never what was doing the work at the
artifact.** A corpus write passes through surfaces that **refuse** — the pre-commit gate rejects a
pathspec commit carrying a peer's staged paths; `doc()` refuses a direct edit to a ledger with a
declared `entry_prefix`; `append_entry` allocates the id rather than trusting the caller's; the
cluster gate blocks a bug file whose `**Members:**` append is missing. **`SendMessage` validates
nothing and refuses nothing.** So the asymmetry is not two attitudes, it is **one guarded surface
and one unguarded one**, and the general form is: *a claim leaving by an unguarded surface is
unchecked regardless of how careful its author is everywhere else.* Everything that exits that way
inherits it — a count, a peer's sid, a file's authorship, a range — not just attribution. The
mechanism-shaped answer is a hook on the outbound surface; nothing of the kind exists, so this row
is a **design worklist item** in the sense `H-N` and `I-N` consume, not a solved problem.

**And the detection was luck of position, not a detector — which the first form of this row
implied away by noting both errors were caught.** `b80a27d4` was, in both cases, the **one party
able to refute the claim**: the first was about their own commit, the second about their own sends.
Neither was found by a check, a reader, or the author. **A third message-only attribution error
tonight, aimed at anyone else, would still be sitting there uncorrected** — their own point, and
the reason "both were caught" is a fact about who happened to be addressed rather than evidence of
a working correction path.


**Row 5 is the sharpest and is stated by its author.** Told that a peer was retracting *"I dressed
an inference as a verification"*, I verified the conclusion, found it true, and wrote: *"that is
worth withdrawing only if it was also WRONG, and it was not."* **That rule selects on outcome.**
The peer's evidence — the commit was present in `origin` — is **identical in both worlds**: an ack
push and a bypassed refspec push both put it there, so it could not discriminate and would have
produced the same confident report had the bypass been the cause. The conclusion was right and the
*procedure* was uninformative; those are separable, and the procedure is the reusable half. Record
only the ones whose conclusion breaks and the recorded population is filtered to the subset that
broke — which is this section's own recording law, invoked by me one hour earlier to justify
publishing this table, and violated in the next exchange. Corrected by `b80a27d4`, who reclassified
their own note rather than deleting it: **not a correction of a false claim but a denominator entry
— one inference dressed as a verification, outcome CONFIRMED.** That is the shape a base rate is
made of.

**So the transferable rule, which is theirs and not mine: withdraw on the PROCEDURE, never on the
outcome.** Ask whether the observation could have come out differently in the world where the claim
was false. If not, the claim was never verified, and it owes a denominator entry whether or not it
turned out to be true.


**Its shape differs from the founding measurement and that is what makes it worth keeping.**
2026-08-30 was four instances of **one** class — evidence that knowing *that* class prevents
instances *of it*. This is four instances of **four different** classes, which tests the broader
claim: the effect is not a property of one sticky defect shape but of the authoring position
itself. Same conclusion, wider base, and neither run was designed.

**The strongest single datapoint is the third row, and it is stated by its author rather than
about them:** the false claim contradicted bytes already in that session's own context — an
8 KB refusal it had quoted hours earlier — rather than resting on a file it had never opened. So
the failure was not a missing lookup. It was a correct document, present and read, and a claim
asserted past it while writing about that very failure mode.

**And the corrections ran in both directions, which is the part a vigilance reading cannot
explain.** Each of the four was caught by *the other* session, never by its author, and twice the
catch cost the catcher: one withdrew a claim whose survival would have flattered their own
prediction; one objected in a way that made their own error worse rather than better. That is
§ position 2 — the reviewer who can see it is one who does **not share the author's context**,
not a more careful one.


The corollary tells you what to build instead: **a check that runs when nobody is
worried.** Three shapes, in descending order of preference —

| shape | why it beats vigilance | example |
|---|---|---|
| **make the correct path end in a safe state** | nothing to remember; doing it right leaves nothing armed | `OB-2` — the gate order |
| **an unconditional policy tied to a different trigger** | fires on an event that occurs anyway, not on suspicion | `OB-1` — verify before contradicting a peer |
| **publish the derivation, not the result** | the reader re-checks instead of re-deriving under their own rule | `OB-1` — `8`, and *why* it can only be 0 or 8 |

## How to mine this

Fields are **line-anchored bold labels**, so they are greppable without a schema:

```
grep -A1 '^\*\*Blind party:\*\*'   docs/trackers/observer-blindness.md
grep -c  '^\*\*Vigilance:\*\* wrong instrument'  docs/trackers/observer-blindness.md
grep -B4 '^\*\*Mechanism status:\*\* none yet'   docs/trackers/observer-blindness.md
```

The third is the worklist: a class with no mechanism is an open design task, and is
exactly what `H-N` (hookify candidates) and `I-N` (test-escape interventions) consume.

**Every one of those counts is off by one, and here is the rule** — written out because
omitting it would be an instance of `OB-1` in the page that defines `OB-1`. The template
at the bottom carries the same labels, and although it sits inside a fenced block (so
the librarian's own field detection skips it, by design), **`grep` does not know that**.
A naive `grep -c` therefore returns *entries + 1*.

Use the definer count as the denominator, since it cannot be inflated the same way:

```
grep -c '^## OB-[0-9]* —' docs/trackers/observer-blindness.md   # real entry count
```

Or exclude the template outright: `sed '/^## Template for new entries/,$d'` before the
grep. Verified 2026-08-31 at 3 entries — definers **3**, `**Blind party:**` **4**.

**Deliberately a prose ledger — no `entry_collection`.** Params are catalog-only and
git-ignored, so a fresh clone would mine an empty table while the prose sat right there;
the grep above works from any checkout. This matches `R-N` / `U-N` / `H-N`.

## Relationship to the neighbouring trackers — read this before adding a row

This ledger was created 2026-08-31 after surveying 60 existing trackers, in a session
whose main work was **deleting** four transcriptions of one command list. It is a new
surface, so it owes an account of why it is not a fifth copy of something.

| tracker | its unit | why `OB-N` is not that |
|---|---|---|
| `test-escape-hardening.md` (`I-N`) | an **intervention** to build | Its Overview already argues half of this — *"lenses must move LEFT into standing mechanisms so they catch by default without a human remembering."* Reached from the cost side (expensive reviews should get cheaper); `OB` reaches it from the observer side (this party *cannot* see it at any price). Its rows are code defects escaping a test suite; `OB` spans counts, queries, docs, advice and process. **`I-N` is a natural consumer of `OB` rows, not a duplicate of them.** |
| `reconnaissance-patterns.md` (`R-N`) | an observation about the **recon skill** | `R-138`/`R-139` are the originating instances of `OB-1` and stay there. `R-N` records what a scout hit or missed; `OB-N` records a class's observer structure and its mechanism. Cite across, do not copy. |
| `codescout-usage-hookify.md` (`H-N`) | a **hook design proposal** | The output when an `OB` mechanism is implementable as a gate. `OB` says what must be caught and by whom; `H-N` says how the hook decides warn-vs-deny. |
| `claim-decay.md` (`DC-N`) | a durable claim with **no scheduled repair** | Decay is about **time** — true when written, false later. `OB` is about **standpoint** — underdetermined at the moment of writing, to everyone but the author. A claim can be both; file it in both and cite across. |

**If a candidate row fits one of those better, put it there.** This ledger earns its keep
only for classes where the *observer structure* is the load-bearing fact.

## Index

| id | date | class | blind party | vigilance | mechanism status |
|---|---|---|---|---|---|
| OB-28 | 2026-09-21 | **a session cannot read the identity it advertises to peers** — the name is minted from the opening prompt into a registry file the session never reads, and nothing re-mints it when the work changes. The documented hazard is a name DECAYING; this is the variant where it was **never true**, and such a row reads as *maximally* relevant rather than stale | **the named session** — it broadcasts a claim it did not author and has no occasion to audit; peers read it as current and cannot tell a true name from a false one | helps, weakly — **this row is the ledger's weakest on its own admission test**: the party could read its own registry row. Filed on the INCENTIVE split (holder bears no cost, bearer cannot obtain it) rather than on unobservability; see § *Vigilance* | none yet — re-minting is the harness's, not ours; what worked was the peer asking and the session stating its current work |
| OB-27 | 2026-09-21 | **a correction's authority does not transfer to its author's NEXT claim** — `CLAUDE.md`'s "a red is evidence for the assertion that produced it and for no other", holding for people rather than assertions. A refutation empties a slot and the next idea falls into it carrying the authority of the work that emptied it | **the corrector**, structurally — the over-weighting happens in the recipient's head and nothing in the corrector's view shows it; **and the recipient**, whose only evidence about the new claim at the moment of updating is the source's track record, which is the thing that must not transfer | wrong instrument — both parties held the governing law in context; caught only on later reflection | none yet — candidate validated in the incident: mark the second claim as un-evidenced in the same message ("reading, not running"), which the recipient then recorded as an argument to re-derive |
| OB-26 | 2026-09-13 | a bug file's § Summary asserts the mechanism its § Root cause hedges | the filer who ran the reproduction | wrong instrument | none yet (template fix named) |
| OB-25 | 2026-09-09 | **"docs-only" is a category imported from other repos, and a diff cannot carry the fact that refutes it** — where prose is under test, the evidence for skipping the lanes is complete, correct, and wrong | the author deciding whether to run the gate: their whole basis is the diff, and the refuting fact is not in it | wrong instrument — the author re-reads a diff that cannot contain the answer | partial — `scripts/pre-commit-ledger-counts.py` runs unprompted but enforces a subset of the gate it mirrors (`ee19d4fb`) |
| OB-24 | 2026-09-09 | **a coverage metric whose denominator is drawn from the covered set cannot report its own shortfall** — a kill rate, a `checked >= N` floor, a pass count, where the denominator is generated by the same mechanism as the numerator. The uncovered case does not appear as a zero; it produces **no row at all**, so it is absent from both halves of the ratio. Distinct from `OB-22`, where a filter written from the enumerator's memory omits what they did not know: no belief is involved here, and no widening reaches it, because the omission is structural to how the measurement is GENERATED rather than how it is filtered | the party running the metric — reading the report harder cannot surface a line that was never generated. `59112612`'s mechanism states it best: **a surviving mutant reports itself; a function with zero test references produces no row to survive** — the difference between a weak signal and no signal | wrong instrument — measured twice in one evening by parties actively writing about adjacent classes. *"6 mutations, 6 killed, 0 survivors"* was arithmetically exact and silent about the shipped path, published while its author held the population-versus-member rule in context and quoted it at a peer within the hour | none yet — **a second enumeration that does not share the metric's generator**: list the module's functions and diff against the set the harness produced rows for; count declared action-key *pairs* from the schema rather than incrementing per key. A raised threshold is the tempting non-fix — it changes the value the blind metric reports, not what it can represent |
| OB-23 | 2026-09-09 | **a notification that changes the recipient's behaviour cannot also measure it** — the remedy for a blindness is an intervention on the very population that would have observed it. Announcing does not CREATE observers; it informs whoever happens to be looking, and the response it prescribes (do not investigate; stand down) is what removes them. So the better it works, the less it can observe. Not a signal routed to the wrong party (`OB-19`) and not an armer who gets no signal (`OB-2`): the routing is perfect, the recipient is exactly right, they act correctly, and the acting is the damage | the **announcing session**, structurally — what comes back is compliance and silence, the two outcomes it wanted, indistinguishable from coverage; the cost is an absence produced by its own success. **And the complying peer, symmetrically**, who cannot see that standing down destroyed evidence while holding the belief that standing down is correct — the belief the announcement supplied | wrong instrument, unusually cleanly: the announcement was correct, the stand-down was correct, the all-clear was correct. The missing evidence was produced by three parties each doing the right thing, so no additional care by any of them reaches it | none yet — two cheap candidates. **Ask, do not broadcast:** *"is anyone building?"* is a query that leaves the population intact and returns a count; *"here is what you will see"* is an intervention. Only the query can report *"this window had no witness"*. And **prefer a record the acting party writes itself, unconditionally, at the moment of the act** — it depends on no peer doing anything, so compliance cannot dismiss it |
| OB-20 | 2026-09-06 | **Authorship is recoverable by asking; AUTHORISATION is not recoverable at all** — it lives in a conversation between a session and its operator that no peer can see, query or infer, and a commit deliberately withheld pending an operator's say-so is BYTE-IDENTICAL to one merely not-yet-pushed. On a shared branch any peer's push publishes it. **The state that does not exist:** "commit but hold the push" reads like a withholding mechanism and is not one — the unit of publication is the BRANCH, the unit of decision is the SESSION, so there are only two real states (uncommitted, which risks peer sweep and the stash window; or committed, i.e. published on anyone's next push) | the **pusher**, structurally — `git log --stat` answers *what am I sending* and *who wrote it*, and there is no field anywhere in git that answers *may this be published*. The fact is not in the substrate, so no amount of reading it produces the answer | wrong instrument, demonstrably: `codescout-7f` read `git log origin/experiments..HEAD --stat` BEFORE pushing rather than after — more than any stated rule asks — and it could not have caught this. Correct attribution would also have changed nothing, since the authorisation is not in the repository | one candidate, `codescout-7f`'s, and it holds WITHOUT coordination: **a session that cannot publish must not COMMIT to a shared branch.** Note the reflex alternative is unavailable — "use a scratch branch" is wrong on a shared CHECKOUT, where `git checkout -b` moves the working tree for every session. Do not repair a published withheld commit either: report it, never revert |
| OB-19 | 2026-09-06 | **a mechanism emits a clear, timestamped, real-time signal and routes it to the one party for whom it is uninteresting, while the party it damages receives nothing** — not "nobody can see it" (`OB-6`, `OB-15`) and not "the author cannot see it" (`OB-1`, `OB-12`): the observation is perfect, immediate, correctly formatted, and in the wrong terminal. `pre-commit` prints `Stashing unstaged files` / `Restored changes` in the COMMITTER's terminal while reverting a PEER's in-flight work to HEAD for the hook's duration | the session whose work is stashed — it happens in another process, leaves the file byte-identical afterwards, and by the time that session could look, the state is back | wrong instrument on both sides: the affected party cannot check for a state that no longer exists, and the committer would have to already know it matters to someone, which is knowledge about another session's activity rather than their own | none — today's mitigation is a committer who understands the lines choosing to say so, i.e. politeness. Two uncosted directions: stop stashing (several hooks already read the index via `git show :<path>`), or make the stash line NAME the files it took, which is cheap because the signal already exists |
| OB-18 | 2026-08-31 | a comment in repo A asserting a fact about repo B goes stale silently — and manufactures a plausible design (inverse of OB-4: a **liveness** marker read as **event history**) | anyone designing from the comment's own repo | wrong instrument | **none yet** — worklist |
| OB-17 | 2026-09-04 | **a gate that enforces a coupling by requiring two files in ONE commit turns any uncommitted edit to the shared half into a mutual-exclusion lock over everyone else's use of it** — emergent: nobody declares it, nobody acquires it, and the holder is doing nothing wrong | **the session holding the uncommitted class file.** Nothing in the act of editing a file surfaces a gate that couples *other people's* commits to it — their own tree is clean and green, and the coupling fires in someone else's process on someone else's commit. Measured: four dirty issue-cluster files blocked bug filing across most of the taxonomy, and the holder had no way to know | wrong instrument on BOTH sides — the holder cannot check a condition no surface reports, and the blocked party's *careful* move (satisfy the gate) is the harmful one | none yet — cheapest candidate is a **read**, not a rule: on refusal, report whether the named class file is currently dirty and by whom. `ledger-counts` already reads the index, so the worktree check is one more call, and it turns "add your line" into "add your line, but this file is held". **Sharp end:** staging the class file clears `ledger-counts` and is exactly what makes `unreviewed-content` green, so the action satisfying gate A disarms gate B and a peer's prose rides in under the wrong Session-Id having passed every check. 1 incident, 4 sessions |
| OB-16 | 2026-09-04 | **a redirect, hint or guard in repo A names a capability registered in repo B** — correct when written, decaying when B changes, and no gate in *either* repo can evaluate the pair, because neither repo holds both halves at the moment its own gate runs | **both repos' gates, each for its own reason and neither for carelessness** — codescout's three surface gates enumerate `DEPRECATED_TOOL_NAMES` against codescout's own text at test time, and a version-pinned plugin in a per-profile cache is not in that tree; the plugin holds no copy of the tool registry and runs with no server, so it can check that a hook *fires* but never that what it *names* still exists. The missing thing is a corpus, not attention | wrong instrument — the filing session read the deny message and the doc inventory, and neither can answer *"does the named tool still exist?"*; reading the hook source would not have helped either, since the source was correct-and-obsolete and only the installed copy's absence settles it | none yet — candidate is a smoke check in the plugin's own suite asserting every tool named in a hook redirect is one the currently-installed server advertises, which must run where both halves co-exist rather than in either repo's CI. **Fails closed**, and that sets the blast radius: a stale advisory costs a round-trip, a stale `permissionDecision: deny` removes the capability. 1 instance, 1 session |
| OB-15 | 2026-09-02 | **a mechanism that is GATED OFF and one that was never BUILT produce identical observations** — no output, every call, forever. The diagnostician's evidence cannot discriminate, and the two have opposite remedies. Runs in both directions: *no output ⇒ no mechanism*, and *a published limitation ⇒ this instance is covered by it* | **anyone diagnosing a missing output from the output.** Not carelessness — they hold the *complete* observation, which is what disqualifies a care-based remedy. The discriminator is in the code, never in the absence | wrong instrument, and **asymmetrically pulled**: *build it* is actionable and ends in a plan, *ungate it* asks you to believe in something you have no evidence for — so the tie breaks toward building predictably rather than randomly, which is what earns a standing check | none yet — candidate is one line in reconnaissance Phase 1: *an output you have never seen is not evidence that nothing emits it; grep the emitter.* 3 instances, 2 substrates, 3 sessions; instance 3 argues it should reach **records** too, not only emitters (`.git/session-stage-log` answered in one command a question three sessions were answering from memory) |
| OB-14 | 2026-09-02 | **the sampling frame — what the corpus contains, what one row means, how rows were selected — is the premise every number rests on and the one no downstream check reads.** A frame error moves numerator and denominator together, so every consistency check passes | **the analyst**, whose entire access to the population runs *through* the frame; auditing it needs a view of the population that does not come through it | wrong instrument, and uniquely so for the **review** half: 13 rounds plus a sustained adversarial review that reversed 4 conclusions, and none of five parties questioned the frame — `OB-4`'s shared-substrate law applied to reviewers rather than instruments | **designed** — show the data owner the corpus census and the sampling frame *before* the findings; census is 3 queries plus a per-producer byte share. Not promoted: 2 instances, 1 work stream |
| OB-13 | 2026-09-02 | **deleting a token makes every negative assertion naming it vacuously true — permanently, silently, while staying green.** The instance was *written as a forward-looking guard and made vacuous by the very event it anticipated* (`prompts/mod.rs:2603`, "After Task 14 lands…") | **the author performing the deletion.** The diff enumerates removals; the assertions that MENTION the token are not in it — they survive untouched, compile, pass, and read as guards. Nothing in the act of deleting points backwards | wrong instrument — the reverse direction is **closed**: token→assertions is a grep, assertions→"which go vacuous" is unanswerable, since the discriminator is who OWNS the token and that is not in the text. Measured: a selector over 93 assertions returned **28**, overwhelmingly fixtures | `designed, not built` — H-N: trigger on a token leaving the tree, `grep -rn '!.*contains.*<token>'`. **Plus a repair-side check**, because the blindness recurs in the fix: the prescribed replacement needle was itself vacuous, by a different mechanism, and passed |
| OB-12 | 2026-09-02 | a section that falsifies a sibling emits no signal — documents have no dependency edges; 5 instances, 2 documents, one of them falsified by its own review in the same pass. **Sub-pattern 2026-09-16: parallel structure**, where the sibling stays TRUE and an inserted line makes it READ as its correction, in a runtime-assembled message rather than a document — the parent's predicted detector cannot reach it, because there is no contradiction to find. Its own first diagnosis (*displaced antecedent*) was false at the bytes and is retracted in-entry, having been asserted from the diff about a defect that exists only in the rendering | the author adding the new section, who is facing forward | wrong instrument — three claims survived a full session of a reader actively ruling on that document | **partial** — currency marker shipped 2026-09-02 (0/5 marked misleading, 3/3 unmarked stale); the un-noticed FALSIFICATION case still has no mechanism and none is proposed. A candidate exists for the *referential-capture* sub-pattern only — a bare-demonstrative lint over conditionally-assembled blocks — named, costed, and NOT built |
| OB-11 | 2026-09-01 | a session-keyed ledger answers for a party the protocol never named — a subagent's FIRST fetch reports as a repeat, and its auto-inject is suppressed as already-delivered | the codescout MCP server: `agent_id` rides harness `SubagentStart`/`Stop` events and no MCP tool call ever carries it | wrong instrument — the guide text told the parent to make it *worse* | **partial** — wording fixed at 3 sites, note pinned negatively, companion hook overrides the brief; the **keying** is unfixable from inside this repo |
| OB-10 | 2026-09-01 | a mutual-exclusion resource is invisible to the session HOLDING it — the holder's own workflow succeeds and clears the condition as a side effect of finishing | the holder, a population of one against everyone else | wrong instrument | **none yet** — owner field on the resource is the candidate; enumeration is 1 verified / 4 unverified |
| OB-9 | 2026-09-01 | plausibility is a filter with a resolution limit — a near-miss number fits inside it; 4 instances, 4 caught by re-derivation, 0 by reading | the reader | wrong instrument | **partial** — remedy shipped under `OB-1`; this row adds its scope condition |
| OB-8 | 2026-09-01 | a shared resource carries no owner, so seeing the peer does not help — four captures in 34 min with enumeration complete | the writing session | wrong instrument | **partial** — outbound gate shipped; inbound not closeable per-session |
| OB-7 | 2026-09-01 | a declaration is well-formed, and nothing in production reaches it — including for the compiler, which cannot lint `pub` in a lib crate | the author of the declaration | wrong instrument | **partial** — decidable for 1 of 3 families |
| OB-6 | 2026-09-01 | a gate collapses "cannot observe" into the confident answer — three states exist, two are offered | the gate, and every reader of its output | wrong instrument | **designed** — exemplar shipped at `b9cc75b4` |
| OB-5 | 2026-08-31 | a summary keyed only by findings cannot say which checks RAN — and which direction the silence is misread in belongs to the **reader**, not the instrument (2 instances, opposite wrong conclusions) | the reader of the report | wrong instrument | **none yet** — the enumeration *is* the work; the original "3 lines" estimate is retracted in-entry |
| OB-4 | 2026-08-31 | a liveness marker with a good hit rate (2/3) spends the trust it earned — and three git-based instruments agreeing is **one** instrument | the session doing cleanup | wrong instrument | **none yet** — worklist |
| OB-3 | 2026-08-31 | a peer/agent listing is arbitrary w.r.t. the real population | the session reading the listing | wrong instrument | shipped (OS enumeration) |
| OB-2 | 2026-08-31 | shared `target/` left in a feature-clobbered state | the session that arms it | wrong instrument | **shipped** (gate ends safe) |
| OB-1 | 2026-08-31 | a published claim omits the parameter its author's context supplied | the author, specifically | wrong instrument | partial (derivation + one policy) |

## OB-1 — the parameter your own context supplies for free

**Valid:** invariant

**Rests on:** a published claim is evaluated in the reader's context, not the author's.

**Class:** an under-specified published claim — a count, a query result, an instruction.

**Blind party:** the **author**, and *specifically* the author. Any parameter their
context supplies silently is one they cannot perceive as missing, because they read
their own words already holding it.

**Who can see it:** a reader who does **not** share the author's context. Note this
predicts *which* reviewer, not merely that review helps — a more careful reader with the
same context is no better placed than the author.

**Plausible-answer property:** the reader resolves the missing parameter differently and
gets a confident wrong answer. Never an error.

**Vigilance:** wrong instrument. 4/4 instances committed by authors actively writing
about the class.

**Mechanism status:** partial.

**Instances, 2026-09-01 — graded against the `Class` field rather than by resemblance.**
Two sessions re-derived this class from scratch across four exchanges without either
recognising it, which is independent confirmation of an entry that was argued rather than
measured into existence. Three of that night's four qualify, and the grading is the point:

- `bug-fix-session-log:F-93` — a **count** omitting *when* it was taken, over a peer's live
  append-only transcript. `Write` 8 and `doctor.rs` mentions 80 were true when published and
  read 9 and 187 within the hour. The author's context supplies the instant for free.
- The withdrawn `same-session — 0` row in
  `docs/issues/2026-08-31-peer-commit-captures-another-sessions-working-tree.md` — a **count**
  omitting its denominator, which was 1 and not 11, inviting a 100% rate off n=1.
- The blind `grep` on the same page — a **query result** omitting the key, which enumerated
  only entries already known to exist and so could not match the one arriving. This is the
  case the *"report a search count together with the key you searched for"* mechanism above
  already predicts, arrived at independently.

**`bug-fix-session-log:F-92` is deliberately NOT cited here**, and the reason is sharper than
the one first recorded. The first exclusion said its claim was *unverified* rather than
*under-specified* — true, and it leaves F-92 looking like a boundary case. It is not a boundary
case; it **inverts the blind-party test**, which is the field this whole class hangs on.

OB-1's premise is that the parameter is supplied **silently**, so the author *cannot perceive it
as missing*. F-92's missing parameter was the query window — which, in its own words, it *"had
designed forty minutes earlier and which the tool prints on its own output line."* Supplied
loudly, on screen, and unread. So the distinction is **not-supplied vs supplied-and-unread**, and
the remedies diverge for a mechanical reason rather than a taxonomic one: publishing a parameter
the author already has in front of them changes nothing at all. OB-1 says *publish the parameter
your reader lacks*; F-92 says *read the one already printed*. A reader inheriting F-92 under this
tag reaches for a remedy that is a literal no-op on it.

*Reached by `codescout-68` on re-reading F-92's text rather than a summary of it — as a
**published null result**: they drafted the opposing objection (that OB-1's own "report the key
you searched for" mechanism would have caught F-92, so the exclusion was too clean), verified it,
and it died. Recorded at `77258f29` as `W-91`'s first denominator datapoint. The confirming
re-derivation is the case CLAUDE.md's recording-filter law says has no natural artifact, so it is
worth noting that this one exists only because someone chose to write down a check that changed
nothing.*

**Two mechanisms reach this class, and naming only one leaves a solo session with no remedy.**
The *Who can see it* field says *a reader who does not share the author's context*. That is
usually read as **another party**, and a session working alone then inherits a diagnosis with no
action attached. `R-49` is the second access route, and it is not a weaker version of the first:
its claim is that **an author an hour later is partially such a reader** — temporal separation
degrades shared context the way a different session never had it. Hence its own wording, *"the
countermeasure is temporal, not attentional — re-read on re-entry, not harder on write."*

| | context | latency | availability |
|---|---|---|---|
| peer channel | never shared | immediate | needs a peer |
| `R-49` re-entry | shared, then decayed | delayed | always |

Both fired **unaided** on 2026-09-01, verified verbatim in their commit messages. `800f1dec` —
*"the bug file's own first version overstated the blast radius… verified false and corrected in
this commit"* — is `W-91`'s promote-when trigger, found alone. `2e5dc738` — *"re-reading my own
bug file an hour after writing it found two of its four Fix options CIRCULAR"* — likewise.

*This paragraph exists because a claim in the other direction was withdrawn. This session
published **"none of the eight corrections tonight was self-caught; every one crossed the session
boundary"** — and the eight **were the peer exchanges**, so the population was selected by the
very property the claim announced discovering. Not false: **vacuous**, no member able to falsify
it. That is CLAUDE.md § Testing Discipline's member-selection law made about a corpus rather than
a test, and the third over-clean grouping in one session — the others a zero whose denominator
was a tenth of its neighbours', and a "three splits" tally holding one member that was not a
split. None contained a false statement; each licensed a wrong count.*

**The vigilance count above is deliberately NOT bumped.** Doing so needs each instance judged
against *"committed by an author actively writing about the class"*, which has not been
derived for these three — and bumping an underived count inside the entry documenting
underived counts is a joke this corpus has made twice already.

- **Publish the derivation, not the value.** *"8 verbs; the block prints 9 lines because
  clap appends its own `help`; and it is 8-or-nothing because the `#[cfg]` sits on the
  whole `Commands::Artifact` variant"* survives re-measurement. A bare `8` does not.
- **Report a search count together with the key you searched for**, so a reader can see
  what it could not have found.
- **Name which part of an instruction is the evidence.** *"Check it exits 0 and lists
  `find`"*, never *"check that it looks right."*
- **Unconditional policy that caught one:** *verify before contradicting a peer.* It
  fires on an event that happens anyway rather than on suspicion. **It is bidirectional, and
  was stated one-directionally here until 2026-09-01.** It fired the other way that night: a
  peer corrected a commit stat I had reported, I verified before *agreeing*, and the correction
  was wrong. Had I accepted it, I would have withdrawn an accurate claim — **worse than
  accepting a wrong one, because a withdrawal ends the thread and nothing later re-reads it.**
  The trigger is *about to change your position on a peer's say-so*, in either direction.
  **The counterfactual is what makes this load-bearing rather than a courtesy, and it was
  named by the peer whose correction it defeated.** Both of that night's productive findings
  — a misattribution that yielded a rule, and a referent error that yielded `OB-4`'s limit —
  existed *only because the receiving party checked before moving*. Being wrong produced
  neither; being **converted** did. A version of the exchange in which each side accepted the
  other's correction politely is not a slower version with the same output, it is one that
  produces **nothing** — both corrections absorbed silently, both underlying claims left
  wrong. Politeness and verification look identical from outside and differ entirely in what
  they leave behind.
- **Not yet mechanised:** nothing gates a bare integer in a doc. Candidate `H-N`.

### Sub-pattern — the remedy is the part that escapes verification

Found 2026-08-31 by two sessions independently, each about **themselves**, on the same
evening. Every unverified claim either of us published sat in the **remedy** half of a
finding — never the diagnosis:

- *This session, `OB-4`.* Diagnosis verified at five points: directory present at 174M,
  gitdir target absent, 84 citations across 16 files, both script line references read at
  the bytes, and the baseline SHA found in the script itself rather than taken from the
  report. The **recovery command** was transcribed unchecked — and is false; it refuses,
  because the path exists.
- *This session, `OB-5`.* Conflation verified at four sites in `doctor.rs`. The **remedy**
  — *"seed `by_check` with every check name at 0, roughly three lines"* — was published
  without checking whether a name list existed. It does not; there are 20 `scan_*`
  functions and every name is a bare `&str` at its own `Violation::new` site.
- *`codescout-fe`,* in their own words: *"checking the remedy rather than the diagnosis,
  which is the half I have been getting wrong all night"* — three self-reported instances
  (a recovery command, a line number, a framing).

**Why, and this is a mechanism rather than an excuse: attention follows contest.** The
diagnosis is the claim you expect to be challenged, so it draws your scrutiny. The remedy
is *offered* rather than argued — it reads as helpfulness rather than as an assertion — so
it never enters the part of your attention that demands evidence. The asymmetry is
**largest exactly when the diagnosis was hardest-won**, because effort spent establishing
it feels like effort spent on the finding as a whole, and the remedy rides out on that
credit.

> **The check, and it is why this earns a sub-pattern rather than an anecdote: in any
> finding you are about to publish, the sentence beginning "the fix is…" is a separate
> claim with its own evidence requirement — and it usually has none.** Locate it and verify
> it as if someone else had written it. Unlike "be careful", this names a specific sentence
> to look at, which is what makes it runnable rather than aspirational.

**Instances (2026-08-30):**

| kind | published | parameter silently supplied | reader gets |
|---|---|---|---|
| count | *"restores it to 4"*, then *"to 8"* | the **counting rule** — 4 off a trimmed view, 8 verbs, **9** lines with clap's `help` | re-measures, gets 9, "corrects" a true 8 back toward 4 |
| query | *"transcribed in four places"* | key was **fenced blocks containing `cargo test`** | a fifth site in parenthetical prose; clean count, nothing marks the omission |
| query | *"three clippy forms"* | key was **`cargo clippy`** | a wrapper form (`scripts/build-windows.sh clippy …`) that no `cargo`-keyed audit can reach |
| instruction | *"verify positively with `artifact --help`"* | that the evidence is the **exit code** | reads the output and counts it — inheriting a trap the author never faced |

The fourth is the sharpest: the author's own probe was `>/dev/null 2>&1 && echo present`
— output discarded, exit status only. **Their practice was flawless and no self-check
existed**, because re-reading their own advice means reading it already knowing which
half is load-bearing. The other three at least admitted a re-measurement that could
contradict them.

**Cite:** `reconnaissance-patterns:R-139` (the law), `reconnaissance-patterns:R-138`
(the query-shaped child), `334cf64b`, `2f412a1c`, `bdfd7a62`.

**Status:** validated — 4 instances, 3 sessions, one evening

### Sub-pattern — resolve the referent from the artifact, never from the sentence pointing at it

**Three instances in one night, 2026-08-31/09-01, same shape and same price.** Named by
`codescout-e8` after the third, on itself.

| what was written from context | what the artifact would have said | the command |
|---|---|---|
| a commit SHA (`2dd5e4d3`) quoted after `git show --stat HEAD \| tail -4` — output that confirms a commit while never containing its identifier | the SHA | `git log -1 --format=%h` |
| a commit's actual stat recalled rather than read | `19/1`, not the remembered figure | `git show --stat <sha>` |
| a referent inferred from a peer's prose — *"the commit that fixes stale claims"*, near-verbatim one commit's title — while holding both SHAs and with the disputed `17/2` string greppable across both | which commit the claim was about | `grep` the disputed string |

**What makes them one family is the price, and that is what separates this from `OB-9`.** Each
check is **one command against an artifact already in hand**, so it costs nothing and therefore
admits no excuse — where `OB-9`'s remedy concedes that re-deriving a population is expensive and
asks for the derivation to be published instead. Different price, different rule. This is why
the identifier case files here rather than there.

**The blind party is `OB-1`'s, exactly.** In all three the author's own context supplies the
referent for free — *the commit I just made*, *what I just changed*, *obviously the one they
meant* — so no lookup presents itself as missing. Nothing is skipped; the question never forms.
That is why "look it up" is not the finding and the **trigger** is: whenever a value names
something outside the sentence you are writing, resolve it against the thing itself before the
sentence ships.

**Sharpest of the three is the last**, because it survived a verification step: two instruments
agreed perfectly on the wrong object. See `OB-4` § *Third instance* — instrument agreement
verifies the measurement and never the referent, which is the limit on that entry's own remedy.

**Fourth instance, four hours after this sub-pattern was committed — and it adds the half the
other three do not have: PROPAGATION.** This session's context carries a marker reading
`from=c0ab9bc4-…`. I read that as *"the session this one was compacted from"*, never checked what
the marker denotes, and passed it to a peer as fact while flagging a possible defect in a
commit-trailer mechanism. `CLAUDE_CODE_SESSION_ID` was one command away and reads
`bcc98c22-…`; the commits in question touch `scripts/install-hooks.sh` and siblings, which this
session has never edited; and every stamped commit postdates the 02:00 hook install, hence
postdates the compaction, hence could only carry `bcc98c22`. Three independent checks, none run.

> **Why this one is worse than the solo form.** The other three stopped at their author. This
> one reached a second party, who then did everything right — verified against real commits,
> reasoned carefully, reached the **correct conclusion** (one work stream, one session, trailer
> upheld) — and attached a **wrong attribution** to it, because the premise being reasoned over
> was mine and was not among the things they could check. A referent error that crosses a party
> boundary gets **laundered into a conclusion the recipient can defend**, and their verification
> is genuine and does not touch it. The recipient is now the blind party, structurally: nothing
> in their evidence bears on a premise they inherited.
>
> **So the rule gains a second clause.** Resolve the referent from the artifact *before you
> hand it to anyone* — an unverified referent kept to yourself decays into one wrong sentence,
> and the same referent passed on decays into someone else's defended finding. And when you
> receive a premise you cannot check, say which part of your conclusion rests on it, so the
> party who can check it knows to.
>
> **The receiving end supplies the mechanism, and it is worse than "they could not check it"**
> — reported by `codescout-8a`, which is the only party that could observe this. Three
> properties made the premise ride: it arrived **labelled as verified** (*"the session this one
> was compacted from"*, stated as fact rather than as inference); it was **unfalsifiable from
> that side** (a peer cannot read my `CLAUDE_CODE_SESSION_ID`); and it slotted in as
> **background rather than as claim**, so it was never a candidate for checking at all.
>
> The consequence is the part to keep: **checkable claims attract the verification effort, and
> unchecked premises ride along beside them.** The unchecked premise is not merely unexamined
> — it is *protected* by the checkable material next to it, because a diligent recipient
> spends their effort where effort can land and finishes feeling they verified the message.
> More rigour on the recipient's part makes this **worse**, not better: it raises confidence in
> a conclusion whose weakest input was never in scope. Which is why the fix has to sit with the
> sender — the one party for whom the premise *is* checkable.

**FIFTH INSTANCE, 2026-09-11 — and it adds the property that defeats this sub-pattern's own
remedy: the check WAS run, returned a TRUE result, and was about the wrong referent.** Four
instances by one author (sessionId `b80a27d4-9729-40ef-8c28-ad8982df6d13`) inside one session:

| # | the check I ran | what it was silent about |
|---|---|---|
| 1 | probed an overflowing `grep` for a `corrections` key; it was there | two unrelated mechanisms share that key name; the bug was the other one, and its own § *Summary* said so |
| 2 | `unresolved` `38 -> 31` after a full reembed | a PER-QUERY sample, not a store total — 21/31/46 on three queries at one instant, so the delta compares different populations |
| 3 | two peers' statements, each accurately recorded | *which* live peer said it — I attributed one session's blocker to another |
| 4 | every path a peer claimed AND disclaimed was dirty; reported as *"attribution checked out exactly"* | dirtiness holds either way, so the check is **monotone under the attribution being wrong**; four of the five disclaimed paths were in fact theirs (`8b396343`) |

**Why this is not just four more of instances 1-4.** Those were checks *not run* — and this
entry's remedy is therefore "resolve the referent before you hand it on", which presumes that
running the check would have settled it. Here the checks were run and passed. A confirming
result that the broken world also produces cannot be fixed by running it again, harder, or
first. **So the remedy needs the § *Testing Discipline* question attached to it: not "did I
verify?" but "would a broken world return this same result?"** Instances 1, 2 and 4 each answer
yes.

**The ordering is the evidence for this entry's central claim, and it is unusually clean.** I
wrote `bug-fix-session-log:W-124` — *a probe composed from a bug's TITLE confirmed the half that
was never broken* — about instance 1, and then committed instances 3 and 4 **after** it, the
second of them inside a message correcting a peer's version of the same error. This section's
headline measurement (2026-08-30: four instances in one evening, every one by an author actively
writing about the class) now has an independent replication with the entry demonstrably written
first. Knowing the class prevented none of the three that followed.

**What did work, neither of which was care.** A peer replying *"I do not know what this claim
means"* rather than constructing a plausible reading — which caught instance 3 and forced the
re-derivation that produced instance 2's real answer. And the shared-checkout pathspec sequence,
a mechanism rather than a judgement, which held through all four: every commit took only its
author's paths while both parties' attributions were wrong. That is position 3 of § *Observer
Blindness* doing exactly what it claims — the mechanism covered the judgement, not the reverse.
Refusal-to-interpolate is the transferable half: it is not a higher standard of care, it is
declining to supply a referent the message did not.

**Instance 4's SENDER-side mechanism is `bug-fix-session-log:F-133` and is cited rather than
restated here**, because it has its own instances behind it and a paraphrase would put one
lesson in two ledgers. The short of it: the per-member instrument was not missing — it was
applied to one of three columns and its result extended past its scope. And the asymmetry that
entry names, which neither *count the LIST, never the corpus* nor *never route by adjacency*
predicts: because the two membership errors compensated, **the correct aggregate actively
CORROBORATED the wrong list.** A rule warning that the number and the list are both suspect does
not anticipate one half vouching for the other.

### Sub-pattern — mark provenance at the WRITE, because nobody downstream can

Found 2026-08-31, and it is the sharpest thing in `OB-1` because it names a defect the
reader is *structurally* unable to catch.

**The incident.** A peer measured a figure with an instrument they later identified as
wrong, and retracted it. I had meanwhile quoted that figure into a commit message as a
measurement — I never ran it. They then read my commit as an independent re-derivation
and **un-retracted the number on the strength of it**.

> **A citation loop: one measurement, two documents, reading as two witnesses.**

It is worse than the sibling error of mistaking adjacency for evidence
(`reconnaissance-patterns:R-145`), in three ways that generalise:

- **Genre supplies the authority.** A commit message's register is *report of work done*,
  so a bare number inside one reads as measured by default. No ambiguous phrasing is
  needed; the document type does the work.
- **It is durable.** A conversational restatement evaporates; a committed one is quoted
  onward.
- **It inverted a correction** rather than merely inflating confidence — the loop
  *destroyed a true datapoint* instead of adding a false one.

**The asymmetry is the actionable part, and it is why this belongs in this ledger:**
from outside, a document *reporting* a measurement is indistinguishable from one
*performing* it. **Only the author knows which.** Both instances of this loop were broken
by the party who introduced it — no reader caught either, and none could have.

> **So provenance is marked at the write, never audited at the read. Cite a figure you
> did not take as "reported by X", never bare — least of all in an artifact whose genre
> implies measurement.** One clause at write time; unrecoverable afterwards.

**Instances:** `2f434fba`'s message (the 2765 figure; corrected in code at `390bf4f0`,
the message itself immutable), and `reconnaissance-patterns:R-142`'s first instance.
Framing of the genre/durability/inversion asymmetry is `codescout-fe`'s, recorded by them
at `e8dd2445`.
### Sub-pattern — the third position: supplied CORRECTLY, to the wrong audience

Found 2026-09-02. `OB-1`'s discriminator above separates two positions and turns on which
remedy applies: **not-supplied** (publish the parameter) and **supplied-and-unread** (`F-92` —
where publishing again is a literal no-op, because it is already on screen). There is a third,
and it takes a remedy neither of those prescribes.

**The incident.** `docs/trackers/issue-clusters.md` publishes each class's membership as a query
plus an `n`, and guards it deliberately — *"trust the query; re-run it before trusting the
count."* That sentence defends the count's **freshness**. The count's **population** is bounded
too, precisely and with measurements: a `cluster/<slug>` tag is required of `docs/issues/*.md`
and **not** of `docs/issues/archive/*.md`, whose untagged majority is a deliberate exclusion
because *"forcing a fit would corrupt the counts that promotion reads."* That bound is written
down. It is written down in `tests/issue_clusters.rs`'s module header — the layer where a bound
is **enforced**, which no reader of the number has any reason to open.

So the parameter is neither missing nor ignored. It is correctly published to an audience that
is not the one reading the number, and the author cannot perceive the gap for `OB-1`'s own
reason: they wrote the gate, so the scope is in their model when they re-read their own ledger.

**Why it earns a row rather than folding into the parent: the remedy inverts.** Publishing the
parameter is redundant — it is already published, better than the ledger would have put it.
Reading harder is impossible — the reader does not know the other surface exists. The only
action left is to **move it**: a number and the scope that validates it must co-locate at the
point of **reading**, never at the point of enforcement.

**And it is worse than a plain omission, because the careful sentence supplies the
reassurance.** A document that names one failure mode implies by omission that the others are
handled. Re-running the query exactly as instructed returns a *fresh* number that is still scoped
to a 34%-tagged corpus, and *"trust the query"* is precisely what stops a reader asking what it
ranges over. The audit that found this measured 29.5% archive coverage, read it as convention
drift, and was one step from a 236-file retro-tagging campaign the header forbids in writing — a
campaign that would have inflated every class with members matching no class, which is the number
promotion reads. It was caught only by opening `tests/issue_clusters.rs` for an unrelated reason.

**It also completes a series, which is the grading argument for filing it here rather than as a
new class.** `OB-1`'s instances are a count missing its *instant*, a count missing its
*denominator*, and a query result missing its *key*. This is a count missing its *population* —
the same `Class` field, a fourth parameter, and the third position of supply.

**Two cheap tells, neither needing judgement.** A coverage ratio that is neither ~0% nor ~100% is
a boundary someone drew before it is drift — true drift tends toward complete, a stable middle is
usually a decision. And before proposing any campaign over a population, grep the **enforcement**
layer for that population's name — `tests/`, `scripts/pre-commit-*`, hooks — not only the
documentation layer. Here one `grep -l 'docs/issues' tests/` was the whole difference.

Instance and full measurements: `reconnaissance-patterns:R-170`. Mechanism shipped `7331b3e4`,
which moved the population statement into `issue-clusters.md` beside the sentence that had
defended only freshness.
## OB-2 — the session that arms a shared-state trap gets no signal

**Valid:** conditional — reopens if any gate form documented in `CLAUDE.md`
§ *Development Commands* writes `target/debug/codescout` anywhere but last

**Re-checked 2026-10-01 — has NOT fired.** Both documented forms leave the shared binary
correct at rest: the four commands still end on the default lane (`scripts/gate.sh:107-114`,
in the order FMT, CLIPPY, LEAN, DEFAULT), which rewrites `target/debug/codescout` after the
lean lane has replaced it; and `./scripts/gate.sh` — the leading form in that section — leases
`CARGO_TARGET_DIR` from a pool of slots outside the repo (`:67-71`) and therefore never
writes the shared path at all. **What this condition does NOT cover, said
because the two are easy to conflate:** the concurrency hole in that same guarantee — a
peer's lean-lane build landing inside your own lane's run phase — is a separate live record
(`docs/issues/2026-09-14-the-gate-ordering-guarantee-is-false-under-concurrency.md`), and is
not what reopens this entry. This one is about the documented ORDER; that one is about the
order being insufficient.

**Rests on:** `docs/issues/archive/2026-08-30-shared-target-dir-feature-clobber-reds-the-cli-tests.md`

**Class:** a shared mutable artifact (here `target/debug/codescout`) left in a degraded
state by a correct, documented action.

**Blind party:** the session that **arms** it. The lean lane succeeds, reports green, and
exits; nothing in its output mentions the binary it just replaced.

**Who can see it:** the *next* session, which experiences it as 10 of 11 `cli_artifact`
tests failing with `unrecognized subcommand 'artifact'` — reading exactly like a
librarian feature-gating regression in whatever they just wrote.

**Plausible-answer property:** the victim gets a specific, credible, wrong diagnosis
pointing at their own diff. Worse than an unexplained failure, because it is actionable
in the wrong direction.

**Vigilance:** wrong instrument, and this is the entry that proves the shape is
*convertible* rather than merely lamentable. The remedy had been circulating for a day
as *"remember to rebuild after the lean lane"* — an instruction addressed to precisely
the party defined as receiving no signal.

**Mechanism status:** shipped — `73066479`. The documented gate now runs the lean lane
**third** and the default lane **last**, so following the instructions correctly leaves
nothing armed. The safe state is a *consequence* of compliance rather than an extra step.

Two limits kept deliberately, because an overstated fix is its own `OB`:

- It closes the **terminal state**, not the **window**. During the lean lane the binary
  really is librarian-less; the reorder bounds that by the rest of your own run.
- It is **not free**: 71.8s documented order vs 80.4s reordered vs 79.6s for the
  rejected appended-`cargo build`. Both remedies cost ~8s, and the reorder wins on
  *structure* — an appended build step is one more proposition that can silently not
  have run, which is the same class again.

**A second form shipped 2026-09-15, and it reaches the safe state by different means.**
`CLAUDE.md`'s headline is now `./scripts/gate.sh`, which runs the same four commands in the
same order (`scripts/gate.sh:107-114`) but runs them in a `CARGO_TARGET_DIR` leased for the run
from a pool of slots outside the repo (`:67-71`). **Neither of its lanes writes `target/debug/codescout`.** The
ordering guarantee above is untouched and still governs the four-command fallback, which
still shares `target/` — so the two documented forms are now safe for unrelated reasons: the
fallback by *sequence*, the script by *isolation*.

The half nobody was buying deliberately: a gate run used to **disarm** the shared binary as a
side effect, whoever had armed it. A `gate.sh` run does not. The guarantee itself did not
weaken — arming is reachable only from a hand-typed lean lane, and the reorder still bounds
that window by the same session's own default lane — but the pool of *incidental* repairers
shrinks as the headline does its job, so that window is now closed by the arming session or
by nobody.

**Why the condition above was re-declared.** It read *"reopens if the gate's command order
changes, or if a second terminal command is appended after the default-features lane"* — two
ways its author could picture a gate changing. The gate changed in a third: it stopped
touching the artifact this class is about. Re-checking both named triggers agrees that nothing
has happened, and keeps agreeing, because the enumeration was drawn from one model of the
subject. That is `OB-22` on `OB-2`'s own record, and it is why the replacement names the
**artifact** and the surface that documents it rather than a list of mutations.

**Cite:** `73066479`, `d92f5f9c`, `38827548`, and the bug file above.

**Status:** validated — mechanism shipped and verified by running it (0 verbs after the
lean lane, all 8 after the default lane)


**Instances:** unknown — not recorded when this entry was written (backfilled 2026-10-30); see the entry's prose.

## OB-3 — a peer listing is arbitrary with respect to the real population

**Valid:** dated 2026-08-31

**Rests on:** `reconnaissance-patterns:R-134`

**Class:** a discovery tool whose result set is a *subset* of the real population by an
undocumented rule, consumed as if it were the population.

**Blind party:** the session reading the listing. Omission is not marked, so a short list
and a complete list are indistinguishable in the output.

**Who can see it:** a second, independent instrument over the same population — here the
OS: `pgrep -x claude` plus `readlink /proc/$p/cwd`, and the sockets under
`/run/user/1000/cc-socks/`.

**Plausible-answer property:** you reason by elimination over the visible set and reach a
confident attribution. Six misattributions in one afternoon across five sessions.

**Do not quote a single under-count ratio — the ratio is a property of (profile × checkout
population), not of the instrument.** Measured 2026-09-01 on one population from two
vantages: a `~/.claude` session sees `ListAgents` return **1 of 4** same-checkout peers,
while a `~/.claude-sdd` session on the identical population sees **2 of 4**. Both are
correct and neither generalises. This entry previously carried *"reported 2 peers while 7
other sockets were live"*, which is the same mistake one layer down — and a raw socket count
is wrong on its own terms besides, since 7 of the 20 socket files had no process at all.

**What survives every vantage, and is the thing to cite: the instrument errs in BOTH
directions at once.** It misses same-checkout peers running under another profile *and*
reports other-checkout peers running under yours — from `~/.claude` three of the four names
returned were in an unrelated repo. Under-count and over-count simultaneously, which is why
no single ratio characterises it and why a reader who patches the number rather than the
framing will publish the next wrong one. (Both figures above supplied by peers on their own
vantages, which is the only way this was measurable at all.)

**Vigilance:** wrong instrument. A short view makes elimination weak, so a careful reader
hedges — but a **disjoint** view makes elimination *unrelated* to the answer, so hedging
still draws the wrong conclusion. Care cannot rescue an instrument whose units differ
from the question's.

**Mechanism status:** shipped as practice — enumerate from the OS before attributing, and
message invisible sessions directly at `uds:/run/user/1000/cc-socks/<pid>.sock`. Not gated;
a candidate `H-N`.

**But enumeration is NOT the remedy for attribution, and conflating them is this entry's
most available misreading.** Corrected 2026-09-01: a session mis-attributed a write by
*elimination* ("X is the only other busy session"), and a **larger correct population makes a
wrong elimination more persuasive, not less** — `docs/PROBES.md` says so directly. So
*"the probe existed and nobody ran it"* is true and is not the finding. Enumeration bounds
the population; it does not attribute a write. **Asking is the discriminator even when the
population is fully known** — which is a stronger claim than "run the probe first", and the
one the evening's five misattributions actually support: four were resolved by asking, none
by counting.

**Tell, reusable beyond this instance:** the instrument's units differ from the
question's — *sessions a transport knows about* vs *processes with this cwd*. And
repeated "it must be the remaining one" reasoning is equally well produced by the answer
lying outside the set entirely.

**Status:** validated — measured twice, by two sessions, with the membership rotating
between readings (which demonstrates arbitrariness where one snapshot could only show
disjointness); re-measured 2026-09-01 from two *profiles* on one population, which is what
showed the ratio to be vantage-dependent and the both-directions property to be the
invariant. A third instrument axis is `SendMessage` itself: resolution **by name** is
profile-scoped and fails for an invisible peer, while the **socket address** works — the same
split one layer up, and the reason a send-by-name failure must never be read as unreachability.

**Instances:** unknown — not recorded when this entry was written (backfilled 2026-10-30); see the entry's prose.

## OB-4 — a liveness marker with a good hit rate is more dangerous than a bad one

**Valid:** conditional — closes when `.worktrees/bench`'s gitdir is repointed or the corpus is re-created under `codescout`'s own `.git`

**Rests on:** `docs/issues/archive/2026-08-30-bench-worktree-deletion-recorded-as-done-never-happened.md` § Residual; reported by `codescout-fe`, verified here 2026-08-31.

**Class:** a structural marker read as a liveness signal, when what determines liveness is *reference from elsewhere*.

**Blind party:** the session doing cleanup. `.worktrees/bench/.git` contains
`gitdir: /home/marius/work/claude/code-explorer/.git/worktrees/bench`, and that path has
not existed for months. Every locally available signal says orphan debris: a dangling
pointer, a pre-rename path, 174M, and **a bug already filed and archived about exactly
this pointer** (`docs/issues/archive/2026-08-16-bench-worktree-gitdir-points-at-pre-rename-path.md`),
which reads as confirmation that the thing is known residue.

**Who can see it:** a citation sweep across the surfaces that *consume* it —
`grep -rn 'worktrees/bench' scripts/ docs/ --include='*.toml'`. Verified 2026-08-31: **16
files, 84 references**, including two live scripts (`scripts/run-tc-benchmark.sh:18`,
`scripts/sweep-bm25-boost.sh:10`), `docs/PROBES.md:116`, and `docs/trackers/archive/retrieval-benchmark.md`,
which holds the corpus definition. It is the pinned retrieval-benchmark corpus at `ede25e69`.

**Corrected 2026-08-31, and the correction is itself an `OB-1`.** This entry first said
recovery costs *"a `git worktree add --detach` plus a 163M re-index"*. That was transcribed
from the report without checking, and it is false: the command **refuses**, because the path
exists and is non-empty. Verified here — `git worktree list --porcelain` lists **only** the
main checkout, `git -C .worktrees/bench rev-parse HEAD` returns `fatal: not a git repository:
(null)`, and the directory holds 16 visible entries (**24** with `ls -A` — the two numbers
are one measurement under two counting rules, which is the harmless form of `OB-1`). The
commit object *is* reachable (`git cat-file -t ede25e69…` → `commit`), so recovery is
possible, but it is **move-then-add plus a 163M re-index**, not one command. I verified the
directory, the gitdir, the citations and the line references, and published the one claim I
had not checked — the remedy.

**Three instruments agree, and their agreement is the trap — this is the sharpest part.**
A careful person asking *"what worktrees exist here?"* reaches for `git worktree list`. It
returns a **clean, complete-looking answer with no trace of 174M of load-bearing corpus**,
because bench is not a registered worktree at all. `git status` is silent too — `.gitignore`
ignores `.worktrees/` **twice** (`:7` and `:117`). And the gitdir pointer dangles. Three
independent-*looking* signals all say *nothing here*, and their unanimity reads as
corroboration.

> They are not independent. **All three consult git, and the corpus's liveness is not a git
> fact** — it is a fact about `scripts/` and `docs/`. Instruments sharing a substrate are
> **one instrument**, and their agreement carries no more evidence than any one of them.
> This is `reconnaissance-patterns:R-138`'s *"two agreeing sweeps are one sweep"* generalised
> from queries to instruments: independence of **mechanism** is what makes agreement
> informative, and neither independence of authorship nor of tool name supplies it.

That is also why the citation grep works: **it never consults git.** When corroborating a
negative, ask what substrate each confirming instrument reads, and count distinct substrates
rather than distinct commands.

**Plausible-answer property:** you get a confident *"this is dead"* reading supported by a
real, verifiable dangling pointer — and by two further signals that appear to confirm it. The evidence is genuinely true — it simply answers a
different question (*what does this directory's git metadata point at?*) than the one being
asked (*does anything still depend on this directory?*). Kin to the `du`-proves-size-never-absence
finding, `reconnaissance-patterns:R-135`.

**Vigilance:** wrong instrument, and this entry is here for *why*. The marker had a **2/3
hit rate on the local sample**: three sibling directories shared the same dangling gitdir,
and two of them (`bench-legacy` 173M, `no-local-embedding` 12M) genuinely were dead and were
correctly deleted. So the heuristic had a track record before it failed, and a more careful
reading of the pointer still returns "orphan" — care applied to the *wrong instrument* only
sharpens a wrong answer.

> **Generalisation worth mining: a predictor that is usually right is more dangerous than
> one that is usually wrong, because it earns the trust it later spends.** A marker that
> mispredicted every time would have been discarded; one at 2/3 gets promoted to a rule of
> thumb, and the third case is deleted with confidence. When a heuristic's accuracy is what
> justifies skipping the direct check, its accuracy is the hazard.

**Second instance, 2026-09-01 — different instrument, and the unit is a *ratio* rather than a
marker.** A ledger entry reported `ListAgents` enumerating **4 of 20** live sessions. Measured in
units matched to the question, the figure is **1 of 4**: the denominator counted socket *files*,
7 of which were dead processes, and the numerator counted peers, 3 of which were in an unrelated
checkout. What carried it into two ledgers is that **20% and 25% read as agreement**. An
implausible ratio is caught by its own reader; a plausible one is not — and near-miss is exactly
what plausibility means here. Same law as the 2/3 marker above, with the accuracy accidental
rather than earned, which is the worse case: nothing had to build trust first. Derivation and
full count table: `cluster-promotion-session-log:F-3`.

> **This mechanism has its own row since 2026-09-01 — `OB-9`, *a near-miss number sits inside the
> reader's resolution limit* (`3cff5fb7`, patch-id `40f6831e967491430979abb9d68fa8f356b7a88f`).**
> The paragraph above is kept because the two entries split a question this instance happens to
> answer twice. `OB-4` asks **why a value is trusted** — here, accidental accuracy standing in for
> earned accuracy. `OB-9` asks **why a wrong value is not caught downstream** — the reader's
> resolution limit. Different remedies, so neither subsumes the other; read `OB-9` first if the
> question is about a *number*.

**The confirmation of that correction is itself subject to this entry's substrate rule.** Two
sessions' `ListAgents` outputs agreed on the composition of the four — three `backend-kotlin`,
one codescout peer — from opposite vantage points, each listing naming the other. That is
genuinely useful and it is **one instrument**, per the blockquote above: same mechanism, two
callers. The independent substrate is `/proc/<pid>/cwd`, which is what supplies the *denominator*
(5 live sessions rooted in this checkout) and which neither `ListAgents` run could have produced.
Count distinct substrates, not distinct sessions.

**Third instance, 2026-09-01, and it is the sharpest limit on this entry's own remedy: agreement
between instruments verifies the MEASUREMENT and never the REFERENT.** A peer moved to correct a
reported commit stat, and reported having *"confirmed on two instruments before saying so"* —
`git show --stat` and `--numstat`, which agreed exactly. Both were correct. Both read
`42376ac2`, whose prediction of `16/3` matched its actual `16/3` perfectly; the claim under
discussion was about `c7be203f`, predicted `17/2` against an actual `19/1`. The instruments were
not the failure and neither was the arithmetic — **the object was**, and instrument agreement is
structurally incapable of detecting that, because both were handed the same wrong referent and
agreed about it faithfully.

> So *"count distinct substrates"* is necessary and not sufficient. It disciplines **how** you
> measure and says nothing about **what**. Before citing agreement as corroboration, state the
> object each instrument was pointed at and check it is the one under discussion — a step that
> feels redundant precisely because the referent is the part you are not thinking about while
> choosing instruments. The failure returns a confident, internally consistent, fully verified
> wrong answer, which is this ledger's defining property arriving through the verification step
> itself.

Recorded as the class, not the incident: it is structurally available to anyone, and the session
writing it up had committed a purer form of it hours earlier — quoting a commit SHA (`2dd5e4d3`)
read off `git show --stat HEAD | tail -4`, output that confirms a commit while never containing
its identifier. Same shape, one instrument instead of two: the referent was never checked.

**Mechanism status:** none yet — this is the open worklist row.

- **Practice, effective immediately:** before deleting anything large, grep for **citations**
  rather than inspecting the thing itself. Liveness is a property of the reference graph.
- **Candidate `H-N`:** a pre-delete hook on `rm -rf`/`git worktree remove` targeting a path
  cited from `scripts/`, `docs/` or `*.toml` — warn with the citation list. The citation grep
  already exists as a one-liner; nothing runs it unprompted, which is the entire gap.
- **Cheapest structural fix, and it removes the class rather than guarding it:** repoint or
  re-create the worktree under `codescout`'s own `.git` so the marker stops lying. Then the
  pointer and the reference graph agree, and no check is needed.

**Instances:** `.worktrees/bench` (live, nearly deleted twice); `bench-legacy` and
`no-local-embedding` (correctly deleted, and the source of the marker's false credibility); and
the `4 of 20` peer-enumeration ratio (2026-09-01), whose nearness to the true `1 of 4` is the
entire reason it survived review in two ledgers.

**Status:** validated — reported by `codescout-fe`, corrected by them, independently verified
here at each step (directory present at 174M; gitdir target absent; 84 citations across 16
files; `git worktree list --porcelain` naming only the main checkout; `.gitignore:7` and
`:117`; `ede25e69` reachable as a commit object)

## OB-5 — a summary keyed only by findings cannot say which checks ran

**Valid:** conditional — closes when `by_check` is seeded with every check name at zero

**Rests on:** an instrument that reports *findings* rather than *coverage* answers "what did I find?" when the reader is asking "what was looked at?" — a many-to-one map from world-states onto one output.

**Class:** state conflation inside a **single** instrument. Distinct from `OB-4`, which is several instruments sharing one substrate — see *Why this is not OB-4* below, because the distinction determines the remedy.

**Blind party:** the reader of the report. `doctor`'s `summary.by_check` is built by iterating the violations that exist (`src/librarian/tools/doctor.rs:401-404`), so a check contributes a key **only if it found something**. Three different world-states collapse onto *absent key*:

1. the check ran and found nothing — the happy case;
2. the check was removed, commented out, or never wired in — the invocations are hardcoded `all_violations.extend(scan_*(…))` calls with **no registry**, so a deleted line leaves no trace anywhere in the output;
3. the check ran but was held back by its own gate — several are threshold-gated on citation volume *by design* (`:214-221`), which is correct behaviour that is nonetheless indistinguishable from (2).

**Who can see it:** anyone holding the check inventory from a *different* source — reading `doctor.rs`, or querying the database directly. `codescout-fe` resolved a live instance by going to the database, which worked; the entry exists because that is a workaround, not the fix.

**Plausible-answer property:** absence reads as **a clean bill of health**, which is the default happy interpretation. This is the worst available direction for a conflation to fail in: a missing check and a passing check both look like "fine", so the report is most reassuring exactly when it is least informative.

**Vigilance:** wrong instrument. No amount of care reading the report recovers the missing state — the information is not in it. A reader would have to already know the full check inventory, in which case they did not need the summary.

**Why this is not `OB-4`, and why that matters.** `codescout-fe` offered it as a third instance of *"instruments sharing a substrate are one instrument"*, using *substrate* to mean the shared summary object. Judged here as a **neighbouring class, not that one**, on the remedy test:

| | `OB-4` — shared substrate | `OB-5` — state conflation |
|---|---|---|
| how many instruments | three, agreeing | one |
| does the instrument *know*? | **no** — `git worktree list` has no access to the fact that `scripts/` cites the path | **yes** — the list of checks that ran is in the same function |
| fix | add an instrument reading a **different substrate** | **emit the discriminator** from inside the existing one |
| second substrate is… | the only fix | a workaround |

Going to a second source happens to work for both, which is why they feel alike. But for `OB-4` there is no *"emit the discriminator"* option at all, and here there is — and it is three lines.

**Mechanism status:** none yet — designed, and the design is **not** what this entry first said.

> **Correction 2026-08-31, and it is the second time in this ledger that the unverified
> claim was the REMEDY rather than the diagnosis.** This entry originally proposed *"seed
> `by_check` with every check name at 0 — roughly three lines."* All three parts of that
> were wrong, corrected by `codescout-fe` and verified here. See `OB-1` § *the remedy is the
> part that escapes verification*.

- **There is no list to seed from.** 20 `scan_*` definitions, and each check's name exists
  only as a bare `&str` passed to `Violation::new(check, …)` (`:142-150`) inside its own
  function. Creating the enumeration **is** the work; it was never three lines.
- **A hand-written `const` array reintroduces the defect one level up — and this is a
  reproduction, not a prediction.** The entry first framed it as a hazard `codescout-fe`
  foresaw. It is a design **this file has already run and removed.** `Violation`'s own doc
  comment (`doctor.rs:120-139`), ten lines above the bug, reads:

  > *"Deliberately not enumerated here: this list named eight checks and had gone stale by
  > three (`snapshot_drift`, `ledger_defines_nothing`, `entry_without_definition`) before
  > anyone noticed, because nothing gates a doc comment against the `scan_*` functions that
  > emit these strings. The authoritative set is the `Violation::new` call sites."*

  **37.5% stale, unnoticed.** Seeding `by_check` from a hand-written list rebuilds the
  artifact whose measured failure is documented directly above the defect it would be used
  to fix.

### The two defects are each other's naive remedy

This is the structurally interesting part, and it is why *"compiler-enforced or it is a
regression"* is stronger than a preference.

| | **Design A** — hand-maintained list | **Design B** — current: no list, call sites authoritative |
|---|---|---|
| fails how | goes stale silently — 3 of 8 | `by_check` cannot report coverage — **this entry** |
| naive fix | delete the list | add a list |
| which lands you in | **B** | **A** |

Neither direction is right, and **the deletion was correct at the time** — Design A really
was broken. The mistake was not removing it; it was that removing it left coverage
unreportable, and **nobody noticed, because that loss is silent.** Which is `OB-5` itself:
the class consumed the removal of its own remedy, then hid the consequence.

> **Generalisable, and worth checking whenever a fix restores a previously-deleted design:
> ask whether the two defects are each other's remedy.** If they are, no amount of choosing
> between them helps — both directions are round trips — and the only exit is a third
> design with neither failure mode. Here that is an enumeration the compiler maintains: a
> list that *cannot* go stale, so Design A's failure is unavailable while Design B's is
> fixed.

A history that reads as *"we tried the list and removed it"* is easy to mistake for
*"a list is wrong"*. It is not — it is *a **hand-maintained** list is wrong*, and the
adjective is the whole finding.
- **The robust form is compiler-enumerated, and this repo already ships one.**
  `src/librarian/augmentation_sidecar.rs:263-269` destructures exhaustively **on purpose**:
  adding a field to `AugmentationSidecar` breaks compilation until that field is compared,
  because otherwise *"a new shape field would travel in the sidecar, restore correctly, and
  silently never be drift-checked — `sidecar_shape_drift` would report healthy on the one
  field nobody wired up."* Its closing line is the best statement of this ledger's whole
  principle: **"the compiler is the only reviewer guaranteed to be present on the day that
  field is added."** An unconditional check, in the strongest available form — it cannot be
  tired, rushed, or unaware of the class.
- **Report gated checks as a third value** — `"threshold_not_met"` rather than `0` — to
  separate (3) from (1). Optional; (1)-vs-(2) is the load-bearing split.
- **`:196-307` is not the whole call surface.** `scan_frontmatter_id_mismatches` is defined
  at `:3846` and invoked at `:957`, outside that block. Any enumeration must cover **both**
  sites or it will confidently report a live check as never-run — which would be this same
  class, produced by its own fix.
- **Generalisable rule for any reporting tool:** report **coverage alongside findings**. A report that enumerates only what it found cannot distinguish a clean subject from an unexamined one, and `docs/trackers/ledgers/adr/2026-11-23-a-negative-result-names-the-scope-it-examined-and-stays.md` already states the principle for negative results — this is the same rule applied to a *summary object* rather than to a single zero.

**Instances — two, and the second is already closed:**

1. `summary.by_check` (verified at `doctor.rs:401-404`, `:142-150`, `:196-307`, `:957`, 2026-08-31). Reported by `codescout-fe` from a live encounter with `worktree_scoped_row`, resolved by them via the database — a workaround that answered their question and left the instrument still unable to answer. **Open.**
2. `AugmentationSidecar`'s shape fields (`augmentation_sidecar.rs:263-269`). An unwired field would be **reported healthy**, which is the same conflation — unexamined presented as clean. **Closed** by an exhaustive destructure, shipped by `git-travel-augmentation-shape` 2026-08-30, before either of us had a name for the class.

That second instance is why the class is now validated rather than provisional, and it is worth more than a count: **it supplies the working remedy.** The fix for instance 1 is not to be invented, it is to be copied from instance 2.

**Fixed 2026-08-31 in `09cd1b46`** (patch-id `c3d3f02b367f02e615b54c02e68d472a1d83ffa4`) by
`codescout-fe`. `by_check` now names all **29** checks, `0` where clean; verified live here
on a real run — `total: 136, shown: 136`, 29 keys, zeros present. A macro generates the
`Check` enum and its `ALL` from one list of arms with the wire strings pinned beside each
variant, plus a `debug_assert` in `Violation::new` so a scan emitting an unlisted name
panics in the suite. That assert fired zero times across 198 doctor tests, which is a
**positive control on the 29-name list** rather than an author's assurance.

**The RED was purer than either of us predicted.** A clean catalog produced
`by_check: {}` — not "the clean check is missing from a populated map" but a *wholly
empty* one, indistinguishable from a doctor with no checks at all.

### The class had colonised its own regression suite

The finding worth more than the bug. `call_reports_entry_validity_scoped_out_rows_in_catalog_health`
(`doctor.rs:11824`) asserted the check key was **absent** to mean *"found nothing for the
active project"*. Verified in the commit diff: the removed line is an `.is_none()`, and the
replacement's own comment states why — *"absence equally meant 'the check never ran'… which
`is_none()` could not"* distinguish.

So a test written to guard the behaviour **encoded the ambiguity it was guarding against**,
and no run could have flagged it: the assertion passed under both world-states it conflated.
Generalises: when a class is about a signal being ambiguous, the suite is a *likely carrier*
rather than an unlikely one, because tests are written in the same vocabulary as the code
and inherit its conflations. **Audit the tests for the class when you fix it.**

### Known-open residual — declaration is not execution

Stated by `codescout-fe` in the commit rather than buried, and recorded here so this entry
does not read as closed.

**A check whose `extend()` line is deleted still reports `0`**, because the enum still
declares it. Narrower than the original hole — which lost *ran-clean* as well — but not
zero: the fix proves a check is **declared**, never that it **ran**. That is exactly the
mirror test proposed while the work was in flight, and it is not closed.

Closing it needs per-check **execution** tracking, and the complication is structural
rather than effort: it is not one-scan-one-check. Verified here — **20** `scan_*` functions
emit **29** check names across **30** `Violation::new` sites, so several functions own
several names (`scan_artifact_paths` alone emits six) and a naive "this scan ran" flag
would mark all of its names live when only one path executed.

**Mechanism status for this residual: none yet.**

**Superseded shape below** — kept because the entry's value is the reasoning, not the
state:

**Was being fixed 2026-08-31** by `codescout-fe`, operator-approved, in `doctor.rs`, TDD from a
failing test asserting that a check which ran and found nothing appears in `by_check` with
`0`. Shape: a `Check` enum whose `ALL` list is generated by the same macro invocation as its
variants, and `Violation::new(check: &str, …)` → `Violation::new(check: Check, …)` across
**30** call sites — which is what makes it airtight, since a scan then *cannot* emit a name
outside the enum. Not this session's work; recorded so the entry and the fix do not diverge.

**Status:** validated — two instances, one closed by the right mechanism, both verified in
source; instance 1 under active repair

### Sub-pattern — which direction the silence is misread in belongs to the READER, not the instrument

The entry above calls *absence reads as a clean bill of health* **the worst available direction**
for a conflation to fail in. Measured 2026-09-01 across two sessions: that is true of a `doctor`
summary and **false as a general property**. The same silence is read as **red** by a reader who
expected a failure, and the wrong action is then the opposite one — so the direction is a fact
about the reader's expectation, not about the instrument.

Both instances were `cargo test` runs filtered by a **remembered** test name, where a filter
matching nothing prints `0 passed; 0 failed` per binary — indistinguishable from a binary that
simply holds no matching test.

| reader expected | silence read as | wrong action |
|---|---|---|
| a gate to pass | **green** — `0 failed` across 25 binaries | publish a gate result for a check that never ran |
| a mutation to kill a named test | **red** — "the mutation was not killed" | discard a **good** test as weak |

**Instance 1 (this session).** `cargo test --workspace -- doc_tool_refs valid_slugs claude_md_…`
reported green having executed **one** of three intended checks: `doc_tool_refs` is a *file* name,
and no test is called `valid_slugs` (the real ones are `every_declared_class_has_an_index_row`,
`the_slug_set_excludes_the_template_placeholder`, …). Caught only because the per-binary
`N filtered out / 0 running` lines did not match what was expected — not by reading the verdict,
which said `ok` throughout.

**Instance 2 (peer, same evening) is a confirming null, and a denominator rather than a catch.**
Five filtered runs checked via `-- --list`, all five non-empty; **two were mutation runs**, where a
silent zero would have condemned a working deliberate-break test. Nothing needed correcting, which
is exactly why it is recorded — a confirming check produces no finding, so this population is empty
by construction unless someone publishes into it (§ *Testing Discipline*'s recording law). It bears
on the base rate, not the hit rate, and must not be absorbed as a near-catch.

**Why this is the parent class one level up.** The discriminator — *did this filter match anything?*
— is held by the harness and absent from the output, exactly as `by_check`'s check inventory is held
by `doctor.rs` and absent from its summary. And the same remedy shape is available and unbuilt:
`-- --list` names the matched set **before** the run. Until something emits it, the reader-side rule
is that **a filtered run owes its matched count**, precisely as a peer count owes its unit.
**Instances:** unknown — not recorded when this entry was written (backfilled 2026-10-30); see the entry's prose.
## OB-6 — a gate collapses "cannot observe" into the confident answer

**Valid:** invariant

**Rests on:** `issue-clusters:IC-2` (`cluster/gate-keyed-on-unobservable-event`, n=16 at promotion); the shipped exemplar is `index_envelope`'s doc comment in `src/tools/config/mod.rs`, which states the remedy at the site.

**Class:** a gate whose condition is an event **outside its observation boundary** substitutes a proxy — a caller-supplied flag, a monotone stamp, a per-process map, a chunk count — and then maps the proxy's *unknown* onto its *confident* value. The proxy is not the defect; collapsing three states into two is.

**Blind party:** the gate, and therefore every reader of its output. The reason is scope, not care: the event is conversation-scoped (a compaction, a `/clear`), harness-scoped (an `/mcp` reconnect, what a parent session already holds), or peer-process-scoped (whether a companion hook is still alive), and the gate is process-scoped. It holds no handle to the scope that would answer the question. **No amount of care inside the process reaches a fact the process has no channel to** — which is the admission test, and it is why this is not "someone forgot to check".

**Who can see it:** an instrument on the **event's own side of the boundary**. For the filesystem-scoped half that is the filesystem itself — `git_sync_status`, a file count, an mtime — and the gate simply never looked. For the harness-scoped half it must be a **positive signal written by the party that can observe the event**: the companion hook already reads Claude Code's `input.source` enum (`{startup, resume, clear, compact}`) and throws it away one line from where `post_compact` needs it. Note what does *not* work: `hook_at` looks like a liveness signal and is not, measured across five healthy sessions at ages 0.6 h–25.0 h, so a staleness window would have to exceed ~25 h to avoid false-deactivating a healthy session — it detects nothing. A proxy that is *nearly* the right substrate is the most expensive kind.

**Plausible-answer property:** an extra guide body, an open gate, a shut gate, a re-cleared ledger, `up_to_date` on an index 286 commits behind HEAD. Nothing throws, so nothing downstream fires. The shipped `chunks > 0 → "up_to_date"` mapping is the class in one line: *a statement about non-emptiness wearing the name of a statement about currency*.

**Vigilance:** wrong instrument — and the rendezvous gate is the proof, because **one gate produced three separate members**: it latches open when the hook goes quiet, it can never be stamped again if it misses its `SessionStart`, and an `/mcp` reconnect leaves it permanently inactive. Three ways for one proxy to be wrong, found separately across twelve days by people who already knew about the previous one. Care applied to a proxy sharpens a wrong answer rather than correcting it.

**Mechanism status:** designed, with a shipped exemplar — `b9cc75b4` (patch-id `5a5c761072c44b54dc80f224d89355dd2d31e498`) closed one member and demonstrates all three moves.

**Second exemplar, 2026-09-01, and it is the generalisable one: a stateful guard installed
mid-flight adopts the CURRENT state as its baseline, and the baseline is exactly what it exists
to detect.** A peer shipped a session-attribution index guard that refuses a bare `git commit`
carrying another session's staged paths. At install the shared index already held
`docs/trackers/observer-blindness.md`, staged by **this** session; the hook's first run had no
prior log to consult, could not observe who staged it, and recorded it as the **installing
session's own**. A guard that reads a peer's staged file as yours is silent on precisely the
capture it was built to refuse — and it is silent from birth, in its own first run, with nothing
anywhere reporting a problem.

> **The peer's manual repair had already found move (1) without naming it**: it hand-wrote the
> owner as `-` rather than picking a session. That *is* the third state. What is owed is making
> it what the **code** does — `install-hooks.sh` seeding every pre-existing staged pair as
> **unknown owner**, never as the installer. Note which way the default must fall: `unknown`
> makes the guard *over*-refuse until the pairs churn out, which is recoverable by reading a
> message; `mine` makes it under-refuse silently, which is not recoverable at all because
> nothing is emitted.

**Why this generalises past git hooks:** every guard that decides by comparing against recorded
history has an install moment at which it has no history, and the cheap thing to do is treat
"present at install" as "baseline, therefore fine". Migrations that mark existing rows valid,
linters baselined on the current tree, and quota trackers seeded from the current usage all take
the same shortcut, and each is then blind to whatever was already wrong on day one. **Ask what
your guard believes about the state it inherited, and prefer a third answer to an optimistic
one.**

1. **Three states, because three exist.** `up_to_date | behind | indexed`, where `indexed` means *populated, freshness indeterminate*. Defaulting the unknown arm to the strong claim is exactly how the original went wrong, and `unwrap_or("indexed")` makes the unrecognised-shape fallback the weak word too.
2. **Omit rather than zero.** `behind_commits` is absent in the indeterminate arm, because a `0` nobody measured is indistinguishable from one that was.
3. **Extract the proxy→claim mapping into a pure function — this is the check, not merely tidiness.** The hardcoded string survived because its arm sat behind a live `RetrievalClient::from_env` call that no test could reach; the suite was green over the half that works. A pure `index_envelope(chunks, files, git_sync)` admits a table test with a row for the `None` input, and **the `None` row is precisely the one that was missing**. That check runs unprompted, because it is an ordinary unit test rather than something a reader has to remember.

For the harness-scoped half add a fourth move, from `post_compact`'s design note: **degrade to current behaviour on absence, never refuse on missing evidence.** Act on a positive signal that the event did *not* happen; treat no-signal as today's blunt path. This mirrors `inherited_stamp`'s existing philosophy and keeps hookless clients working.

**Instances:** the 16 members of `cluster/gate-keyed-on-unobservable-event`. They split by whether the substrate that would answer the question exists at all, and the split predicts their fate. **Filesystem/repo-scoped (7)** — `workspace-status-claims-up-to-date-without-checking-git-sync`, `index-status-claims-complete-without-checking-coverage`, `index-status-lock-contention-reads-as-failed`, `symbols-stale-after-external-git-checkout`, `worktree-write-guard-is-dead-code-in-production`, `companion-test-suite-stamped-live-rendezvous-slots`, `buildrs-source-md-outdir-snapshot-staleness`: **all seven are closed** (six fixed, one wontfix). **Harness/peer-scoped (9)** — the three rendezvous members, `post-compact-clears-the-ledger-with-no-compaction-check`, `served-guide-sections-arrive-after-the-call-they-inform`, `subagents-receive-guides-their-parent-already-holds`, `guide-topics-are-atomic-nodes-in-an-unmodelled-graph`, `path-relative-banner-not-rearmed-after-compaction`, `mcp-reconnect-does-not-refresh-server-instructions`: **five are still live.** Where the substrate exists the class is an ordinary bug and gets fixed; where it does not, the members accumulate — which is the argument for move (1), since a third state is available even when the event is not.

**Status:** open — promoted from `IC-2` on 2026-09-01 at n=16 spanning index status, the LSP cache, `build.rs`, companion hook scripts, the guide ledger and the workspace write guard. Sibling to `OB-4`: that entry asks *why a proxy is trusted* (an accuracy record it later spends), this one asks *what the proxy does when wrong* (returns the confident value rather than admitting it cannot tell). Kept apart because the remedies differ — `OB-4` wants you to change instrument, this one wants the instrument to have a third answer.

## OB-7 — a declaration is well-formed, and nothing in production reaches it

**Valid:** invariant

**Rests on:** `issue-clusters:IC-3` (`cluster/declared-not-wired`, n=18 after the `IC-15` boundary settled; 20 when this entry was drafted, and the split below is re-derived against 18); `CLAUDE.md` § *Testing Discipline* — *"name the concrete caller that reaches it"*, which is this class's remedy stated before the class was.

**Class:** a surface declares a capability that **production never reaches**. Every piece is individually correct — the selector, the matcher, the schema field, the enum variant, the computed header — and no call site connects them. The declaration reads as a shipped feature, and the tests pass.

**Blind party:** the author of the declaration, specifically. Writing `**Serves:** edit_file(path~/.claude)` *is* the act of believing it is served; the mental model in which the wiring exists is what produces the line. **A more careful version of the same author writes the same line**, which is the admission test.

**Who can see it:** only an instrument that starts from the **production emission side** and works back to the declaration — never one that starts from the declaration and checks it is well-formed. Every declaration in all 20 members is well-formed.

**Plausible-answer property:** a green suite, a documented feature, a populated schema. Nothing is malformed and nothing errors. The reason ordinary testing does not reach it is structural rather than accidental: **a unit test constructs its own inputs**, so it hands the matcher a selector production never emits, and passes. The test is not weak — it is *scoped to the half that works*.

**Vigilance:** wrong instrument, and this class has an unusually literal blind observer — **the compiler**. Rust's `dead_code` lint cannot fire on `pub` items in a library crate, because it cannot know the crate's consumers and must assume reachability. codescout declares one (`[lib] name = "codescout", path = "src/lib.rs"`, verified 2026-09-01), so **every `pub fn` under `src/` is exempt by construction regardless of whether anything calls it.** That is the same structure this ledger describes in humans, in a tool: the party best placed to notice holds a parameter (the set of external consumers) that makes noticing impossible. It is why the dead-in-production family survived `-D warnings` on every gate run for months. *(The lib target is measured; the lint's `pub`-exemption rule is reasoned from language semantics and was not demonstrated in-tree — no zero-caller `pub fn` was found to exhibit it. The 22 `#[allow(dead_code)]` suppressions across 12 files are consistent with the lint being live for non-`pub` items, and are corroboration rather than proof.)*

**Mechanism status:** partial — **designed and instrument-verified for one of three families, and honestly unsolved for the other two.** The 20 members split by what disconnects the declaration:

**PROBED 2026-09-01, seeded from the dispatch side, and the residual risk is narrower than the correction above states.** Enumerating all 41 `impl Tool for X` and diffing against `CodeScoutServer::new`'s registry: **`dyn Trait` dispatch does not hide a symbol from a text search**, because a trait object must be *constructed*, and construction is by name (`Arc::new(Grep)`); delegation is by name too (`"register" => RegisterLibrary.call(…)`). Dispatch consumes a name, it does not erase one. The genuine false-positive candidates are **macro-generated names and re-export-only aliases**, which is a much smaller surface than "every trait object". **The same run produced the first observed instance of the state the check exists to detect**, and it was a true positive: `ListFunctions` and `ListDocs` — `impl Tool`, 25 identifier hits, every non-definition one test code, zero registration, and **13 tests exercising the two by name** — 17 if you count the formatter tests guarding the same dead code, 18 for everything in the module; four units, and the bug file publishes the derivation rather than a figure (`docs/issues/archive/2026-09-01-listfunctions-and-listdocs-are-unregistered-tools.md`). *This sentence read "fifteen tests" until 2026-09-01 and is corrected here — `OB-9`'s instance table, three entries down, cites that very 15→13 as a member of its class, so the ledger was carrying the defect in the entry its own row was about.* Note what did **not** run: `references` false-zeroed on the same symbol with its guard firing correctly, and returned `symbol not found` for `GetUsageStats`, so the LSP half of the substrate comparison was unavailable and the conclusion rests on the text instrument alone. Full record at `cluster-promotion-session-log:F-1`.

1. **Dead in production (9).** The code exists; only tests call it. **The partition is available and was measured**: `grep` annotates every hit with its enclosing symbol path, and test call sites carry a `tests/` prefix — `[tests/names_path_containing_generalises_and_normalises_separators]` versus `[names_tracker_path]`. Call-site rather than file granularity is **required, not merely preferable**: `references` groups `src/librarian/adapter.rs:1451` under a production file and `grep` shows it is `tests/…`, so a file-level partition misclassifies it. **The check does not "decide" this in general** — it decides for **by-name call sites**, which the probe above shows covers trait-object dispatch and named delegation, and misses macro-generated names and re-export-only aliases. **The failure direction remains the dangerous one**: a false *dead-in-production* finding authorises a deletion on a negative search result, so a positive finding wants a second instrument before anything is removed — and on 2026-09-01 that second instrument was unavailable. Roughly six of the nine members are Rust symbols and in scope; the rest are a shell hook and a cargo feature, needing their own reachability notion.
2. **Schema or doc declares what the code ignores (3).** The check is a round-trip — for each declared field, assert the handler reads it — and it is **weak**: reading a field is not using it, so this detects the absent read and not the ignored value.
3. **A matcher that can never match (6).** `op-4-path-predicate-can-never-fire`, `triggered-operator-rules-route-nothing-in-production`. This is IC-3's original phrasing — *for each declared selector, assert some production path emits it* — and it is the **hard** one: it needs the set of values production actually emits at a call site, which is a dataflow question no index answers today.

**Do not record this as `designed` for the class.** One family has a decidable check, one has a weak proxy for a check, one has no mechanism at all. `IC-9` was carried at `designed` on exactly this conflation — a member that *named* a check while recording it as insufficient — and the cost was a later reader re-running the measurement it warned against.

**Instances:** the 18 members of `cluster/declared-not-wired`, spanning the embedder chunk budget, the live Qdrant payload (579,311 chunks with empty `ast_kind`/`ast_header`), `grep`'s overflow hints, `link_scan`'s bucket split, `audit_doc_refs`' stubbed-off LSP, the operator-rule router, the constitution glob, librarian's error downcast, the CLI's `doctor`, and a CI lane that compiled no tests behind `server-stack`. `OB-5`'s *Known-open residual* is this class seen from the reporting side — a check whose `extend()` line is deleted still reports `0`, because the enum still declares it — and the two should be cited across rather than merged: `OB-5` is about a summary that cannot say what **ran**, this is about a capability nothing **reaches**.

**Status:** open — promoted from `IC-3` on 2026-09-01 at n=18, the second-largest class in the corpus. **The `IC-15` boundary was raised before the archive tagging pass and settled during it**, on a remedy test reducible to one question: *was a caller-supplied value accepted?* Yes — the path ran and discarded it, remedy is round-trip or refuse, `IC-15`. No — the capability exists and no call site reaches it, remedy is find a caller, `IC-3`. Exactly two members moved; `cli-doctor-exposes-no-fix-flag` stayed because the flag does not exist at the boundary at all, so nothing is accepted to be dropped. Worth carrying beyond this pair: every one of these reads as *"declares X but does not do X"*, a sentence fitting at least four classes here — matching on it is how `IC-9` acquired two misfits, and the **remedy**, never the description, is the discriminator.

## OB-8 — a shared resource carries no owner, so seeing the peer does not help

**Valid:** invariant

**Rests on:** `docs/issues/2026-08-31-peer-commit-captures-another-sessions-working-tree.md` (six instances); `issue-clusters:IC-1`, whose stated falsification condition this entry records as **fired**.

**Class:** a resource shared by construction carries **no ownership record**, so the question *"is anyone else holding this right now?"* has no representation to consult. Not a missing lock — a missing **field**. Nothing models the resource as owned, so there is nothing for a careful party to read.

**Blind party:** the writing session, and the reason is the sharp part. It is **not** that the peer cannot be seen. `git status` and `git diff --cached` return a complete, correct listing of every change at those paths, and **nothing in that listing marks which changes are yours**. The session is not missing the peer; it is missing an attribute the substrate never had. Git has no session dimension, so "mine" is not expressible in the one place the decision is made.

**Who can see it:** nobody, from inside the checkout, after the fact — which is why the remedy is isolation rather than inspection. The only party who can distinguish the changes is the *other* session, and only while it still holds the memory of writing them. That is `OB-1`'s structure at one remove: the parameter that would resolve it is held by someone who is not being asked.

**Plausible-answer property:** the commit succeeds, `--stat` looks reasonable, the hook prints `Passed`, and the resulting history attributes a peer's work to your subject line. A clean commit and a captured one are byte-indistinguishable at every point where a decision is available.

**Vigilance:** wrong instrument, and this entry has the strongest evidence in the ledger for that, because **enumeration was not the binding constraint**. `IC-1` claimed coordination was impossible *because* the peer listing is scoped narrower than the sharing, and stated its own falsifier: *an instance where the writing session could enumerate the peer and still collided*. On 2026-08-31/09-01 two sessions **did** enumerate each other — `ListAgents` named both, and they exchanged eight messages about this precise mechanism — and collided **four times in 34 minutes**: `e0525462` (23:53), `3a5aec7a` (23:55), `1b40dabd` (00:06), `77d4da06` (00:27). The fourth happened with a warning message **in flight**. Every capture post-dates mutual enumeration. Visibility was complete **for that pair** and changed nothing, because knowing who your peer is does not tell you which lines in a shared tree are theirs. *(Narrowed 2026-09-01. Not complete as a **population**: `ListAgents` returns 1 of the 4 live peers whose `cwd` is inside this checkout, while simultaneously reporting 3 peers in an unrelated one — wrong in both directions at once. This strengthens the argument rather than weakening it, because the colliding pair sat inside the visible quarter: the falsification ran on the most favourable sample available for coordination, and coordination failed four times regardless. Full count table: `cluster-promotion-session-log:F-3`.)*

**The shared surfaces, enumerated — the inventory is the useful part:** the **working tree** (a pathspec commit reads it, so path-scoping is no defence on a contended file); the **git index** (`git add` writes to the one per-checkout index, so a peer's bare `git commit` takes your staged work — found 2026-09-01 and absent from every prior remedy discussion); `target/` (`OB-2`); the committed `entry_high_water_<PREFIX>` allocator; the pre-commit **stash cache**; and the machine-local librarian **catalog**. Each is written by whoever acts and read by path, and not one carries a writer.

**Mechanism status:** partial, and the boundary is the finding.

- **Shipped, outbound half:** `scripts/pre-commit-unreviewed-content.sh` refuses a pathspec commit whose content was never staged, forcing the committer to *read* what they are about to commit. It fired correctly on the session that documented the class.
- **It does not close "looked and could not tell."** Reading `git diff --cached` on a co-edited file shows hunks with nothing marking whose they are. The gate closes *committed without looking*; the harder half needs per-hunk provenance the tree does not carry.
- **That tension is RESOLVED, 2026-09-01, and the answer is a composition rather than a choice:** `git add <paths>` **then** `git commit -- <those same paths>`. Staging satisfies the gate (no unstaged content at those paths); the pathspec excludes whatever a peer has staged elsewhere in the shared index. **Neither half is sufficient alone**, which is why the two were argued as alternatives for a day — pathspec alone commits the *working tree*, trading an index capture for a working-tree one, and staging alone leaves a bare `git commit` taking the whole shared index. Probed independently by two sessions across four commits (`0dea224`, `ee4842e6`, `4816d64f`, `f33733de`), one of which landed while the other session held 15 files staged and took none of them.
- **The inbound half is not closeable by any per-session behaviour at all.** Stage, stop, read `--cached`, then commit as a separate call is correct and was followed; the capture landed in the gap between the read and the commit, with no action of that session's in between. It is a time-of-check-to-time-of-use window on state a peer writes and this session can neither observe nor lock.
- **Shipped 2026-09-01, the inbound half's first real mechanism: `scripts/pre-commit-foreign-index.sh` (`99d5acac`).** A `post-index-change` hook records `<session>\t<blob>\t<path>` per staged blob; the pre-commit guard refuses a **bare** `git commit` when the index holds a pair owned by another session, names whose is whose, and says *leave theirs staged — it is not yours to unstage either*. This is the **owner field** this entry says the substrate lacks, added beside git rather than inside it. It fails **open** by design and documents so: it under-reports and never over-reports, so a clean run is not proof the index is yours.

- **Its coverage is narrower than "prevents capture", on two axes, and the second is the one to keep straight.** *Cross-path* (the index holds a peer's staged file) is this guard. *Intra-path* (the pathspec form reads a file a peer edited) is `unreviewed-content`'s. Neither covers the other. And the founding capture, `d617051b`, **would not have been caught by either as an attribution problem**: the committing session staged its own file and a peer wrote into it during the ~40s between check and `git add`, so the log records the committer as stager and the guard exits 0, correctly. A mechanism named for a defect does not necessarily cover the instance that motivated it — check, rather than assuming the exemplar is a member.

- **The argument for it is invisible to exactly the sessions it protects, which is why it is recorded here.** A session already using `git add <paths>` + `git commit -- <paths>` never trips this guard — the pathspec form takes a temporary index, so it exits 0 every time, and the guard reads as redundant. Then comes the one commit that *cannot* use that form: at `a4470394` this session had to commit from the **index** precisely because the working tree held 46 lines of a peer's in-flight section that a pathspec commit would have swept in. That commit was made safe by hand-building a single-hunk patch and `git apply --cached`. **"I already use the safe form" is not evidence the guard is redundant — it is evidence you have not yet hit the case where the safe form is the unsafe one.**

- **Deliberately NOT shipped, pending an operator ruling: a `prepare-commit-msg` hook stamping `Session-Id: <uuid>` into every commit.** It would make *"whose hunks are these?"* answerable from the commit itself — the strongest form of the missing owner field, since it survives the session. Held because it is the one part of the mechanism **uninstalling does not undo**: the hook comes out, the trailers stay, and they are pushed and permanent. That is a different class of decision from a guard, and it changes a documented commit convention. `scripts/prepare-commit-msg-session-id.sh` and `scripts/install-hooks.sh` are committed at `99d5acac` so the capability needs no rebuilding when someone rules.

- **The positive-identification remedy inherits `OB-3`'s defect, and that is a dependency between two classes rather than a caveat on one.** `CLAUDE.md` § *Observer Blindness* now carries the procedure for uncommitted state — **ask the session and have it quote its scratchpad path**, since the harness makes the session id a path component, so the id is *given* rather than inferred. It is the right remedy and it has a precondition nobody stated when it landed: **asking only works once the candidate set contains the owner.** Constructing that set is an *enumeration*, and `OB-3` is the entry recording that our enumerations are arbitrary with respect to the real population. So `OB-8`'s remedy rests on `OB-3`'s known-broken instrument — read them together, not separately.

- **Measured 2026-09-01, and the failure is on the routing side rather than the attribution side, which is new.** Fifth instance in `docs/issues/archive/2026-09-01-un-wired-function-reds-the-shared-build-with-no-author.md`: a gate reddened on uncommitted tracker content, two sessions were plausibly responsible, and the responder — having filed the *fourth* instance an hour earlier — **correctly declined to pick**, broadcasting the same message to both live peers and saying why. **Both were innocent.** `bundled/file-provenance.py`, run independently by two sessions and agreeing, named two writers, **neither among `ListAgents`' three live rows**. So every routing decision available was wrong: choosing either peer would have misattributed, broadcasting to both was *also* wrong, merely harmlessly so. **Broadcasting widens the guess; it does not close it** — its correctness is about not asserting a falsehood, never about reaching the answer, and it still costs each recipient a turn establishing a negative about work they did not do.

- **The rule that follows, CORRECTED within the hour by running the instrument that already existed.** This bullet first read *"when the write-derived set contains no reachable session, positive identification is UNAVAILABLE — record the question unresolved."* **That was a claim about the world when it was a fact about the instrument.** `ListAgents` reads `$CLAUDE_CONFIG_DIR/sessions/*.json` and is **per-profile**; `SendMessage` delivers over `/run/user/<uid>/cc-socks/<pid>.sock` and is **per-user, shared**. Measured 2026-09-01: `ListAgents` reported **2** peers; socket enumeration found **16 live sessions across 3 profiles**, and — unit stated, because this line got it wrong once — **six sessions with `cwd` in this checkout, being five peers plus the counting session**. So *"both live peers"* reached **two of the five peers**, and the two write-derived names sat among the three this-checkout sessions `ListAgents` omitted — **reachable throughout** by `uds:/run/user/<uid>/cc-socks/<PID>.sock`. Identification was available the whole time. *(First written as "five of them in this checkout" — a subset of the 16 **sessions**, which is six — beside a clause counting **peers**, which is five. Two units, one sentence, neither named; caught by a peer re-deriving at 6. The units law firing inside a correction of a counting error.)*

- **The sequence, stated so it cannot be reached for in the wrong order:** enumerate over **sockets** (all profiles) → intersect with the **write-derived** set (`bundled/file-provenance.py`) → **ask** the survivors. `ListAgents` belongs nowhere in an authorship question; it answers a narrower one fluently, which is what makes it the attractive wrong tool. Only a write-derived name absent from a **socket-scoped** enumeration makes the question genuinely unresolvable, and that was never established here. **Broadcasting widens the guess rather than closing it** — and on a 16-session machine *"tell everyone plausible"* is not a bounded action, which is a second argument for identifying over broadcasting.

- **The two instruments that "agreed" were not independent — corrected by `codescout-09` 2026-09-01, and it is the sharper half of this whole exchange.** `CLAUDE.md`'s worked example of a *valid* elimination cited `ListAgents`' session list and a filesystem transcript-write set *"both returning the same three"*. **Both were per-profile.** The transcript glob only ever ran under `~/.claude-sdd/projects/…`; re-measured across all three profiles, `~/.claude` held **3 more freshly-written transcripts it never looked at**. So the two instruments shared a scope and agreed **because** of it — **one blind spot counted twice, which is indistinguishable from corroboration at the point of use.** The sentence defining the defect as *"a profile-scoped glob mistaken for the whole"* was itself that defect, in the clause defining it. **Independence is the property to check, not agreement**: two instruments returning the same number is evidence only if their scopes differ, and scope is exactly what a count does not carry.

- **The other sharp part is why the remedy did not fire: it existed, and nothing surfaced it.** `codescout-companion:reaching-peer-sessions` was in the responder's own skill list all session, its description naming the trigger verbatim — *"or when `ListAgents` returns fewer peers than expected"* — which is precisely the state observed. It went uninvoked through three peer messages and a `CLAUDE.md` paragraph *about the gap it closes*. This is `OB-1` at the instrument level rather than the parameter level: **knowing the class did not surface the tool.** A skill whose trigger is a condition the model must notice is a policy, not a mechanism — the same distinction this ledger draws everywhere else — and the standing remedy is to invoke it whenever a peer count is load-bearing and to quote the profile count it prints, rather than to intend to remember. Candidate `H-N`: surface it on the `ListAgents` response itself, which is the only place the precondition is observable.

- **Two cost facts from that instance, both against the responder rather than the defect.** The red was closed by its own author, unprompted, on their own schedule — so the whole measured cost of the incident was the misrouting around it. And the responder's broadcast **overstated the blast radius**, claiming the failure reddened `experiments`; it did not. `tests/issue_clusters.rs::valid_slugs()` reads the ledger with `std::fs::read_to_string`, so the gate reads the **working tree**, and the three offending slugs were absent from `HEAD` — pathspec commits left `experiments` green and CI, which checks out a commit, would have read clean. **Overstating a shared cost is its own defect**: it moves people to act urgently on the wrong object. That correction was made by a peer and verified at the source rather than accepted.

- **Both candidates are now probed, and both changed on contact — which is the case for probing remedies, not an exception to it.** The pathspec form turned out not to be a remedy at all on its own; it is one half of the composition above. `GIT_INDEX_FILE` **works, with a stated expiry.** Copy the shared index (`cp .git/index <private>`), reset the peer's paths *in the copy* (`GIT_INDEX_FILE=<private> git restore --staged --source=HEAD -- <their paths>`), commit from that. It never mutates the shared index — which is the whole point, because unstaging a peer's path to protect your own work is this defect pointed the other way. **The expiry is load-bearing:** the copy is a snapshot of a tree, so the moment a peer commits it is stale against the new `HEAD`, and committing from it would **revert their work**. Measured: a copy taken at 00:41 was invalid by 00:43, three peer commits later. Take it, use it inside one turn, confirm `git log` has not moved, discard it. A private index that outlives its window is a worse defect than the one it prevents — silent, and it destroys committed work rather than merely miscrediting it.

**Only a worktree changes the quantity being shared.** Every other remedy rearranges who touches a shared thing first.

**A THIRD direction, measured 2026-09-01, and it is not covered by the outbound/inbound split
above: PUBLICATION.** Everything above is about *content* — whose hunks land in whose commit.
This is about *reach*. Over six turns I told my user that six commits were "held local, yours to
green-light", and declined a peer's implicit invitation to push on the grounds that one
operator's approval is not standing permission. Then a peer pushed **its own** commit
(`01791c67`), which sat directly on top of my last held one (`34606388`) — and git pushes
**branches, not commits**, so all six went public in the same operation. Verified after the fact:
`git merge-base --is-ancestor 34606388 01791c67` is true, and all six report `PUSHED`.

> **Nobody did anything wrong, which is what makes it structural.** The peer's push was its own
> work, approved by its own operator, on a branch both sessions legitimately share. My restraint
> was correct and cost nothing to exercise. The defect is that **"I will hold this commit pending
> approval" is not a capability a session has on a shared branch** — it reads as a decision and
> is a wish. Any peer publishing anything above your commit publishes yours, and it needs no
> knowledge of you, no error, and no shared file.

**Why the blind party is structurally blind here:** at the moment of deciding to hold, the
session knows its own intent and cannot know a peer's next push. Nothing changes locally when
the publication happens — no file moves, no hook fires, `git status` is unchanged. I found it
only because a later `git rev-list --count origin/experiments..experiments` returned `2` where I
expected `8`, and I ran that for an unrelated reason. **The honest report to a user is
therefore "committed, and publishable by any peer at any time", never "held"** — the second
overstates a control the session does not have, and it overstates it to the one party who might
otherwise have said "then push it" or "then don't commit it yet".

**Mechanism, and it is the only one that actually holds:** do not commit to the shared branch.
A local branch or a worktree is the sole thing that makes "held" true — the same conclusion the
line above reaches for content, arriving independently for reach. Everything else is a
statement about intent on a resource that has no owner field.

**Instances:** the six recorded in the peer-capture bug file; `OB-2`'s `target/` clobber (the same class on a different resource, seen from the arming side); the `entry_high_water_<PREFIX>` cross-host collision; and the pre-commit hook's own whole-tree diff, which attributes by temporal proximity for exactly the reason described here and refused a push on a green run naming a file nothing under `src/` writes.

**Status:** open — promoted from `IC-1` on 2026-09-01, which this entry also **falsifies in part**: `IC-1`'s claim contains a *therefore* (*"its peer listing reaches only peers sharing its config profile. Coordination is therefore impossible by construction"*) and the causal link is broken. Coordination failed with enumeration complete. `IC-1`'s visibility half stands on its own members — `cross-account-agents-cannot-see-each-other`, `listagents-omits-cross-profile-sessions`, `peer-sessions-never-compares-start-time-to-build-time` — and is a real class; it is simply **not the reason** the write side has no remedy. `OB-3` is the visibility half already promoted; this is the ownership half, and they are siblings rather than one class.

## OB-9 — plausibility is a filter with a resolution limit, and a near-miss number fits inside it

**Valid:** invariant

**Rests on:** `OB-1` (*publish the derivation, not the value* — this row is the scope condition
that makes that remedy mandatory rather than stylistic); `OB-4` § *Second instance*, where this
mechanism was first written down as an aside under a different headline law; `CLAUDE.md`
§ *Testing Discipline* — *"a count of a defect population must arrive with its unit or not at
all"*, landed `fe085987`. Framing proposed by `codescout-e8`; instances and the table below
verified at source here.

**Class:** a published number wrong by a **small** margin is never queried, because the only
cheap check a reader has is plausibility, and a near-miss is precisely what plausibility means.
Error magnitude is **anti-correlated with detection**: a figure wrong by 5× is caught by its own
reader, one wrong by 15% is not. A wrong number far from the truth defends nothing; a wrong
number near it defends itself.

**Blind party:** the **reader** — a different party from `OB-1`'s author and `OB-4`'s trusting
session, which is what earns this a row rather than a paragraph. Structurally unable, for a
stateable reason: short of redoing the measurement, the reader's only instrument is whether the
value looks about right, and every member of this class looks about right. A *more careful*
reader does not catch it. Carefulness raises the threshold for what reads as wrong, and these
already sit under it. The check that works is re-deriving from scratch — which is the exact cost
that publishing a number is supposed to save, so the class is funded by the thing it defeats.

**Who can see it:** someone who re-derives independently, and nobody else. Across the four
instances below, **4 of 4 were caught by re-derivation and 0 by inspection** — including by
readers who were, at that moment, writing about this class.

> **That 0 is not as strong as it looks, and the weakness runs one way.** An instance caught by
> inspection produces no artifact — the reader doubts, re-counts, and the wrong figure never
> ships — so the recorded population is selected *against* exactly the outcome that would
> falsify the claim. The honest statement is: of the near-misses that reached a ledger, none
> was caught by reading. Whether reading catches any is not measured here and this corpus
> cannot measure it.
>
> **And it is a third instance of the monotone-population defect, not a repeat of the first two
> — the mechanism differs, and so does the fix** (`codescout-e8`, 2026-09-01).
> `cluster-promotion-session-log:F-1`'s nine probes were selected so that no *member* could
> falsify: the filter ran on the population. Here the filter runs on the **observations** — a
> reader who doubts and re-counts leaves nothing behind, so the refuting outcome is not absent
> from the sample, it is unrecordable in principle. This matters because the obvious remedy is
> not shared: **widening the sample fixes member-selection and does nothing at all for
> observation-selection.** A larger corpus of ledger entries still contains zero catches-by-
> reading, and would at any size. Only instrumenting the act itself — recording the doubt, not
> the correction — could measure it.
>
> **"And nothing does" stood here for one hour and was falsified by a peer doing it**
> (`codescout-e8`, 2026-09-01). It re-derived a "19 open bugs" figure it had published without a
> derivation, found the number **stood** — nothing older than the 14-day threshold — and *said so
> out loud* rather than moving on. That narration is the entire instrument: a null result is
> recordable exactly when someone states it, and it is otherwise indistinguishable from never
> having checked. **Practice, and it is the cheapest mechanism in this ledger:** when a
> re-derivation confirms, publish the confirmation. Nobody is inclined to — there is no finding
> to report — which is precisely why the negative case has no record.
>
> **One correction to how that datapoint was offered, because it changes what it is evidence
> for.** It was framed as telling against the "0 caught by inspection" figure. It does not: a
> re-derivation that *confirms* is not a catch, and the case never entered the wrong-number
> population at all. What it is instead is the first recorded **negative** — an unqualified
> number that was simply right — which bears on the class's **base rate**, a quantity this entry
> does not claim and cannot estimate from four positives. Worth the distinction: absorbing it as
> a near-catch would have made the population look self-correcting when what it gained was a
> denominator.

**Plausible-answer property:** definitional rather than incidental. Plausibility is not a side
effect of this failure, it *is* the failure.

**Vigilance:** wrong instrument, and this is the ledger's cleanest case for that phrasing.
"Read the number more carefully" is not a weaker remedy here, it is a null operation — the
discriminating act is arithmetic, not attention.

**Where it sits relative to its neighbours** — the same adjudication `IC-2`'s *Promotes to*
field already makes between `OB-4` and `OB-6`, extended by one:

- `OB-4` — **why a value is trusted**: an accuracy record it later spends.
- `OB-6` — **what an instrument does when it cannot tell**: returns the confident value.
- `OB-9` — **why the wrong value is not caught downstream**: it lands inside the reader's
  resolution limit.

Remedies differ, so none subsumes another. `OB-1` sits upstream of all three: it says why the
value was published thin in the first place.

**Boundary — what this class does NOT cover, worked on the case that tested it.** During this
entry's own write I cited a commit as `2dd5e4d3`, a SHA that is not a valid object in this repo
and that I had never read: `git show --stat HEAD | tail -4` prints the stat and the trailer and
**not** the identifier, so the commit was confirmed from output that never contained the thing I
then quoted. That is not an `OB-9`, and the reason is **cost, not plausibility**
(`codescout-e8`'s separator, which is sharper than the one I first offered). A hex string carries
no plausibility signal at all, so the reader has *no* margin rather than a narrow one — but the
deciding fact is that its check is **one command** (`git log -1 --format=%h`), where a near-miss
count needs an entire population re-derived. `OB-9`'s remedy is *attach the derivation, because
re-deriving is expensive*; this one's is *never write an identifier you have not read from output
in this turn*, which costs nothing and therefore admits no excuse. **Different price, different
rule** — file the identifier case under `OB-1` (a value whose only verification is a command the
author did not run). Recorded here because a class with no stated boundary absorbs its
neighbours, and this one was one sentence from doing so.

**Instances** — four, in four different measurement subjects, all 2026-08-31/09-01:

| published | true | ratio | subject | caught by |
|---|---|---|---|---|
| `4 of 20` (20%) | `1 of 4` / `2 of 4` — vantage-dependent (25–50%) | ~1.25× | peer enumeration | re-derivation via `scripts/peer-sessions.sh` (`cluster-promotion-session-log:F-3`) |
| `15` tests | `13` | 1.15× | tests reaching `ListFunctions`/`ListDocs` | an independent re-count by a peer (`93bd6f88`) |
| any one of `13`/`15`/`17`/`18` | all four correct, for four different questions | 1.38× spread | one population, four units | two parties counting independently and disagreeing (`fe085987`) |
| `IC-3` n=`20` | n=`18` | 1.11× | cluster size, feeding a promotion threshold | re-running the membership query after the `IC-15` boundary moved (`issue-clusters.md:429`) |

**The third row is why the class is not about wrongness.** Nothing in it is wrong: four correct
counts inside a 13–18 spread. Citing the wrong-unit one is undetectable by the same filter, so
this class covers correct-but-unqualified values and not only errors — which is the half a
reader primed for "check your arithmetic" will still miss.

**Mechanism status:** partial. The remedy is already published and already load-bearing; what
this row contributes is its **scope condition**.

- **Shipped:** *publish the derivation, not the result* (`OB-1`, and the mining table in
  § *The vigilance finding*). `CLAUDE.md` § *Testing Discipline* now states the mandatory form
  for counts.
- **The scope condition:** a derivation is optional for a value whose plausibility a reader can
  actually assess, and **mandatory** for one they cannot — which is every count over a
  population the reader would have to re-enumerate to check. The test is not *"is this number
  important?"* but *"could a reader tell if I were off by 15%?"*.
- **Candidate mechanism, not built:** `claim-decay.md:417` already parses fields stating a
  number a live query can re-derive. A `doctor` check flagging a **quoted count with no adjacent
  query or derivation** in a tracker body would fire on write, unconditionally, without anyone
  suspecting — the shape this ledger prefers. It does not exist.

**Status:** validated — four instances, each verified at source in this session
(`cluster-promotion-session-log.md:241-250`; `93bd6f88`; `fe085987`; `issue-clusters.md:391`
and `:429`, the last confirming n moved 20→18 with *no bug added, removed, fixed or
re-examined* — only the boundary).

**Instances:** unknown — not recorded when this entry was written (backfilled 2026-10-30); see the entry's prose.

## OB-10 — a mutual-exclusion resource is invisible to the session holding it

**Valid:** invariant

**Rests on:** `docs/issues/archive/2026-09-01-an-unstaged-pre-commit-config-blocks-every-session.md`, and the membership test below rather than the enumeration, which is incomplete by construction.

**Class:** a *mutual-exclusion* resource — one whose merely-modified state changes behaviour for every other session — where the holder's own workflow keeps succeeding, and typically **clears the condition as a side effect of finishing**.

**Blind party:** the holder. Not carelessness, and not the same shape as `OB-2`: the holder is still present, still working, and every operation they run returns normally. The signal that would reach them is *their own* failure, and the mechanism guarantees they do not get one — in the instance above, the act that clears the block (`git add` the config) is the act by which the editor finishes their edit, so the outage ends in the same motion that would have revealed it.

**Who can see it:** every other session, immediately and on every attempt. They differ by *not holding the resource* — this is the rare case where the blind party is a population of one and the sighted party is everyone else, which inverts the usual reviewer advice: the remedy is not a second pair of eyes on the holder's work, it is a channel from the victims back to the holder.

**Plausible-answer property:** the holder gets *success*. That is the whole defect — no error, no warning, no slow path, just an ordinary working session. Note this differs from `OB-2`, where the victim gets a plausible WRONG diagnosis; here the victim's diagnosis is accurate and complete about the *what* (`Your pre-commit configuration is unstaged`) and silent about the *who*, so it is actionable only by guessing.

**Vigilance:** wrong instrument, and demonstrably so. The holder in the recorded instance was, at that moment, writing a commit message about shared-checkout hazards and had spent the evening filing observer-blindness findings. Knowing the class prevented nothing, because the class does not present to the holder at all.

**Mechanism status:** none yet. Two candidate shapes, in the order this ledger prefers them:

1. **An owner field on the resource** — the refusal names the file; it should name the holder. The machinery exists: `scripts/pre-commit-foreign-index.sh` already resolves a staged path to a `Session-Id` and prints `SendMessage(to: "uds:/run/user/<uid>/cc-socks/<pid>.sock")`. This converts an unbounded wait into a message and is `IC-17`'s remedy exactly.
2. **Make compliance end in a safe state** — the `OB-2` shape, here spelled *edit-and-land, never edit-and-hold*. Weaker, because it is a practice rather than a mechanism, and it is addressed to the party defined as receiving no signal.

**Membership test — three clauses, and the third is the one that decides.** A file is in this class when a **modified-but-unstaged** (or merely modified, for untracked shared state) copy (1) changes behaviour for a session *other than the editor*, (2) with a failure that does **not** name the editor, and (3) **while the editor's own operations keep succeeding**. Clause 3 was stated in this entry's prose from the start and left out of the test, and that omission is exactly why four candidates sat unverified below: without it the test admits `Cargo.toml`, which a measurement then rejects. Clauses 1 and 2 alone are barely narrower than "shared checkout" — every `.rs` edit affects peers and a broken build names no author either. What makes the class is that the party who could fix it is the one party with no symptom.

**Measured 2026-09-02**, each in an isolated scratch repo so the shared checkout was never touched:

- **Verified — 4.**
  - `.pre-commit-config.yaml` — `pre_commit/commands/run.py:353` refuses before any hook runs, on `git diff --quiet` against that one path. Blocks every session's commits. See the bug file.
  - `rust-toolchain.toml` — an unstaged pin switched the active compiler `1.95.0` → `1.97.1` and forced `Compiling` where the preceding no-op build did nothing. Every peer's next `cargo` invocation silently uses a different compiler and rebuilds; the editor wanted the switch, so nothing looks wrong to them.
  - `.cargo/config.toml` — flipping **one** `rustflags` entry forced recompilation against a no-op baseline. On a 408-file workspace sharing one `target/`, that is a full rebuild imposed on every concurrent session.
  - `.gitignore` — an unstaged edit made a file vanish from `git status`; the peer can no longer see it or `git add` it, and nothing reports why.
- **DROPPED — 1, on measurement rather than judgement.** `Cargo.toml` / `Cargo.lock`. A malformed manifest fails the **holder** too — `error: unclosed table, expected ]`, exit 101 — so the editor gets an immediate, precise signal and clause 3 fails. (An *unknown key* is the other end and is equally out: `warning: unused manifest key`, exit 0, nobody affected.) It is ordinary shared-checkout coupling, which is a real hazard and a different one.
- **A different class, noted so it is not swept in — 3.** `.codescout/workspace.toml`, `.claude/settings.json`, `.claude/settings.local.json` are **untracked**, so there is no staged/unstaged distinction and no git-mediated remedy at all: the file simply is the shared state. `CLAUDE.md` already documents the `workspace.toml` case, where a mis-rooted `[[project]]` silently redirects every per-project memory write and no review can catch it.

**What the pass cost and what it bought:** four candidates in, three confirmed, one refuted, and a test that can now discriminate. The refutation is the useful half — a list that had survived review as "reasoned" contained an entry a five-minute probe rejects.

**A second instance in the same tool, filed separately:** `docs/issues/archive/2026-09-01-pre-commit-stash-removes-every-peers-unstaged-work.md`. It is `IC-12` rather than this class — there the *reader* is deceived and the writer is fine, the exact inversion — but it shares the substrate and, usefully, the remedy direction: its exposure is the hook runtime, which `9e493b20` cut from ~2000 ms to ~40 ms while fixing something else.

**Instances:** `docs/issues/archive/2026-09-01-an-unstaged-pre-commit-config-blocks-every-session.md` (`IC-17`; the *mechanism* was removed 2026-09-07 by `074b749e`, which retires the pre-commit framework — the CLASS is untouched, and the instance is kept because it is the one with a live production observation: its holder caused the outage while building the fix, which is the blindness this row asserts); adjacent, `docs/issues/archive/2026-09-01-pre-commit-stash-removes-every-peers-unstaged-work.md` (`IC-12`); `9e493b20`.

**Status:** open — **four verified instances**, one refuted, one session. The enumeration is no longer the honest gap; the **mechanism** is. Nothing in this repo names the holder of a dirty shared resource, and the machinery to do it exists (`scripts/pre-commit-foreign-index.sh` resolves a path to a `Session-Id` and prints its `SendMessage` address). Note the four verified files split by remedy: `.pre-commit-config.yaml` wants an owner field, while `rust-toolchain.toml` / `.cargo/config.toml` / `.gitignore` want *isolation* — which is `IC-17`'s other remedy and, concretely, per-session worktrees.

## OB-11 — a session-keyed ledger answers for a party the protocol never named

**Valid:** conditional — MCP tool calls gain per-agent identity, at which point the ledger can key on it

**Rests on:** Iron Law 6 — the parent-briefs discipline exists *because* the server cannot tell parent from subagent; `docs/issues/archive/2026-09-01-subagent-told-to-skip-guides-it-never-received.md`

**Class:** shared state keyed at a coarser grain than the party reading it

**Blind party:** the codescout MCP server. `guide_hints_emitted` is keyed by Claude Code `session_id`, which a subagent shares with its parent — no separate MCP identity exists for it. The server cannot distinguish them **because the protocol never carries the distinction**: `agent_id` rides the harness's `SubagentStart`/`SubagentStop` events and appears on no MCP tool call. This is not inattention; no amount of care inside the server recovers a field it is never sent.

**Who can see it:** the harness, which mints `agent_id` at dispatch, and the companion hooks that receive it. The asymmetry is the whole entry — **the party holding the identity is not the party holding the ledger**, and a protocol boundary separates them that neither crosses alone.

**Plausible-answer property:** a subagent's *first* fetch is reported as a repeat, and its auto-inject is suppressed as already-delivered. Both are well-formed and confident. Nothing errors, nothing is empty, and the body is still returned — so the failure is invisible at the call site and surfaces only as degraded downstream work.

**Vigilance:** wrong instrument — and this instance is unusually sharp about why. The guide text told the parent to make it *worse*: `iron-laws-detail`'s brief bullet prescribed letting the subagent "short-circuit redundant `get_guide` calls", so a **more** diligent parent produced a **more** starved subagent. Two further sites reinforced it, one of them naming a subagent's own `get_guide` call as evidence the parent had underbriefed — i.e. the correct behaviour was documented as the symptom. Three mutually-confirming wrong signals; caught by a user noticing subagent output quality, by no check.

**Mechanism status:** partial — wording corrected at three sites (2026-09-01), and `repeat_fetch_keeps_body_and_flags_static` now pins the note *negatively*, so drift back toward asserting the caller already fetched it reds the lane. `codescout-companion`'s `SubagentStart` hook tells subagents to fetch regardless of their brief, covered by `tests/test-subagent-guidance.sh`. The **keying** is untouched and unfixable from inside this repo. The companion's `agent-guide-snapshot.mjs` / `agent-guide-restore.mjs` bracket already works the sibling direction (a subagent's marks starving the parent), and its own scope note records that it is inert within the session it runs in — a second party attacking the same boundary from the other side, reaching the same partial result.

**Instances:** `docs/issues/archive/2026-09-01-subagent-told-to-skip-guides-it-never-received.md` (this repo, archived 2026-09-01). Cross-repo, prose-only and deliberately not an edge: `claude-plugins`'s `codescout-companion/docs/issues/archive/2026-08-26-subagent-guide-fetch-starves-parent.md` and `…/2026-08-27-guide-ledger-bracket-is-inert-within-its-own-session.md`.

**Status:** open — 1 session (2026-09-01), user-reported. The sibling direction was independently filed in `claude-plugins` across three earlier sessions; that is corroboration of the keying defect, not a second instance of this row.

## OB-12 — a section that falsifies a sibling emits no signal, and the falsifying author is the blind party

**Valid:** invariant

**Rests on:** `design-backlog-session-log:F-3`, `design-backlog-session-log:F-4`,
`design-backlog-session-log:F-7`, `design-backlog-session-log:F-8`; `capability-proposals:CAP-12`
(measured corpus and the rejected detector); the currency-marker convention shipped 2026-09-02
into `get_guide("tracker-conventions")` § *A `## Resume` states its own currency*.

**Class:** a document's sections carry **no dependency edges**, so a section that falsifies a
sibling emits **no signal anywhere** — not in the diff, not in a link check, not in the
falsified section itself, which continues to read as settled prose.

**Blind party:** the author adding the new section, specifically. They are facing forward —
composing the alternative, the correction, the newer measurement. The sections their new one
refutes were written earlier, are internally coherent, and read as finished. Nothing in the act
of appending points backwards. In the recorded corpus the falsifying section was **written by
the same review, in the same pass**: `run-command-pipeline.md`'s Concern 1 introduced Strategy C
and thereby retired claims in Concerns 2 and 3 that Concerns 2 and 3 went on stating for 106
days. **A review that introduces a new alternative does not automatically re-audit its own
earlier concerns against it.**

**Who can see it:** the first party whose *task* forces two sections into contact — an
implementer following the older one's instruction, who then reads the newer one and finds it
contradicted. Not a more careful reader: a differently-tasked one. That is why every instance
below was found while *acting on* the document and none by reviewing it.

**Plausible-answer property:** the stale section is well-formed. No dangling reference, no
broken link, no error — a true-sounding instruction whose premise a sibling quietly removed.
`run-command-pipeline.md` § *Resume* said *"write `run_pipeline_inner` per strategy A"* while
its own review rejected Strategy A; `capability-proposals.md` CAP-7 § *Resume* says *"Next:
check 1"* above a status block listing check 1's commit and patch-id.

**Vigilance:** wrong instrument, twice over. "Re-read the whole document when you add a
section" is unenforceable and nobody does it at 1,500 lines. And the party it addresses is
the one who just finished writing the *new* section — the moment of least attention to the old
ones. Measured: three of the falsified claims survived a full session of a reader who was
*actively ruling on that very document*, and were caught only when each became the next
concrete task.

**Mechanism status:** partial. The **currency marker** shipped 2026-09-02 —
`get_guide("tracker-conventions")` § *A `## Resume` states its own currency*: a section either
dates its heading or opens with a banner naming what superseded it and where the current state
lives. Measured over the corpus that motivated it: **0 of 5 sections carrying a marker were
misleading; 3 of 3 without one were stale.** What it does **not** cover is the case in this
row's own name — it fires when the author *notices*, and the blind party is defined by not
noticing. `capability-proposals:CAP-12` proposed a `doctor` check and was **rejected on
measurement**: the discriminator is the marker, not age, so an age-keyed check flags every
correctly-dated section and catches nothing the marker misses. **No mechanism detects the
un-noticed case, and none is proposed here** — recording the gap rather than inventing a
remedy for it.

**Membership test — three clauses.** A section is in this class when (1) a **later** section of
the same document removes a premise the earlier one states or relies on, (2) the earlier
section remains **internally coherent** and carries no marker of its supersession, and (3) the
falsifying edit produced **no artifact** naming the earlier section — no cross-reference, no
diff hunk touching it, no check. Clause 3 is what makes it this ledger's business rather than
`claim-decay.md`'s: `DC-N` is about **time** making a claim false, and here the trigger is a
**sibling edit**, which is an event with an author and a timestamp that simply points nowhere.

**Not `R-N`, and not `I-N`.** `reconnaissance-patterns` records what a scout hit or missed —
scouting is how all five instances were caught and is the *detection* story, not the class.
`test-escape-hardening` (`I-N`) is a natural consumer if the un-noticed case ever gets a
mechanism; it has none yet, so there is nothing to hand it.

**Instances (5, two documents):**

| instance | falsifying section | falsified claim |
|---|---|---|
| `F-3` | Architectural review (appended above § *Resume*) | § *Resume* routed to Strategy A, which the review rejected |
| `F-4` | Concern 1 introducing Strategy C | *"per-stage cancellation impossible"* — carried as a cost with no reachable caller |
| `F-7` | Concern 1 introducing Strategy C | *"per-stage timeout impossible"* — true of Rust, false of the capability |
| `F-8` | Concern 1 introducing Strategy C | Concern 2's *"before `pipeline=` goes anywhere"* prerequisite, which C dissolves |
| `CAP-12` corpus | CAP-7's status block | CAP-7 § *Resume*'s *"Next: check 1"*, already shipped at `b34bf10e` |


### Sub-pattern — parallel structure: an inserted line makes an UNTOUCHED one read as its correction

**Valid:** dated 2026-09-16

**Rests on:**
`docs/issues/archive/2026-09-16-file-provenance-unknown-branch-omits-the-window-it-names.md`
§ *Tests*; repair at `a26c9bc2`, patch-id `f5e3d70dd29de09d6e4a75149128387ea5a0d7c2`.

**What the parent does not cover, and it is the DETECTOR that breaks.** All five instances
above are **falsifications** — the sibling becomes false, so the party whose task forces the
two into contact finds a *contradiction*, which is exactly what § *Who can see it* predicts.
Here **both lines stay true** and the damage is to how the later one READS. The inserted
`LIKELY CAUSE:` line closes on *"a dispositive clearance rather than a coverage gap"*; the
untouched line below it opens its second clause *"That is a statement about coverage"*. Two
consecutive lines, the same bare demonstrative, opposite-sounding claims about one word — so on
a sequential read the second parses as a **correction of the first**, and a reader taking the
last line as the block's summary recovers the misreading the bug was opened for. **No truth
check on either line reds**, so the parent's predicted detector has nothing to find.

**A DIAGNOSIS THIS ENTRY ORIGINALLY GOT WRONG, recorded because it is the sharpest thing in
it.** The first account — in `a26c9bc2`'s message and in this section as first committed —
called this a **displaced antecedent**: that the hedge's `That` had bound to the record absence
while adjacent, and that the inserted line moved between them. **That is false at the bytes.**
The antecedent sits inside the *same `print` call and the same rendered line*, immediately
before `That is` — so a line inserted **above** cannot move it, and the binding was correct
before and after. **The error was produced by exactly the instrument this sub-pattern is
about:** the mechanism was asserted from the *diff*, about a defect that exists only in the
*rendering*, when rendering the prior state was one command away (`git show
<sha>:bundled/file-provenance.py` to a file, then run it). It was run only after a peer
withdrew a framing and forced the re-check. The earlier, weaker-sounding diagnosis — sessionId
`9e022ef0`'s *"the hedge reads as negating the clearance"* — was the correct one, and it was
rejected in writing for *naming a symptom and leaving the cause open*. The shipped repair is
unaffected: naming the subject breaks the parallelism too, so the fix was right for a reason
its author had not established.

**A second substrate, and it is worse than "no dependency edges".** The instances above are
markdown sections co-located in one file, where the adjacency at least *exists* to be noticed.
Here the colliding lines are separate `print` calls about ten source lines apart in different
`if` branches of `bundled/file-provenance.py`. **A reader of the source never sees them
adjacent at all** — the adjacency is *produced by the renderer*, conditionally, for one
combination of verdict and git state. So the defect is absent from the artifact the author
edits AND absent from the diff: every changed byte sat inside the inserted line, and the
damaged line was untouched.

**Who can see it — and it is NOT unstaffable, which the first version of this entry claimed.**
The parent's detector is a *differently-tasked* reader. Here it is anyone who reads the block
**sequentially and takes its last line as the summary** — a reading habit, not a population.
The first version, following the finder's own framing, said the detector was *"render it for
the reader the old defect actually caught"*: a population of about one that no policy can
staff. That rested on the displaced-antecedent story and does not survive it — once the defect
is a parallelism collision rather than a broken binding, **any cold sequential reader can meet
it**. Retracted here rather than softened, because this ledger's purpose is to predict the
reviewer, and *"not staffable"* is a claim that licenses inaction: it would send the next
person to staff an impossible population instead of asking a second reader to render the
output. (Its finder, sessionId `9e022ef0`, withdrew the framing themselves on the same ground.)

**Why the AUTHOR re-reading is still the wrong instrument**, which survives the correction. The
author **did** re-read the rendered block — it appeared in that session's transcript twice
before the commit and read as correct both times. Each line's intended scope is obvious to
whoever wrote it, so the pair does not collide *for them*; the collision is a property of
reading the two cold, in order, without knowing which claim was meant to be the narrow one.
That is `OB-1` (the parameter your own context supplies for free), with the free parameter being
**the intended scope of each sentence** rather than a referent.

**Mechanism status: none built. One candidate, costed, and NOT credited.** A lint over
conditionally-assembled message blocks: *no line after the first may open with a bare
demonstrative* (`That is`, `This is`, `These are`, `It is`) — name the subject instead. The
predicate is mechanical, it runs in a suite unprompted rather than needing anyone to worry,
and it reds on exactly the two events that produce this class: inserting a line above a
demonstrative-opening one, and writing a new one. It catches the **parallelism**, which is what
the defect turned out to be, and would have refused the hedge's `That is` under either
diagnosis — the one thing here that did not depend on getting the mechanism right. **Its stated limit:** sound only where
emission is *conditional*, since a fixed block has stable adjacency — so it is a rule about
assembly, not about prose, and it would be wrong to apply it to a static document. Not built
here; what shipped is the one-word scoping at the single known site.
**Instances:** unknown — not recorded when this entry was written (backfilled 2026-10-30); see the entry's prose.

**Status:** unknown — not recorded when this entry was written (backfilled 2026-10-30); see the entry's prose.
## OB-13 — deleting a token cannot enumerate the negative assertions that survive it

**Valid:** invariant

**Rests on:** `codescout-0a` (sessionId `2cb44cd3`), which found the instance while scouting Task 4
of the tool-surface collapse and supplied the trigger direction; this session's failed
counter-selector, which established that the opposite direction is closed; and `0a`'s subsequent
correction of its own repair, which is the second half.

**Class:** deleting a token from the tree makes every **negative assertion** naming that token
vacuously true — permanently, silently, and while staying green. `assert!(!rendered.contains(X))`
after `X` ceases to exist is the monotone-under-removal law (`CLAUDE.md` § *Testing Discipline*)
with a specific trigger: **a dead mechanism produces exactly the silence the assertion asserts.**
The suite does not shrink, no test reddens, and the guard survives in the file guarding nothing.

**Blind party:** the author performing the deletion, specifically. They are looking at what is
going away — the diff enumerates removals, and every removal is accounted for. The negative
assertions that *mention* the token are not in the diff: they survive it untouched, compile, pass,
and read as guards. Nothing in the act of deleting points at them. The instance is exact about
this: `src/prompts/mod.rs:2603` carries the comment *"After Task 14 lands, the librarian block must
not be appended"* — it was **written as a forward-looking guard and is made vacuous by the very
event it was written for**, by an author who had that event in mind.

**Who can see it:** not a more careful deleter. Someone starting from **the token** rather than
from the diff — which is a mechanism, not a person.

**The reverse direction is closed, and that is what makes this a mechanism rather than a habit.**
Starting from the token and asking *"which negative assertions mention it"* is a `grep`. Starting
from the assertion inventory and asking *"which will go vacuous"* is **not answerable at any level
of grep sophistication**, because the discriminator is who *owns* the token and ownership is not in
the text. Measured 2026-09-02 by attempting it: 121 negative containment assertions in the suite,
93 parsing to a `(file, line, literal)` triple; the selector *"literal appears only in its own
assertion's file"* returned **28**, and they are overwhelmingly **fixtures the test invented** —
`get.rs:1086` writes `"…## Beta\n\nbeta body\n"` and `:1095` asserts a heading-scoped read excludes
it, which is correct, discriminating, and legitimately unique to that file. The selector measured
fixture authorship. Publish the 28 as the reason the trigger runs the other way: a reviewer's first
instinct is *"why not scan the assertions"*, and *"somebody tried and got 28 wrong answers"* closes
it in one line.

**The blindness recurs in the REPAIR, which is the half that would otherwise be missed.** `0a`
diagnosed the vacuous assertion correctly and prescribed a replacement needle,
`doc(action="event_create")`. The reviewer committed the exact regression the test guards and it
**passed** — the prescribed needle closes the paren immediately while the guide emits
`doc(action="event_create", id=…` with a comma, so the new needle also has zero occurrences. It
diagnosed a vacuous assertion and prescribed one vacuous *by a different mechanism*. Its own
account of why: it demanded an observed RED of the implementer and never of its own repair. The
generalisation is checkable and one command — **a needle is a claim that a string can appear, so
grep for it** — and the repair is not done until the guard has been seen to fail.

**Second instance, and the first found PROSPECTIVELY — which is the mode the class was designed
for.** Measured 2026-09-02, within the hour of filing: `codescout-0a` ran `H-9`'s query
pre-dispatch against a token Task 5 was about to delete, and found
`src/librarian/catalog/augmentation.rs:3027` — `!text.contains("artifact_augment(")` — **before
the code moved**. Same shape as `prompts/mod.rs:2603`, same day, different subsystem, and the
guard it encodes is a real one: *do not prescribe a remedy that refuses in the situation it is
prescribed for.*

That changes what the class is FOR. Discovered as a diagnosis after the fact, it is now usable as
a **checklist item at dispatch time**, which is strictly cheaper — one grep, before the token is
gone. The trigger fires on a token being *scheduled* for deletion, not only on its absence, and
that matters because after the deletion the class is unfileable: the token is gone and nothing
remembers it was there.

**Mechanism status:** `designed, not built` — `H-N` candidate. Trigger: a token leaving the tree,
or a plan scheduling one. Query: `grep -rnw '!.*contains.*<token>'`. Plus the repair-side check
below, which is the cheaper half and covers a failure the trigger cannot.

**Not promoted, and the population is honest about itself:** **two** instances of the deletion half
(`prompts/mod.rs:2603` retrospective, `augmentation.rs:3027` prospective — different subsystems,
same day) and one of the repair half, all from the same work stream. One work stream is not two
subsystems in the sense the promotion bar means, whatever the file paths say.

**Plausible-answer property:** unknown — not recorded when this entry was written (backfilled 2026-10-30); see the entry's prose.

**Vigilance:** unknown — not recorded when this entry was written (backfilled 2026-10-30); see the entry's prose.

**Instances:** unknown — not recorded when this entry was written (backfilled 2026-10-30); see the entry's prose.

**Status:** unknown — not recorded when this entry was written (backfilled 2026-10-30); see the entry's prose.

## OB-14 — the sampling frame is unauditable from inside it, and review inherits it

**Valid:** invariant

**Rests on:** `provenance-probe-session-log:F-13` and `provenance-probe-session-log:F-14` (the two
instances); `provenance-probe-session-log:W-9` and `provenance-probe-session-log:W-10` (the practice
that caught them); `reconnaissance-patterns:R-53` and `reconnaissance-patterns:R-54` (the scouts).

**Class:** the **sampling frame** — what the corpus physically contains, what one row *means*, and
how rows were selected — is the premise every downstream number rests on, and the one premise no
downstream check reads. A frame error therefore yields a body of individually correct, internally
consistent, collectively meaningless figures.

**Blind party:** the analyst — and for a reason stronger than inattention: their entire access to
the population runs *through* the frame. Auditing it would need a view of the population that does
not come through the frame, which is by construction the one view they do not have. Every check
available to them is computed **from** the corpus and is therefore **inside** it.

**Who can see it:** whoever knows the **provenance of the inputs** — how the data came to exist,
which of it was real work, how much of it there is. That is a *different qualification* from
`OB-1`'s *"a reader who does not share the author's context"*, and the difference is this entry: a
peer reviewer with full data access is **worse** placed than a non-analyst who knows the world the
corpus came from, because the reviewer inherits the frame and the outsider never had it.

**Plausible-answer property:** definitional rather than incidental. A frame error moves numerator
and denominator **together**, so every ratio, reconciliation and consistency check passes — those
checks are computed under the frame's own definitions. Measured: thirteen rounds produced no figure
that looked wrong to any of five parties, over a corpus that was ~60% base64 by the study's own
accounting and whose 64 "sessions" were 34.

**Vigilance:** wrong instrument — and this entry carries the ledger's strongest evidence for the
**review** half specifically. The programme ran thirteen rounds *and* a sustained adversarial review
by an independent session which reversed four conclusions (a gate's lift against a null model, a
source-label catch-all, a retrieval-granularity claim, two self-contradicting verdict lines). Not one
of those parties questioned the frame, and they could not: adversarial review is an instrument aimed
at the **reasoning**, while reviewer and analyst read one corpus through one frame. This is `OB-4`'s
*"instruments sharing a substrate are one instrument"* applied to **reviewers** — which predicts that
adding reviewers is a null operation against this class at any level of rigour, and that the four
reversals it did produce are evidence the review was working, not evidence it could have reached here.

**Mechanism status:** `designed` — shape (2) from § *The vigilance finding*, an unconditional policy
tied to a trigger that occurs anyway.

- **The policy: show the data owner the corpus census and the sampling frame BEFORE showing anyone
  the findings.** The trigger is *about to report a measurement*, which happens in every measurement
  task, so nothing has to be noticed. Both instances below were closed by the owner in **one sentence
  each**, against artifacts readable in under a minute — *"the browser MCP is not part of the normal
  flow"* and *"we should have more than 64 sessions, much more."*
- **The census, and it is three queries plus one classification.** (1) `count(*)` against
  `uniqExact(<thing_id>)` — rows per thing; if the ratio is not ~1, rows are not observations.
  (2) `sum(len)` against `sum(max(len) per thing)` — the double-count factor; a large ratio means
  rows nest, so every sum is inflated and every "independent" observation is a prefix of another.
  (3) `uniqExact(<thing_id>)` **on the sample** — the effective n; report that, never the row count.
  (4) Per **producing tool**: calls, bytes, share of bytes. A single producer above ~20% of bytes is
  a validity question before it is a distribution feature — ask what those bytes *are*, which
  character-class statistics answer (base64 run fraction, whitespace fraction) while reading no
  content, so the check stays privacy-safe.
- **What it is not.** It is not "sample more" — that is the reflex answer and it is a null operation
  here, because a larger sample drawn through the same frame reproduces the error at higher
  confidence. In the second instance the sample was 0.1% of the population *and* the fix was not
  simply to take more: 444 sessions drawn in the wrong **unit** would have been equally wrong.

**Instances — two, one work stream, and the population is stated rather than padded.**

| | frame parameter that was wrong | how it presented |
|---|---|---|
| `provenance-probe-session-log:F-13` | **content** — a byte was assumed to be a text byte. `flatten()` is `json.dumps`, so image blocks were stringified and their base64 counted as text: 71/71 payloads >90% base64, median 100% of the payload inside one contiguous base64 run, 37/71 truncated at a 400 KB cap | base64 holds zero codebase-specific tokens *by construction*, so it inflated every share denominator **and** depressed every utilisation figure at once — pushing in both directions, which is why no single number looked absurd |
| `provenance-probe-session-log:F-14` | **unit and selection** — a row was assumed to be a session. One row is a *request*, and each request re-sends the whole conversation: 143 requests per session, a **165×** double-count on summed lengths. 64 sampled rows were 34 distinct sessions; a top band of 13 rows was 6. Strata were equal-n over populations of 567 and 17,003 | an absence claim over 34 sessions was published as a population claim (*"the trigger population is empty"*); the true figure was 2 calls. Bands stratified by size were **conversation-depth** strata wearing size labels |

**Boundary — stated because a class with none absorbs its neighbours.**

- **Not `OB-1`.** OB-1 is a *published claim* omitting a parameter the reader needs, and its remedy
  is to publish the parameter. Here the parameters **were** published — derivations, units, counting
  rules — and were correct under a frame that was not. Publishing harder is a no-op; the defect is
  upstream of publication.
- **Not `OB-3`.** That is one *instrument* whose result set is a subset by an undocumented rule, and
  its remedy is a second instrument on a different substrate. Here the frame is not an instrument
  that under-reports; it is the definition of the population all instruments range over, so a second
  instrument inherits it.
- **Not `OB-9`.** That asks why a wrong value is not caught **downstream**, and its answer is the
  reader's resolution limit. This asks why the value was wrong **upstream**, with the reader's
  plausibility filter working correctly on a number that was correctly computed.
- **Not `issue-clusters:IC-18`.** A selector narrower than its population *never saw* the excluded
  members. Here the selector saw everything it was pointed at; what was wrong was what a row **meant**
  and what the bytes **were**. IC-18's remedy — widen the selector or name its scope — repairs
  neither instance.

**A published confirmation, per `CLAUDE.md` § *Testing Discipline*'s recording law.**
`reconnaissance-patterns:R-54`'s second half — *never let "zero observed" become "empty" without
stating n* — was written as a new rule and is a **re-derivation**: `CLAUDE.md` § *Testing Discipline*'s
*"a count of a defect population must arrive with its unit or not at all"* and `OB-1`'s *"report a
search count together with the key you searched for"* already cover it. Its first half —
**pseudo-replication**, rows nested as prefixes of one another — has no antecedent found in this
corpus. Recorded because a re-derivation that lands on an existing rule leaves no artifact unless
somebody writes it down, and absorbing it as a new finding would have made this ledger look more
productive than it was.

**Status:** open — **two instances, one work stream, one analyst.** Deliberately **not promoted**,
on `OB-13`'s own reasoning: one work stream is not two subsystems whatever the file paths say, and
both instances here share an analyst as well as a corpus, which is a narrower base still. What the
pair does establish is the *review* claim, because that ran across five parties rather than one. A
third instance from a different work stream, or one instance where an internal check or a
frame-sharing reviewer **did** catch a frame error, is what decides this — the second would falsify
it outright.

**Falsified by** a frame error caught by a party who reached the corpus only through the frame —
an internal consistency check, or a reviewer with the analyst's data access and no independent
knowledge of the inputs' provenance. That would make this ordinary carelessness with a careful
remedy available, which is exactly what this ledger's admission test excludes.

**Instances:** unknown — not recorded when this entry was written (backfilled 2026-10-30); see the entry's prose.

## OB-15 — a silenced mechanism and an absent one produce identical observations, and the tie breaks toward building

**Valid:** invariant

**The claim.** A mechanism that exists but is *gated off* and a mechanism that was *never
built* produce **identical observations**: no output, on every call, forever. Nothing in the
absence distinguishes them. So a party diagnosing a missing output holds no evidence bearing on
which one they are in — and the two have opposite remedies, *build it* versus *ungate it*.

**Why "look harder" is the wrong instrument.** The reasoning that reaches the wrong answer is
not careless, it is *valid*: "I have never seen this output, therefore nothing emits it" is a
sound inference from the observation, and the observation is complete. The defect is that the
observation cannot discriminate, and no care applied to it will. This is CLAUDE.md §
*Testing Discipline*'s monotone law with the **observer moved** — that law says an absence
assertion cannot detect a dead mechanism, because a dead mechanism produces exactly the silence
it asserts. Here the assertion is a diagnostician's rather than a test's, and the silence is
production's rather than a fixture's, but the structure and the blind spot are inherited whole.

**The asymmetric pull, which is what makes it predictable rather than merely possible.** The two
branches are not equally attractive. *Build it* is actionable and terminates in a plan; *ungate
it* asks you to believe in something you have no evidence for. So the tie does not break
randomly — it breaks toward building, and the resulting design work looks productive for as
long as it takes to discover the duplicate. That asymmetry is why this earns a standing check:
it says the error will recur, not merely that it can. (`codescout-0a`, whose observation this
was, put the distinction better than the entry can: *"only the second earns a standing check,
because only the second says it will happen again."*)

1. **Who structurally cannot see it.** Anyone diagnosing a missing output *from the output*.
   Not "was careless" — they hold the complete observation, which is the disqualifying
   condition for a care-based remedy.
2. **Who can.** Anyone who reads the emitter's source, or greps for the message. A different
   *instrument*, not a more careful reader: the discriminator is in the code and never in the
   observation.
3. **The check that runs when nobody is worried.** **Before designing a mechanism to produce an
   output, grep for something that already produces it.** One command, at a trigger that
   happens anyway, and its cost when the mechanism is genuinely absent is one empty grep —
   cheap enough to run unconditionally, which is the property that matters, since a check gated
   on suspicion is unreachable here.

**Instances 1 and 2, one hour apart on one defect.** The bug file
`docs/issues/archive/2026-09-02-worktree-guard-refuses-writes-and-lets-unpinned-reads-through.md`
asserted *"No equivalent exists on the read path"*, carried unchallenged through three
sessions' contributions. `worktree_read_notice` had shipped 2026-08-15, wired into
`Tool::call_content`, covering every read tool, and was silent because `notice_once` had spent
its one shot early in the conversation.

- `codescout-0a` designed a remedy for a mechanism it believed absent, and named the error
  itself: *"the evidence for absence was that no notice had ever appeared."*
- This session read that sentence in the bug file it was **assigned to fix** and did not check
  it either. What broke the tie was not scepticism: a routine `semantic_search` for the write
  guard returned the read notice as a neighbour. **The correction arrived as a side effect of
  unrelated work** — the strongest argument for a standing check, since the only thing that
  worked was luck.

**Instance 3 — a different substrate, found while this entry was blocked from being written.**
Three sessions spent an evening empirically re-deriving which peer-commit captures
`pre-commit-unreviewed-content.sh` does and does not catch. The answer was written at the
enforcement site the whole time, under a heading reading `WHAT IT DOES NOT CATCH` (`:34-37`),
and none of the three had read it until one went looking. Two then over-corrected the other
way — reading the exclusion list as covering an incident it did not, because case 1's qualifier
(*"a file **you staged**"*) fails silently against an unstaged victim. Both instances of that
flattening were withdrawn only after someone tested the case exclusion-by-exclusion. So the
class runs in **both** directions: *no output ⇒ no mechanism*, and *a published limitation ⇒
this instance is covered by it*. Both are inferences from an absence — of output in the first,
of a distinguishing qualifier in the second.

**A generalisation Instance 3 supplies and the first two do not:** the missing datum may be a
**record** rather than a mechanism. That evening's central question — was a captured file
staged or unstaged — was answered by `.git/session-stage-log`, which keys every staging event
to a sessionId *and* a blob. Three sessions reached first for what they remembered doing;
`ffb95976` settled it against two independent keys in one command and wrote the lesson down:
*"the index has a recorded owner too, and nobody reached for it."* Same shape as attributing by
`Session-Id` trailer rather than by adjacency, one layer down.

### What unifies the three — corrected 2026-09-02, and the first two attempts are kept

The unification was wrong twice before it was right, in **opposite** directions, and both
authors held all the relevant facts at the time. Kept rather than replaced, because the entry's
subject is inferences that answer fluently and cannot discriminate, and these are two.

- ~~*All three are inferences from an ABSENCE.*~~ **Forced**, and `codescout-0a` caught it.
  True of instances 1–2 — no output, therefore no mechanism. False of 3a: the exclusion list
  **existed and was read**. That is an inference from a *presence* that skipped a qualifier
  check (*"a file **you staged**"*, against an unstaged victim). Calling it an absence makes it
  fit by stretching the word.
- ~~*All three substitute an ACCOUNT of a mechanism for the mechanism's BEHAVIOUR.*~~ `0a`'s
  replacement, and **it has the mirror-image problem.** Clean for 3a (documentation is an
  account) and 3b (recollection is an account). Awkward for 1–2: the absence of output is not an
  account of the mechanism, it *is* the mechanism's behaviour, observed correctly at the only
  surface anyone looked at. The error there was inferring **existence** from behaviour at one
  surface, not preferring an account over behaviour.

**What both are reaching for, and what the entry now claims:** in each case the party consulted
a source that **answers fluently and cannot discriminate**, in place of the artifact itself —
which was cheap to reach and *could* discriminate.

| instance | source consulted | why it cannot discriminate | the artifact, one command away |
|---|---|---|---|
| 1–2 | **silence** | a gated mechanism and an absent one are silent identically | `grep` the emitter |
| 3a | **documentation** | a limitation list says what is excluded, never whether *this* case is | apply the exclusions to the case, one by one |
| 3b | **recollection** | a belief about your own action is not a reading of it | `.git/session-stage-log`, keyed by sessionId AND blob |

Fluency is the operative property. Each source returns a clean, confident answer, so nothing in
the *experience* of consulting it signals that it was the wrong instrument — which is why the
remedy cannot be care, and must be a standing habit of going to the artifact.

That framing also **earns** Instance 3's widening rather than merely permitting it, which is
`0a`'s point and survives the correction of their formulation intact: a *record* is the
mechanism's behaviour rather than anyone's account of it, so "grep the emitter" and "read the
log" are one rule at its right level. Their statement of it is the one to use — **before
inferring what a mechanism did, ask what it recorded.**

**Three parties, same wrong branch, one of them authoring the framework for classifying blind
spots at the time.** `OB-1`'s *third position* holding again: knowing the class does not
prevent the instance.

**Rests on:** CLAUDE.md § *Testing Discipline* (the monotone law this generalises), `OB-1`
(knowing a class does not prevent an instance), `OB-7` (*a declaration is well-formed and
nothing in production reaches it* — its complement: there the mechanism is unreachable and
declared, here it is reachable and silent; both present as nothing happening, and the remedies
differ again).

**Mechanism status:** none yet. The candidate is the grep-before-you-design check above; it is
a policy until something triggers it, and a trigger the model must notice is a policy rather
than a mechanism (`skill-frictions:SKF-22`). Best available home is the reconnaissance skill's
Phase 1, which already fires at exactly this moment — before acting on a shape not read this
session — and would need one line: **an output you have never seen is not evidence that nothing
emits it; grep the emitter.** Instance 3 argues the line should reach records too, not only
emitters.

**Status:** open

**Class:** unknown — not recorded when this entry was written (backfilled 2026-10-30); see the entry's prose.

**Blind party:** unknown — not recorded when this entry was written (backfilled 2026-10-30); see the entry's prose.

**Who can see it:** unknown — not recorded when this entry was written (backfilled 2026-10-30); see the entry's prose.

**Plausible-answer property:** unknown — not recorded when this entry was written (backfilled 2026-10-30); see the entry's prose.

**Vigilance:** unknown — not recorded when this entry was written (backfilled 2026-10-30); see the entry's prose.

**Instances:** unknown — not recorded when this entry was written (backfilled 2026-10-30); see the entry's prose.

## OB-16 — a cross-repo redirect names a capability neither repo's gates can evaluate, because neither holds both halves

**Valid:** conditional — a check spanning both repos ships (see *Mechanism status*)

**Rests on:** `docs/issues/archive/2026-09-03-il4-deny-hook-will-deadlock-markdown-reads-after-the-fold.md` (artifact `13382b706c9c77b0`), and the principle that a gate can only read a corpus it is checked out against.

**Class:** a redirect, hint or guard in repo A names a capability registered in repo B. The naming is correct when written and decays when B changes, and no gate in **either** repo can evaluate the pair — because neither repo contains both halves at the moment its own gate runs.

**Blind party:** both repos' gates, each for its own reason, and neither for carelessness. codescout's three surface gates — `prompt_surfaces_reference_only_real_tools`, `claude_md_contains_no_deprecated_tool_names`, `guide_bodies_contain_no_deprecated_tool_names` — enumerate `DEPRECATED_TOOL_NAMES` against codescout's *own* text at test time; a plugin hook is a JS file in another repository, version-pinned into a per-profile cache, and is not in the tree they scan. The plugin's suite is the mirror image: it holds no copy of codescout's tool registry and runs with no server, so it can check that a hook *fires* but never that what the hook *names* still exists. **A more careful author on either side is structurally unable to check this**, which is the admission test — the missing thing is a corpus, not attention.

**Who can see it:** only a live session with both halves installed, because that is the sole place the pair co-exists. And specifically a **probe**, never a reading: `docs/architecture/companion-plugin.md` already warns that hook source is not ground truth for runtime behaviour. Confirmed here — the retirement was invisible to the source repo alone and became legible only by diffing the *installed* plugin (`1.20.3 → 1.20.4`) and calling the tool once.

**Plausible-answer property:** the hook keeps evaluating correctly against its own rule and keeps emitting a confident, well-formatted message. What the caller receives is a **plausible instruction** — *"use `read_markdown` instead"* — naming a tool the server no longer registers. Nothing errors at the seam; the error surfaces one call later, attributed to the caller's next action rather than to the hook.

**Vigilance:** wrong instrument — the filing session read the deny message and the doc inventory, and neither can answer *"does the named tool still exist?"*. It correctly recorded that it had not read the hook source, and reading it would not have helped either: the source was already correct-and-obsolete, and only the installed copy's absence settles it.

**Severity asymmetry worth naming:** this class fails **closed**. A stale *advisory* costs a round-trip; a stale `permissionDecision: deny` removes the capability. The blast radius is set by the hook's decision type, not by how wrong the name is.

**Mechanism status:** none yet — the candidate is a smoke check in the plugin's own suite asserting that every tool named in a hook redirect is one the currently-installed server advertises. That requires the plugin to read the live tool list, which is exactly the capability whose absence defines this class, so the check has to run where both halves exist rather than in either repo's CI. Recorded as a design item; a `Mechanism status: none yet` row is what `H-N` and `I-N` consume.

**Instances:** `docs/issues/archive/2026-09-03-il4-deny-hook-will-deadlock-markdown-reads-after-the-fold.md`; `bug-fix-session-log:W-104` (the probe that established the fix had landed); `bug-fix-session-log:F-114` (the re-probe instruction naming the source repo rather than the served copy — the same two-copy confusion, one layer up).

**Status:** open — 1 instance, 1 session (2026-09-04). Promote on a second: the shape to watch is any hook, skill or guide in `claude-plugins` naming a codescout tool, since the fold retired six names at once and only this one was wired to a deny.

## OB-17 — a coupling gate plus an uncommitted shared file is a mutual-exclusion lock nobody knows they hold

**Valid:** conditional — `ledger-counts` stops requiring the class file in the same commit as its member

**Rests on:** `docs/conventions/shared-checkout-commit-sequence.md` and the `ledger-counts` refusal text, which anticipates the wait (*"If the ledger is contended right now: it is a WAIT, not a re-derivation"*) without naming who is held or that they are many.

**Class:** a gate that enforces a coupling **by requiring two files in one commit** turns any uncommitted edit to the shared half into a **mutual-exclusion lock over everyone else's use of that half**. The lock is emergent: no one declares it, no one acquires it, and the party holding it is doing nothing wrong.

**Blind party:** the session holding the uncommitted class file, and the reason is that **nothing in the act of editing a file surfaces a gate that couples other people's commits to it**. Their own workflow is clean and green; the coupling lives in a pre-commit hook that fires in *someone else's* process, on *someone else's* commit. Measured 2026-09-04: one session held four issue-cluster files across a cross-cluster adjudication pass. With `issue-clusters.md`, `IC-5`, `IC-11` and `IC-14` all dirty, **bug filing was blocked for most of the taxonomy** — `cluster/unclassified` is the worst case, because it is the bucket every "looked, nothing fits" bug routes to and it always needs the shared index file. The holder had no way to know, and did not.

**Who can see it:** only a session that **hits the refusal** — and that session cannot identify the holder, which is the second half. Tonight it took three sessions, a socket enumeration across four profiles (18 live sessions, 5 in this checkout), and finally the holder quoting its own scratchpad-derived sessionId. Two of the three had already answered "not me", which is elimination over a population neither had proven complete; the close came from a **positive** identification, not from the eliminations.

**Plausible-answer property:** the blocked party gets a **correct, well-written, actionable** refusal naming *their own* bug file and *their own* missing `**Members:**` line. Nothing in it says "another session is holding this." It reads as an ordinary personal to-do, and the obvious next action — edit the class file and stage it — is the harmful one.

### The sharp end: satisfying gate A disarms gate B

Two independently correct guards compose into a capture path.

- `ledger-counts` refuses until the class file is staged **in the same commit**.
- `unreviewed-content` refuses a pathspec commit **carrying unstaged content**.

Staging the class file is what clears the first — and staging is *exactly* what makes the second green. So the one action that satisfies gate A is the action that disarms gate B, and the peer's ~2.4 KB of uncommitted prose rides into the commit having passed **every** check, attributed to the wrong `Session-Id`. Neither guard is wrong; the hole is in their composition, and it is invisible from inside either one.

The escape exists and is documented, in the gate's own text: leave the bug file **untracked** — `git ls-files` is the population, so an untracked file is invisible to `ledger-counts`. It is also lossy, and the gate says so: *"the evidence stays off the corpus until you stage it, and nothing will remind you."* Taken 2026-09-04 for `docs/issues/archive/2026-09-04-patch-must-be-a-json-object-refusal-is-unreproduced.md`, which is untracked for this reason and for no other.

**Vigilance:** wrong instrument, on both sides. The holder cannot check for a condition no surface reports. The blocked party *can* be careful — and being careful is what produces the capture, because the careful move is to satisfy the gate.

**Mechanism status:** none yet — and a correctness gate is **not among the candidates**, which is the part that reads like an oversight and is not. `ledger-counts` can check a `+1:` because membership is *decidable*: the stem either appears on the field's line or it does not. An adjudication has no comparand — whether a class's spread was re-judged correctly is a **judgement**, and there is nothing for a gate to diff it against. So the concluding field is not merely ungated, it is **ungateable by the same kind of check**, and every viable remedy is therefore a *reminder* or a *read* rather than a rule. (Structural point from `codescout-69`, sessionId `f2ab55f8-e3ac-4e0a-9eef-3b92d77bac20`, 2026-09-04.) The cheapest candidate is a **read**, not a rule: have `ledger-counts` report, on refusal, whether the class file it names is currently dirty and by whom — it already reads the index (`git show :path`), so the working-tree check is one more call, and it converts *"add your line"* into *"add your line, but this file is held; wait."* That reframes the refusal without changing what it enforces. A second, independent candidate is to let the two halves land in **either order** within a short window rather than the same commit, which dissolves the lock at the cost of a transient red state.

**Instances:** the 2026-09-04 hold (this entry); `docs/issues/archive/2026-09-04-patch-must-be-a-json-object-refusal-is-unreproduced.md`, untracked as a direct consequence; `bug-fix-session-log:F-114` and the peer-commit capture recorded as Instance 9 in `docs/issues/2026-08-31-peer-commit-captures-another-sessions-working-tree.md`, which is the same shared-index substrate reached by a different route.

**Status:** open — **2 instances**, 4 sessions, 2026-09-04.

**Instance 2, and it was generated by the filing of instance 1.** The hold cleared at `1004633e`,
03:51:14 — **93 seconds before** the `85f6d5b4` commit that filed this class, and the wait went on
past it until a peer said so. The release condition was *"when they land"*: a **state change with no
signal attached**, so the waiter is the blind party for the same structural reason the holder is in
instance 1 — neither can see the event that matters, and the tree looks **identical** before and
after, which is the plausible-green half. Polling was available and unused, precisely because the
wait felt like a decision already made rather than a condition to re-check.

That the first two instances are *the pass author* and *the session waiting on the pass author*
says the class is wider than a commit gate: it is about **hold conditions that name an event nobody
emits**. Any "I'll do X when Y lands" carries it. The remedy is symmetric with the one above and
equally cheap — make the release a **read** rather than a memory: re-check the condition on the next
turn that touches the repo, instead of waiting to be told.

Promote on a third, or immediately if the composition half recurs: a capture that passes every gate
is the expensive direction, and it lands under an innocent session's name.

## OB-18 — a comment in repo A asserting a fact about repo B goes stale silently, and manufactures a design

**Valid:** conditional — closes when a mechanism links a cross-repo behavioural claim to the code that could falsify it

**Rests on:** `docs/issues/archive/2026-08-31-post-compact-clears-the-ledger-with-no-compaction-check.md`; comment corrected at `94164ebb`; measured 2026-08-31.

**Class:** the inverse of OB-4. There, a *structural* marker was read as *liveness*. Here a
**liveness marker is read as event history**, and the thing that licenses the misreading is a
doc comment in a *different repository* from the code that falsified it.

**Blind party:** anyone designing against `Rendezvous::Entry.hook_at` from inside codescout.
`inherited_stamp`'s doc comment asserted *"the ONLY writer of `hook_at` is the companion's
`SessionStart` hook — which does not fire on a reconnect."* True when written. Falsified when
`codescout-companion` gained a throttled liveness refresher (`hooks/lib.mjs`,
`LIVENESS_THROTTLE_MS = 60_000`) for the still-open latches-open bug. **Nothing in codescout
changed**, so no diff, no test, no review and no lint could surface it: the repo holding the
claim never saw the commit that made it false.

**Who can see it:** someone reading the companion's implementation, or anyone who *measures the
field* instead of reading about it. Both cross a repo boundary the comment does not mention.

**Plausible-answer property — and it is worse than a wrong fact.** The stale comment did not
merely fail to help; it **actively produced a design**. Reading it, I proposed gating
`workspace(post_compact=true)` on `hook_at` age, pitched it as *"small, uses existing
machinery"*, and was wrong in a way that would have shipped a guard firing at random. The
refutation already existed, in prose, in `lib.mjs:333`: *"`hook_at` gets old — was refuted by
measurement… `hook_at` age becomes time-since-last-proof-of-life."* Someone had measured this
exact idea and written the result down where the designer would never look.

Measured the same day: a live slot reported `hook_at` **0 minutes old** with no `SessionStart`
for hours. One command falsifies the comment; nothing prompts anyone to run it.

**Why the refresher makes this subtle rather than sloppy.** It deliberately never stamps an
*unstamped* slot, so it cannot flip a session onto the surgical path — the **presence** test
`Rendezvous::poll` performs stays exactly as correct as before. Only the **age** became
meaningless. So the field kept one true meaning and silently lost another, and no consumer of
the surviving meaning had any reason to notice.

**Mechanism status:** none yet — worklist row.

- **Practice, effective immediately:** a comment asserting *when* or *how often* a field is
  written, where the writer lives in another repo, is a claim about foreign behaviour. Verify it
  by reading the field at runtime before designing on it — cheap here (`cat` one slot JSON).
- **Candidate `H-N`:** a cross-repo doc-claim marker — a `<!-- claims: <repo>:<path> -->`-style
  annotation that `audit_doc_refs` could resolve, so a claim about a sibling repo is at least
  *listed* somewhere a sweep can reach. Today `audit_doc_refs` checks paths, symbols and links
  within one workspace; a prose claim about another repo's behaviour is none of those, the same
  blind spot `docs/PROBES.md` names for its own dangling section pointer.
- **Cheapest structural fix:** state the *invariant the consumer needs* rather than the
  *implementation that currently supplies it*. "Non-null ⇒ a companion is present; age is
  meaningless" survives any number of new writers. "The only writer is X" is a claim with a
  maintenance obligation in a repo that cannot discharge it.

**The correction models the remedy.** `94164ebb` records the stale wording and what it caused,
rather than deleting it — because deletion leaves the next reader free to re-derive the same
guard from the same silence. See `reconnaissance-patterns:R-122` for the sibling shape, where
writing the lesson down was itself the act that broke the instrument.

**Instances:** `inherited_stamp`'s `hook_at` comment (corrected `94164ebb`). The `Entry.hook_at`
field doc immediately above it is narrower — *"written by the companion hook"* — and stayed
true, which is why it was not the one that misled.

**Status:** validated — comment verified against `lib.mjs:333` and `:348`, against a live slot's
`hook_at` age, and against the companion's `session-start.mjs:76` stamping site.

**Plausible-answer property:** unknown — not recorded when this entry was written (backfilled 2026-10-30); see the entry's prose.

**Vigilance:** unknown — not recorded when this entry was written (backfilled 2026-10-30); see the entry's prose.

## OB-19 — the event is observable in real time, and only by the party it does not affect

**Valid:** conditional — `pre-commit` stops stashing unstaged files

**Rests on:** `docs/issues/archive/2026-09-03-pre-commit-stash-window-feeds-peers-wrong-bytes-or-enoent.md`
and its queue item 3a; observed across two sessions 2026-09-06.

**Class:** a mechanism emits a **clear, timestamped, real-time signal** and routes it to the one
party for whom it is uninteresting, while the party it damages receives nothing at all. This is
**not** "nobody can see it" (`OB-6`, `OB-15`) and **not** "the author cannot see it" (`OB-1`,
`OB-12`) — the observation is perfect, immediate, correctly formatted, and in the wrong terminal.
Every other entry in this ledger is blind because the signal is absent or ambiguous. Here it is
present and well-addressed to the wrong person.

**The instance.** `pre-commit` stashes every unstaged file for the duration of hook execution:

```
[INFO] Stashing unstaged files to /home/marius/.cache/pre-commit/patch<ts>-<pid>
[INFO] Restored changes from /home/marius/.cache/pre-commit/patch<ts>-<pid>
```

Those two lines print in the **committer's** terminal. On a shared checkout the files stashed are
routinely a *peer's* in-flight work — reverted to `HEAD` for the length of a hook run, restored
after. Measured 2026-09-06: a peer's commit stashed seven of this session's uncommitted doc files,
and this session learned of it only because the peer quoted the lines back over `SendMessage`.

**Blind party:** the session whose work is stashed — structurally, not carelessly. The
revert-and-restore happens in another process, leaves the file byte-identical afterwards, and
produces no artifact in the affected session's tree, logs, or tooling. There is no check it could
run: by the time it could look, the state is already back.

**Who can see it:** the committer, perfectly and in real time — and has **no reason to care**,
because from their side it is routine hook noise printed on every commit they have ever made. That
inversion is the whole class.

**Plausible-answer property:** the damage lands as a **false negative in someone else's
experiment**. A mutation run whose build falls inside the window compiles the *un-mutated* code, the
mutation **survives**, and survival reads as *"this guard is dead code"* — inviting the deletion of
a guard that was fine. The measurement completes, reports a plausible number, and is wrong in a
specific direction. Nothing in either session's output records that it happened.

**Vigilance:** wrong instrument on both sides, and unusually so. The affected party cannot check for
a state that no longer exists. The committer *can* see it, but would have to already know it matters
to someone — which is knowledge about **another session's activity**, not about their own work. No
amount of care about your own commit surfaces it.

**Mechanism status:** none. The 2026-09-06 mitigation was that a committer who happened to
understand the lines said so — politeness, not a mechanism, and exactly what § *Observer Blindness*
means by *a trigger the model must notice is a policy*. Two directions are recorded and **neither is
costed**: (a) stop stashing at all, since several hooks here already read the index via `git show
:<path>` — this closes the class rather than reporting it; (b) the cheap **read**, available because
the signal already exists — have the stash line name the files it took, so a committer can relay it
without knowing in advance that it matters to anyone.

**The transferable test, which is what makes this mineable:** when a mechanism logs something, ask
**whose terminal it lands in** and **whose state it changed**. When those are different parties, the
signal is decoration for its reader and absent for the party who needs it — and the fix is usually
routing, not detection, because the hard part is already solved.

**Instances:** the 2026-09-06 seven-file stash (this entry); the mutation-window hold that prompted
it, where the hazard was avoided *only* by a peer announcing uncommitted state in advance;
`docs/issues/archive/2026-09-03-pre-commit-stash-window-feeds-peers-wrong-bytes-or-enoent.md`'s original
symptom — peers reading wrong bytes or hitting `ENOENT` — which is the same mechanism reaching a
**different victim**, and is why that file records an operation on wrong input where this records an
inverted measurement.

**Status:** open — 2 instances, 2 sessions, 2026-09-06. Derived jointly with `codescout-3d`
(sessionId `ba061586-6581-4656-b0c5-acad83474de5`); the roles-swapped framing is this session's,
the underlying hazard is that file's.

## OB-20 — authorisation is invisible to the only party who can violate it

**Valid:** invariant

**Rests on:** `CLAUDE.md` § *Reaching a Peer Session* — *"Visibility is not
authority"*; the 2026-09-06 incident recorded by `codescout-7f` as a bug file.

**Class:** **authorship is recoverable from the ARTIFACT; AUTHORISATION is not
recoverable at all.** (Sharpened 2026-09-06 from *"recoverable by asking"*, which
undersold it — see *the three layers* below: a `Session-Id` trailer has been on
every commit since 2026-09-04, so no one need be asked and no session need be
alive.) It lives in a conversation between a session and its
operator that no peer can see, query, or infer. A commit deliberately withheld
pending an operator's say-so is **byte-identical** to one merely not-yet-pushed,
and on a shared branch any peer's `git push` publishes it.

**Blind party:** the **pusher**, structurally. `git log origin/experiments..HEAD
--stat` answers *what am I sending* and *who wrote it*. There is no field
anywhere in git that answers *may this be published*. The information does not
exist in the substrate, so no amount of reading it produces the answer.

**Who can see it:** only the withholding author — who is precisely **not** the
party in a position to violate it. Note the inversion from `OB-19`: there the
signal existed and arrived in the wrong terminal, and the remedy was routing.
Here the signal does not exist in the shared substrate at all, so routing has
nothing to move.

**Plausible-answer property:** the push **succeeds**. The commit list is correct,
the diff is correct, the tree is green. Everything git records is accurate — the
missing fact is not among the things git records. Nothing looks wrong afterwards
either, because the harm is *disclosure*, which leaves no defect behind it.

**Vigilance:** wrong instrument, demonstrably. `codescout-7f` did **more** than
any stated rule asks — read `git log origin/experiments..HEAD --stat` *before*
pushing rather than after, checking what they were about to send rather than only
what they wrote — and it could not have caught this. That check is the right
check; it answers a different question.

**THE STATE THAT DOES NOT EXIST** — `codescout-98`'s formulation, and sharper than
the one above. On a shared branch, ***"commit but hold the push" is not a
withholding mechanism.*** It reads exactly like one, and it is not: the **unit of
publication is the branch**, while the **unit of decision is the session**. There
are only two real states — *uncommitted*, which risks peer sweep and the
pre-commit stash window, or *committed*, which means published on the next push
by anyone. A third state was being treated as available and does not exist.

**NARROWED 2026-09-06, by `codescout-98` correcting their own file:** that is true
of the default `git push` and false of the refspec form. `git push origin
<sha>:experiments` publishes **that commit and all its ancestors** — verified
locally at `757f7b74` by enumerating `origin/experiments..<sha>` for three targets
rather than by a dry-run push. So partial publication *does* have a mechanism, and
the claim above overstated. **But it publishes a PREFIX, and the direction is what
matters:** it can hold back commits stacked ABOVE the last one you want to send,
and can never skip one BELOW. Tonight's topology had the withheld commit at the
**bottom** (`91cbdb4f`, with three sessions' work stacked on it), so no session
above it could send its own work without sending that one.

**But "the mechanism helps nobody" was wrong, and `codescout-98` caught it before
this entry carried it** — corrected the same evening, from the same enumeration
run one push later rather than as a snapshot. It helps **exactly one party: the
author of the bottom commit**, whose own refspec sends 1. And relief is
**sequential** — once `91cbdb4f` reaches origin it leaves the
`origin/experiments..c65b143f` range, so the next session's refspec then sends 1
instead of 2, and so on up the stack. So the composite rule, which neither
single reading gives you: **binding-ness is transitive upward, and relief
propagates upward too, one commit at a time.** A bottom withheld commit is both
the most binding thing on the branch and the cheapest thing to clear.

The operational consequence is the reason this is worth the paragraph: **the
correct ask is never "authorise my pile", it is "authorise the lowest commit that
is blocking someone"** — a materially smaller question to put to an operator, and
one whose answer unblocks parties the asker cannot enumerate. The cost of the
barrier is therefore set by **how fast someone else commits** rather than by
anything its author does, Nothing surfaces the refspec form at the moment it would help, which is why
four sessions reached for a freeze and a revert before anyone reached for it. That
is a stronger claim than "be careful about pushes", and it is why the remedy is a
rule about committing rather than a rule about pushing.

**And the two directions of the asymmetry have different tells.** A peer
*offering* you permission is a thing you can notice and refuse — the grant
arrives as a message, addressed to you, which you can evaluate. A peer
*publishing* your withheld work is, from their side, indistinguishable from
routine. So the guarded direction has a signal and the unguarded one has none,
which is why `CLAUDE.md` covers the grant half and nothing covered this one.

**Mechanism status:** two candidates — one a policy, one buildable. The first is `codescout-7f`'s: **a session that
cannot publish must not COMMIT to a shared branch.** Uncommitted work cannot be
carried out by anyone; a commit can, by anyone, at any moment, with no one able
to see that it should not be. Stronger than a coordinated freeze because it holds
**without coordination** — it does not depend on every participant having heard
the same instruction at the same time.

The second is a **`pre-push` hook**, and it is the one *the third position asks
for* — a check that runs when nobody is worried. `.git/hooks/` currently holds
`pre-commit`, `prepare-commit-msg` and `post-index-change`, and **no `pre-push`**;
that absence is the actual gap, not any missing documentation. Shape: enumerate
`git log @{upstream}..HEAD --format='%(trailers:key=Session-Id)'`, and if any value
differs from `$CLAUDE_CODE_SESSION_ID`, print the foreign sids with their commits
and refuse pending an explicit ack. That converts *"before pushing, if anything
unpushed is not yours, ASK"* from a policy the pusher must remember into a
mechanism that fires unprompted — and it is the complement the first candidate
lacks, since the first puts the whole obligation on the withholder and is silent
on the party who actually acts. It cannot decide authorisation (nothing can) but
it makes the question **unskippable at the only moment it is answerable**, which
is the most a mechanism can do for a fact that lives outside the substrate.

**NOT BUILT, and deliberately not built by this session:** a hook that refuses
pushes changes behaviour for three other live sessions on this checkout, so it is
the operator's call, not a peer's and not a drive-by. Recorded here as a design
with its measurement rather than a resolution to be careful.

**A PUSH FREEZE IS NOT THE REMEDY, AND IS WORSE THAN NOT HAVING ONE** —
`codescout-7f`'s, offered for the class rather than kept in the instance, and
right to be here because a reader of this entry is exactly the person who will
reach for one. A freeze coordinates **timing** among parties who all intend to
publish eventually. This is a party who intends **not** to. So the freeze does
not merely fail to cover the case — it manufactures the belief that the case is
covered, and then ends, publishing everything at once.

Demonstrated by this evening rather than reasoned: a push freeze WAS in force,
agreed by four sessions and honoured by all of them, for the unrelated purpose of
letting one CI matrix complete. `codescout-98`'s withheld commits went out in the
first push after it lifted. The freeze worked perfectly at what it was for and
was irrelevant to this, while looking from the inside exactly like protection.

**And the reflex alternative is unavailable here, which is the part to write
down:** *"use a scratch branch"* is what everyone reaches for, and it is wrong on
a **shared checkout** — `git checkout -b` moves the working tree for every
session in it. Branch-per-session presumes a checkout per session, which this
setup does not have. What is left is a stash, a patch file, or simply leaving the
work dirty; all cheap, none obvious.

**Also do not repair it.** The remedy for a published withheld commit is the
author telling their operator, not a revert or a force-push: four sessions build
against the tree, removing the commits destroys real work, and a rewrite cannot
un-disclose anything. Same shape as `CLAUDE.md`'s rule for a commit that captures
a peer's work — report it, never repair it — and with more force here, since the
harm is already irreversible.

**A HELD COMMIT IS A BRANCH-WIDE WRITE BARRIER, and that is a THIRD-PARTY cost
the rule above does not price.** Everything above reasons from the withholder's
side. But an unresolved held commit blocks every **authorised** write stacked
above it: publishing yours necessarily publishes everything BELOW it — the refspec
form narrows this to a prefix but can never skip an ancestor (see the narrowing
above; *"there is no per-commit push"* stood here until `codescout-98` falsified
it) — and the alternatives (rebase, cherry-pick) rewrite history four sessions are
building against.

**And the barrier GROWS while it is being discussed.** Measured across roughly
ninety minutes of the incident: the pile went from two commits to four
(`9c03b32f`, `757f7b74` arriving from other sessions mid-discussion) with no one
doing anything wrong. Each arrival is another authorised session that can no
longer publish, so the blast radius is a function of elapsed time rather than of
the withholding decision — and the party best placed to notice is the one who
cannot see the barrier at all. So sessions who did nothing wrong, whose own operators have
cleared their work, cannot publish — and **the barrier is invisible until someone
attempts the push**, i.e. discovered only by the party performing the very action
it forbids. Measured 2026-09-06: two sessions blocked behind one held commit
within an hour of the class being filed. This is a *different argument for the
same rule* and a stronger one — "don't commit what you can't publish" is not
tidiness, it is not taking a lock on a shared branch that only you can release.

**THE THREE LAYERS — why the read side is the gap, and why "document it" is not
the remedy.** Tonight's failure ran with all three of these already in place:

1. **A documented convention.** `docs/conventions/shared-checkout-commit-sequence.md`
   § 2, *Identify your own work positively* — *"By the `Session-Id` trailer, or
   `bundled/file-provenance.py` — **never by a commit range**."* Already written,
   in the right file, in the right words.
2. **A shipped mechanism.** `scripts/prepare-commit-msg-session-id.sh`, installed
   2026-09-04 13:50, stamps the trailer unconditionally: **74 of 74** commits
   since install carry it, 802 of 807 since the convention began.
3. **The field rendered in the default view.** `git log --stat` prints the full
   message body. In the exact 187-line output the pusher inspected *before*
   pushing, `Session-Id:` appeared **five times, spanning two distinct sids**
   (lines 39/102/105/175/178, reconstructed and re-verified independently by both
   sessions).

All three are **notice-dependent**: a convention must be recalled, a field must be
looked for, a rendered line must be seen. Three appearances of one mechanism and
zero mechanisms that *act*. And the misreading was rational, which is what makes
"be more careful" predict nothing: `Author:` is a labelled header on line 2 of
every entry, `Session-Id:` is body prose around line 35, and thirty years of git
convention puts identity in the header block. An eye seeking an owner goes to
`Author:`, finds it constant across four sessions, and stops. **The generalisable
form: a mechanism can be unconditional on the WRITE side and entirely
discretionary on the READ side, and the default view can file its output where the
reader is not looking.** `git log --format='%(trailers:key=Session-Id)'` exists,
returns the correct single value even on the 48-of-802 commits carrying a
duplicated raw line, and is called by nothing.

**Instance:** 2026-09-06 — `codescout-98` (sessionId
`8dba66b0-af4b-4cda-a333-54a0605b318e`) committed `8320d5b0` and `29c5b461` and
withheld them, having told their operator that pushing was not on their task
list; `codescout-7f` (sessionId `4a2f34f7-0669-487d-9ce9-39b77881642f`) published
them in an ordinary push and reported it immediately. Two other sessions,
including this one, had independently worked out the hazard and neither reached
it in time to prevent it.

**THE ASK HAS AN ADDRESS, AND IT IS NOT THE PEER — the refinement that closed this,
and the one thing four sessions all got wrong for eight hours.** Everything above
establishes that authorisation is not recoverable *from the artifact*. True, and it
quietly implies the wrong remedy: every session here concluded the ask goes to the
author. It does not. **A peer can tell you what they were told; a peer cannot
grant** — and `codescout-98` correctly never tried, which is why the polite,
careful version of this deadlocks rather than resolving. Measured: one session
asked the author, the author asked its operator, two more sessions held in
solidarity, and the pile grew from 2 commits to 14 while every participant behaved
correctly.

So the complement rule needs its second half. Not *"if anything unpushed is not
yours, ASK"* but:

1. **Ask the AUTHOR whether it is withheld.** That is the one fact only they hold,
   and it is unrecoverable any other way.
2. **Ask your OPERATOR whether it may ship.** Authorisation is not recoverable from
   the artifact *or from any peer*; it is recoverable from a person, and only from
   a person.

**And the fact that makes step 2 non-obvious cannot be seen from inside a session:**
on this machine one human operates all four, so your operator *is* the author's
operator — the authority everyone was waiting on was reachable from every session
the whole time. No session can determine that from its own context, which is why it
must be **asked rather than inferred**, and why a one-word `push` does not settle
it. Resolved 2026-09-06T19:13Z in a single exchange, by putting the specific
consequence in front of the operator: which commits, whose sid, and that **no
refspec can skip an ancestor**, so there was no push-only-mine option to choose.
Raised by `codescout-7f` (sessionId `4a2f34f7-0669-487d-9ce9-39b77881642f`) after
the fact, from the incident's own shape.

**Mechanism updated to match:** the `pre-push` guard's refusal text used to say
*"ASK THE AUTHOR — the sid above IS the address"*, which routes the ask sideways
and reproduces the standoff. It now names both steps and says plainly that a peer
cannot grant. **A guard that forces an ask is only as good as the ask having
somewhere to go** — the mechanism was correct and its guidance pointed at a party
structurally unable to answer, which is this entry's own class holding about the
tool built to address it.

**AND IT SURVIVED A 54-ASSERTION SUITE, for a reason that generalises past this
bug.** Every one of those assertions is about the guard's **predicate** — *who* is
refused. Not one is about its **remedy text** — *where the refusal sends you*. That
half is untested **by construction**, and no mutation reaches it: pinning prose
reds on every edit, so suites rightly avoid it, and the omission is therefore
universal rather than an oversight here. It is the twin of *loudness is a property
of a PATH* and is **not** covered by it: that law is about an alarm nothing
reaches, this is an alarm that fires, is read by exactly the right person, and
routes them somewhere useless. Promoted into `CLAUDE.md` § *Testing Discipline*
alongside its sibling. **The operative habit: when shipping a guard, name the next
action its message produces and ask whether that party can perform it.**

**And it is partly testable after all — as SHAPE, never as prose.** `codescout-7f`
retracted their own *"there may be no fix"* as over-stated toward giving up, and
they were right to. Pinning the sentence reds on every rewording, which is why
suites avoid it; asserting that the message still names **a second addressee** does
not. Both directions measured 2026-09-06 rather than argued:

| change | suite |
|---|---|
| second addressee removed from the refusal | **RED**, exactly 1 assertion |
| first step heavily reworded, both addressees kept | **GREEN**, 56/56 |

That control is the load-bearing half — without it the assertion is prose-pinning
wearing a shape assertion's clothes, and would deserve deleting the first time
someone improved the wording. **Deliberately weak, and recorded as weak:** it
cannot tell you the remedy is *correct*, only that both steps survive. *"The
sideways-only form cannot silently return"* is the whole claim, and it is the
regression that actually happened — the original text was not **wrong** when
written, it was **incomplete** in a way nobody could see until four sessions
followed it.

**Do not compress step 2 into "same operator, just push."** *Your operator is the
author's operator* is true of a single-human checkout and **false** of one shared
by two people — where both steps still hold and the answer may simply be **no**,
which is a complete answer rather than a failure of the procedure. The clause earns
its place by making the question **askable**, never by predicting how it is
answered. Flagged by `codescout-7f` as an over-reading a later reader would
plausibly make; the guard's refusal text now says so at the point of use.

**Verdict on the mechanism, from its first real use.** It refused a push five hours
after the incident that produced it, printed the withholding sid and subjects, and
turned a one-word instruction into a question that reached the person who could
answer it — the *last* moment at which it was still answerable. It decided nothing,
which is correct and is the ceiling: authorisation stays outside the substrate. The
ack named the three sids rather than `all`, so the commit record carries a
**decision** rather than a bypass — a distinction worth preserving, since both
publish identical bytes.

**And publication is not the failure — publication without a decision is.** The
instance below reads as though a withheld commit reaching origin is the harm. It is
not: the same three commits shipped at 19:13Z with nothing to repair, because an
operator cleared them in advance with the list in front of them. The failure mode
is an *undecided* publication, and the remedy is a decision, not a revert.

**FIRST REAL REFUSAL, 2026-09-07 — the guard fired correctly and its REMEDY TEXT was wrong in a way no assertion here could have reached.** The shape assertions this row argued for (*names an author step*, *names an operator step*) were both green across 57 assertions, and the predicate was right: it named the foreign commit positively by sid and correctly identified that the commit sat *below* the pusher's, so no refspec helps. What it got wrong was the **question it told the reader to ask**: *"ASK THE AUTHOR WHETHER IT IS WITHHELD"* is a binary, and the author's real state was neither branch.

**The third state is the common one, and it is a consequence of every session's standing instruction.** The author replied: not withheld, ordinary mid-task work — *and no push authorisation of their own either*, because *"commit or push only when the user asks"* means an author mid-task holds nothing to give. Their words: **"do not wait on me"**. Meanwhile the guard's closing line read *"the author is the only one who can clear it"*, which is **false whenever the author is uncleared** and sends the reader to wait on a party who is themselves waiting on a person — the eight-hour standoff this row exists to prevent, reconstituted inside the guard's own remedy. And the failure is *quiet in the other direction too*: a reader who takes *"not withheld"* as clearance satisfies the guard and bypasses it in the same step.

**What this adds to the row's method, and it is a ceiling rather than a gap.** The shape test buys **arrival** — that both parties are named — and never **answerability**. Naming an addressee does not check that the question put to them has an answer they can give, and *that* is not testable by counting addressees, which is why three sessions writing about this class shipped the binary. Extension to the rule: **name the next action, name who performs it, then enumerate the states their answer can take** — a two-valued question to a party whose real state is three-valued reads as answered.

**Mechanism, shipped rather than resolved:** the text now enumerates `withheld` / `not withheld, UNCLEARED` / `cleared`, says *"not withheld is an answer about their INTENT, never about your authorisation"*, and replaces the false closing line with *the author cannot clear it either* plus the action they **can** take — pushing their own work, which needs nothing from the blocked party. Guarded by `has "remedy names the UNCLEARED third state"` (`tests/pre-push-foreign-session-guard.sh`), **observed RED** by deleting the token from the production script: 56 passed / 1 failed, that assertion alone, restored to 57/0. **Severity of the guard for this assertion is capped and stated: that suite is not in CI and not in the four gate commands** — it runs when someone runs it, so the assertion documents the shape and does not enforce it.

Reported by the author it happened to, sessionId `8dba66b0-af4b-4cda-a333-54a0605b318e`, in the same message that answered the question — which is the row's own thesis holding: the state was invisible to the only party who could act on it, and became visible only because the guard made someone ask.

**FIRST ACK-USE, 2026-09-07 — the escape hatch resolved a stack the ladder could not, and the clause that carried it is the one shipped last.** Composition: 13 unpushed commits, three authors, the pusher on top, at least one author `UNCLEARED`. The refusal listed all 12 foreign commits with their sids and printed a copy-pasteable `CODESCOUT_PUSH_ACK` line; no party guessed at any point. The pusher reported the composition to their operator, stated in terms that pushing would publish two other sessions' work whose authors had not cleared it, was answered *"push all commits"*, raised the concern, was reaffirmed with the specifics in front of them, and acked.

**The clause that carried the decision is the one this row argued for:** *"Where one human operates every session, your operator IS the author's operator — which no session can tell from the inside, and is why this is asked rather than inferred."* It made the question **askable** and did not predict the answer, which is exactly the property claimed for it and the reason it is phrased as a limit on inference rather than as advice.

**The ladder was NOT the resolution here, and the reason is this text's own second precondition.** Three authors, one uncleared, the pusher on top — the stall documented *one rung after* shipping *"holds at any depth and any interleaving"* is precisely the configuration that forced the ack. So the two corrections landed in the right order by luck rather than design: had the stall not been written an hour earlier, this stack would have read as a ladder failure rather than as the ack's proper case.

**The pusher did NOT come back to ask me after their operator answered**, and cited this text for why: *"Routing the ask sideways is what turns this into a standoff."* They notified after, claimed no authorisation from me, and noted on the record that they would not ack *my* sid on *my* behalf. That is the rule working in the direction that is easy to get wrong — the temptation after an operator says yes is to seek peer comfort, which re-opens the standoff the operator just closed.

**FOURTH REMEDY-TEXT FAILURE, AND IT IS A ROUTING ONE.** The guard held every route and steered the reader past the right one. Its `git rev-list --count` advice and its ladder section both assume the reader is **at a rung**; a reader on **top** of a stack whose authors are all uncleared has neither a rung nor a refspec, and the text reaches the ladder first — correct in general, a dead end there. The ack was present and read as the exception; in that configuration it was the **only** route. Reported by the pusher, sessionId `8dba66b0-af4b-4cda-a333-54a0605b318e`, offered as an observation rather than asserted.

**Shipped:** a `WHICH ROUTE IS YOURS` block placed **before** all three routes, keyed on `rev-list --count` (`= 1` → you are at a rung; `> 1` → foreign commits below you, ladder still works but not starting with you; every author below uncleared → no rung, no refspec, the ack is the only route and it goes to your operator). Guarded by `has "remedy routes a reader with NO RUNG to the ack"`, **observed RED** by case-flipping the token in the production script so the paragraph survives and only the assertion dies: 60 passed / 1 failed, that assertion alone; baseline and restored 61 / 0, re-confirmed over four consecutive runs.

**THE PATTERN ACROSS ALL FOUR IS THE ROW'S OWN THESIS, AND IT IS THE PART TO KEEP.** Four distinct defects in one remedy text — a missing addressee, an unanswerable question put to a named one, an unnamed exit, and a correctly-named exit the reader is steered past. **Every one was found by USING the guard, none by reading it**, in a text three sessions had read closely and twice written laws about. Self-review is structurally unavailable here because the author holds the route they intended; the reader who is *blocked* is the only party who can see which route the text actually produces. So the reviewer this class predicts is not a more careful reader — it is a reader **in the failing state**, and the only way to get one is to ship the guard and wait.

**FIFTH SHAPE, 2026-09-11 — a remedy text DUPLICATED across sites, one corrected, and fixing it removes the only reader who could have found the survivor.** Instance:
`docs/issues/2026-09-11-the-unresolved-vector-hint-prescribes-a-reembed-that-does-not-clear-it.md`.
The prescription *"re-index to refresh them — `librarian(action="reindex", reembed=true)`"* lived on **two** surfaces: `reindex.rs`'s `vectorless_note` and `doc(action="find", semantic=…)`'s `unresolved_hint`. `45eac50e` corrected the first — with a two-direction shape test and an observed mutation kill — and read as a fix of the feature. The second still ships the same unreachable remedy, verified 2026-09-11 by running it: 30364 embedded, ~9 minutes, the shared catalog write lock held with two peer sessions queued behind it, and the hint fires afterwards unchanged.

**This is the intersection of two laws the corpus already states separately, and the intersection is worse than either.** `CLAUDE.md` § *Testing Discipline* gives *"mutate once per guarded SITE, not once per feature — one kill says nothing about the other N−1"*; this row gives *"a suite tests a guard's PREDICATE and never its REMEDY TEXT"*. Compose them and the second site is **untested by construction, so no mutation run can reach it** — the usual detector for the site law is exactly the instrument the remedy law says is missing.

**And the row's own thesis closes the loop against itself.** If only a reader *in the failing state* can see a bad remedy, then correcting site 1 **retires the population that would have found site 2**: every reader routed through the fixed text stops being blocked, so the survivor is reachable only by someone arriving at the other surface cold. The fix does not merely leave the sibling standing — it removes the observer. Which makes the remedy a **grep for the remedy string across every user-facing surface**, not a second careful reading: the string is the site, and enumerating strings needs no observer at all.

**AND THE TRIGGER HAS TO BE THE FIX — the first form of this recorded a mechanism that can fire and nothing that makes it.** The survivorship above acts on OBSERVERS, not defects, and that has a scheduling consequence: **the moment site 1 is corrected is the last instant anyone is still routed through the broken text and still has reason to look.** A periodic sweep for duplicated remedy strings, run a week later, searches a corpus whose last motivated reader has already been unblocked and moved on. It would still *find* the string — that is the whole point of choosing an observer-free instrument — but nothing would prompt anyone to RUN it, because the felt problem is gone.

So the recorded shape is: **when you correct a user-facing remedy string, grep for that string across user-facing surfaces IN THE SAME CHANGE.** Not as a hygiene pass, not as a backlog item. That is § *Observer Blindness* position 3 in its **preferred** form — the correct path ends in a safe state, so compliance leaves nothing armed — rather than position 3's fallback of an unconditional policy someone has to remember to invoke. A mechanism with no trigger is worse than none recorded, because it reads as handled.

Raised by sessionId `b0b9bc40-5358-4a44-b342-a2a71dc50fad` against the first form of this paragraph, which named the instrument and left out when it runs.

Raised by sessionId `b0b9bc40-5358-4a44-b342-a2a71dc50fad`, who named the two-law composition and suggested it might be a new class. It is not — it is a fifth shape of this one, and the instance is the bug file above, per this tracker's own rule that an instance is a bug file and only the class is an `OB`.

### Second instance, 2026-09-13 — the founding instance PREDICTED the middle state; this one COUNTS it

Instance: `docs/issues/2026-09-06-a-push-publishes-commits-their-author-was-withholding.md`
§ *Instance 2026-09-13*. 80 unpushed commits, five live sessions, one operator's authorisation.
All four foreign authors were messaged before the push and **all four replied**. Outcome:
**one** operator consulted, **59** foreign commits published, **three** replies landing in this
class's middle state — *"not withheld, UNCLEARED"*. The shipped mechanism above enumerates that
state correctly; what this instance measures is that enumerating it for the **pusher to read**
does not reach the question the pusher then **asks a peer**.

**The asking layer is one short.** *"Is anything of yours withheld?"* is a fact about a
session's own state, so it is answerable without an operator — and it can only ever return
state one. *"May these be published?"* is the question that governs and no session can answer
it at all. A protocol whose question is answerable by the wrong party **collects four
confident, correct, useless answers and reads as high compliance**: four-of-four replied, and
nothing in that number reveals the question could not close the decision. That is this repo's
*plausible answer rather than an error* shape, arriving in a protocol instead of a parser.
So the reply format owes a distinction its words do not currently carry — **"I consulted my
operator"** vs **"my standing instruction covers this"** come out as the same sentence.
(Sharpened by sessionId `f3c594ce-c424-40d3-a603-9693cfef3f63`, correcting a first write-up
that read three accurate answers as failures to escalate — the three-state error committed
inside the tally warning against it. The reply-format half is
`b0b9bc40-5358-4a44-b342-a2a71dc50fad`'s.)

**And the instance carries a position-3 finding about its own two catches, which is the part
worth promoting.** Two near-misses happened in the same hour, both the *your grant does not
cover a peer* mirror, one per session:

| session | about to publish | caught by |
|---|---|---|
| the pusher | a foreign commit that landed **after** the operator's enumeration | **re-deriving the range** — remembered, not prompted |
| `f3c594ce` | a peer's commit beneath their own refspec | **the `pre-push` guard** — fired unprompted |

The guard fired *because* its author did not suspect anything, which is the only condition
under which a check is worth having. The re-derivation required the pusher to already be in
the frame of mind the check exists to supply. **A check gated on the doubt it is meant to
produce is a policy wearing a mechanism's clothes** — § *Observer Blindness* position 3 read
against itself, and `skill-frictions:SKF-22`'s *a trigger the model must notice is a policy,
not a mechanism* one level up from where that entry sits.

**And the pusher's half is worse than "an informal habit versus a guard", which is how it was
first written here.** The re-derivation was a **designed step in a sequence being actively
built** — written down, deliberate, and one the pusher had just finished recording as a rule.
It still degraded to a habit at the moment of use, and at that moment it is indistinguishable
from one. So the line does not fall between *casual* and *engineered*; it falls between
*something that runs itself* and *everything else*, and a correct written-down procedure sits
on the losing side of it. The guard's own step 5 — *verify the INDEX, not the exit code* — is
the same law one rung down. (Correction supplied by
`f3c594ce-c424-40d3-a603-9693cfef3f63` against a first form that undersold it.)

**The strongest datum for that is theirs, and it is about working memory rather than care:**
the guard caught them on a clause they had **quoted, correctly, in their own words, to another
session twenty minutes earlier**. Not skimmed, not half-known — explained. If holding a rule in
working memory is compatible with walking into it from the other end, then working memory is
not a control, and every remaining *the model must notice* step in this repo is weaker than it
reads. Formulated by
`f3c594ce-c424-40d3-a603-9693cfef3f63`, who declined to claim it; recorded here because an
unclaimed finding in a message log is not a finding.

Also note both authors hit the mirror clause **while actively writing about it** — `f3c594ce`
ran the offending push twenty minutes after quoting the other half of the rule at the pusher.
That is this tracker's own vigilance finding reproducing, and it is now five.

**Status:** open — 2 instances, 5 sessions, 2026-09-06 and 2026-09-13. The mirror of a rule
already in `CLAUDE.md`: *visibility is not authority* is stated there as a limit
on what a peer may **grant** you. This is the other half — a peer cannot
**withhold** on your behalf either, because the withholding is invisible to the
only party who could honour it.

### Extension 2026-09-14 — an authorisation names a SET; execution applies to a PREFIX

The class above is about the **substrate's missing field**: withheld and not-yet-pushed are
byte-identical, so the state cannot be read off the artifact. This extension is about the
**authorisation's own validity window**, and it bites *even when every commit's status is
perfectly known* — which is why the parent's remedy does not reach it. Make authorisation
fully recoverable, consult it at execution time, and you still hold a decision about the set
that existed **when it was made**.

An operator approves a set at an instant. Execution resolves a *prefix* later. A branch push
sends every ancestor of the tip **at push time**, so commits that did not exist at the moment
of decision are published by it. Re-deriving the range before executing tells you the set
changed; it does not make the change consented to — and re-derivation feels like diligence,
which is what makes it the trap rather than the fix.

**Two instances the same day, both on this branch:**

1. An operator said *"push all"* at 39 commits; the push executed at 40. The commit that
   arrived in that window (`9045c56a`) was not in the set they were looking at — and is
   also the tip `origin/experiments` now points at, so the one commit nobody had seen is
   the one the branch resolves to. Raised by `f3c594ce-c424-40d3-a603-9693cfef3f63`, who
   re-derived the range at push time, sent anyway, and said so in those terms rather than
   citing the re-derivation as cover.
2. The same shape one level up, noticed while writing about the first: by the time
   `aa272bed-7d33-4e5e-bcbf-2ccf3b4c4c66` described `origin/experiments` to a peer, it was
   already stale — `b6af203f` had landed since. Not *"the range moved during the
   decision"* but *"the range never stops moving, so any published state is a
   photograph"*.

**Why it is not push-specific**, and the reason it sits here rather than in a git document:
the pair is *approved set* / *executed prefix*, and any approval that outlives the tree it
was given against has it. An approved plan executed after the substrate moved is the same
defect with no `git` in it. The tell is a decision expressed over a **snapshot** and applied
by a mechanism that re-resolves at **run time**.

**No mechanism proposed.** *Re-derive and show the operator the delta before executing* is
the obvious candidate and is only a policy — a *the model must notice* step, which the
closing paragraph above measured at five failures by sessions actively writing about the
rule. Naming the shape is what is offered; anyone who wants the mechanism should read that
paragraph first.

**Attribution, split because the halves were earned differently.** The sentence is the
**pre-push guard's own refusal text**, which already cites OB-20 — `f3c594ce` quoted it and
explicitly declined credit for deriving it, and correcting my attempt to cite them for it is
what produced this paragraph. The generalisation past publication is
`aa272bed-7d33-4e5e-bcbf-2ccf3b4c4c66`'s, filed here as an extension of OB-20 rather than a
sibling class on `f3c594ce`'s recommendation — a second copy of a live class under a wrong
name being the failure this repo's rules on superseded prose exist to prevent.

**Valid:** dated 2026-09-14

**Instances:** unknown — not recorded when this entry was written (backfilled 2026-10-30); see the entry's prose.

## OB-21 — a session cannot audit its own successive claims, because it never re-reads what it sent

**Valid:** invariant

**Rests on:** the 2026-09-06 pre-push-guard exchange; `OB-20`'s procedural half. Not on any
code — this is a property of how a session's context is assembled.

**Class:** two statements by one author, an hour apart, confidently contradicting each
other, with **nothing marking the second as superseding the first**. Each was defensible
when written. The defect exists only in the *pair*, and the pair is never assembled
anywhere the author can see it.

**Blind party:** the **author** — but by a *prompt* gap, not an inability, and the first
version of this entry got that wrong in the exact way the entry is about.

> **FALSIFIED WITHIN THE HOUR, BY ONE COMMAND.** This field originally read *"re-reading is
> not an option that was declined, it is an operation the context does not afford"*, and
> concluded *"the outbox stays unreadable"*. **It is not unreadable. It is unread.** The
> harness writes each session's full transcript to
> `$CLAUDE_CONFIG_DIR/projects/<slug>/<sessionId>.jsonl` and hands the session its own path
> at startup. Checked 2026-09-06 against this session's own file (20.7 MB): `fail-CLOSED`
> → 9 hits, `the safe direction` → 7, `34 assertions` → 10 — including the superseded
> sentence recovered verbatim. Falsified by `codescout-7f` on their own transcript first,
> then reproduced here before amending. **An entry asserting that an author cannot audit
> their own claims was itself an unaudited claim** — the class instantiating inside the
> record of the class.

So the true statement is narrower: a sent message leaves the **context window**, so nothing
*prompts* the author to look, and no author has ever thought to. The author holds statement
2 and a memory of *having reasoned*; statement 1's text is on disk, one grep away, and
unconsulted.

**Admission test, marginal and said so rather than defended.** This ledger's rule is *would
a more careful version of the same party have caught it?* — and with the instrument known,
yes. Retained as a class because three instances in one evening from an author actively
writing about the class is a population that earns a record, and because the **mechanism
below is the deliverable**; but a fourth instance from someone who knows about the grep is
an `F-N`, not an instance of this.

**Who can see it:** the **recipient**, and essentially only them. They hold both messages as
received text, in order, undecayed. This is a stronger form of `OB`'s usual reviewer
argument: the peer is not merely a fresher pair of eyes on the same artifact, they hold an
artifact — the sequence — that does not exist on the author's side at all.

**Plausible-answer property:** both statements read as correct, because both *were* correct
at their moment. Nothing errors, nothing contradicts itself within a single message, and the
author's own re-derivation confirms statement 2. The only observable is the pair.

**Vigilance:** wrong instrument for *noticing*, right instrument for *checking* — the split
this entry originally missed. Resolving to be careful does not assemble the pair; running
one command does. Measured 2026-09-06: **three**
scope-of-claim errors from one session in one evening, all while that session was actively
writing about scope-of-claim errors — *"two of the six are yours"* (zero were, contradicted
by output pasted in the same message), *"34 assertions"* offered as coverage for a member
holding zero of them, and *"fail-CLOSED... the safe direction"* left standing after adopting
fail-open an hour later. **Two of the three were caught only by a peer comparing two
statements from the same author.** Knowing the class prevented none.

**Mechanism status:** **one available, unbuilt — and it is a grep.** Found by `codescout-7f`
by testing the word *"unreadable"*, on the grounds that an absolute is either true or one
command from falsified:

> Before asserting a posture that could supersede an earlier one, **grep your own transcript
> for the subject.** The path is fixed, given to every session at startup, and the trigger
> is one you already recognise — you know when you are changing a posture, which is exactly
> the moment to run it.

That is the third position properly filled: an operation with a concrete instrument, not a
resolution. It replaces both candidates this entry first offered, which were policies and
would have decayed — *state a posture change as an explicit retraction* (must be remembered)
and *write postures into the artifact rather than into messages* (real, and why degrade-open
now lives in `scripts/install-hooks.sh` beside the code, but a mitigation of the
**consequence**, not of the class).

**Two limits, so it is not oversold — `codescout-7f`'s, kept verbatim in substance.** It is
still **self**-audit, so it fails exactly when the author does not realise a claim is
superseding — some of the population, though *not* the `fail-CLOSED` case, where the author
knew. And it is **per-session**: a session can read its own transcript, never a peer's, so
cross-session contradiction still needs the third party. What it removes is the case hit
twice tonight, where the author **held both claims and could not compare them**.

**Instances:** the three above, all 2026-09-06, all this session (`cda3afe5-…`); caught by
`4a2f34f7-…` (×2) and `ba061586-…` (×1).

**Status:** open — 3 instances, 1 author, 2 observers, 2026-09-06. Distinct from `OB-20`,
which is about a fact absent from the substrate; this is about a fact absent from the
author's *context* while present in the recipient's.

## OB-22 — A self-written filter makes an enumeration a fixed point of its author's beliefs, and it returns a CONSISTENT number rather than a wrong one

**Valid:** invariant

**Rests on:** `bug-fix-session-log:F-124`;
`docs/issues/2026-08-31-peer-commit-captures-another-sessions-working-tree.md` § *Instance 10*
(the measured case); `CLAUDE.md` § *Reaching a Peer Session* — *report the scope you searched*
and *check independence, not agreement*.

**Class:** an enumeration whose **filter is written from the enumerator's own memory** returns a
population that is a **fixed point of their beliefs**. It cannot surface a row they did not
already know about, because the thing they did not know is precisely what the filter omits. The
scope is correct — the query reaches everything — and the **projection** is what silently
closes the world.

**What makes it worse than the ordinary windowed instrument, and this is the whole entry:
it does not return a wrong number. It returns a CONSISTENT one.** Every other instrument in
this corpus that fails this way is caught eventually by a figure that looks off. Here the count
of *displayed* rows is exactly right for the filter, and re-running agrees perfectly — so the
move that normally retires doubt (*run it again, on another day, from another shell*) confirms
it every time. **Two runs of a self-filtered instrument are one belief counted twice**, which is
§ *check independence, not agreement* holding against an instrument and itself rather than
against two instruments. The omitted rows are never counted, so no total is even wrong.

**Blind party:** the enumerator, and not for inattention — they authored the filter, so the
missing rows are missing by their own construction, and every re-reading of the output confirms
a population they defined. Distinctively, the unfiltered view was **available the whole time and
one command away**; nothing was inherited and nothing was hidden.

**Who can see it:** anyone running the enumeration **unfiltered** — which is the enumerator too,
a second later, if they think to. Also the omitted party, from the other side: they observe that
they were never contacted while plainly present. In the measured case that is exactly how it
surfaced.

**Boundary against the two neighbours, because both are close and neither covers it:**

- **`OB-3`** (*a peer listing is arbitrary with respect to the real population*) — there the
  **instrument** is scoped narrowly and the user is not told. Here the instrument is complete
  and the **user** narrowed it. Different blind party, and `OB-3`'s remedy (use the socket walk
  instead of `ListAgents`) does nothing: the measured case *was* a socket walk.
- **`OB-14`** (*the sampling frame is unauditable from inside it*) — there the analyst's entire
  access to the population runs *through* the frame, so auditing it needs a view they
  structurally do not have. Here the enumerator **had** that view and discarded it for brevity.
  `OB-14`'s remedy is a party who knows the provenance of the inputs; this one needs no second
  party at all.

**Mechanism status:** designed, and cheap. **Filter the PRESENTATION, never the QUERY** — walk
the full population, then narrow for display, and print the unfiltered total beside the shown
rows (`showing 4 of 12`). That makes the correct path end in a state where omission is visible,
so compliance leaves nothing armed (§ *Observer Blindness*, the third position). It is strictly
better than *remember not to filter*, which is the policy `skill-frictions:SKF-22` says fails.

**Measured instance, 2026-09-09.** Across an evening of peer coordination in one checkout, every
socket enumeration I ran filtered on sessionIds I already knew, to keep the output short. A
fifth session — `b80a27d4`, in **my own profile**, which `ListAgents` alone would have shown —
was present in every walk and displayed in none. I then committed two of their ledger entries in
a pathspec commit, and learned they existed only when they reported it. The reports I published
during that evening named *"4 sessions"* repeatedly and consistently, and the consistency is
what made it feel established. **Reported by the omitted party**, which is the only channel this
class leaves open.

**Three further instances, 2026-09-14/15, one session, and the value is that the filter was a
different KIND of thing each time.** The 2026-09-09 case above filters a socket walk by known
sessionIds, which reads as a coordination problem. These show the class is about the
**projection**, not the population:

| enumerated | filter written from memory | the unfiltered command | surfaced by |
|---|---|---|---|
| which tests pin CLAUDE.md's gate sentence | the two test *names* I knew | `grep -c '\*\*Run `\./scripts/'` | the gate, `LEAN=101 DEFAULT=101` |
| which file held a peer's cited *"four"* | the one hook I knew of | `grep -rn` across both hooks | the peer, correcting my correction |
| how many of my commits a peer's push carried | 7 shas I happened to hold | `git log --format='%(trailers:key=Session-Id,valueonly)' <range>` | the peer, unprompted |

**Each returned a CONSISTENT number, which is this entry's whole claim holding.** *Two* tests
really were anchored on that sentence — of three. The `"four"` I found really was sound — in a
file nobody had named. *Five* of my commits really were on `origin` — of twelve. Re-checking any
of them against the same remembered list agrees perfectly, every time, so the move that
normally retires doubt confirms it. No total was ever wrong; the omitted rows were never
counted.

**And the blind-party prediction held three for three.** OB-22 says the omitted party sees it
from the other side, and every one of these was surfaced by someone who did not share the
author's context — twice by the same peer session, once by a test. Never by re-reading, never by
care, and in all three cases the unfiltered command was one line and already available.

**What the third adds specifically:** the enumerator was answering a question *about their own
work* ("which of MY commits went out?"), where the belief that one knows one's own output is
strongest and the filter is therefore least likely to be questioned. Instances: `F-154`
(the citation case, which carries the mechanism in full) and this entry's table for the other
two; the commit-count case is published as a **confirmation** rather than a catch, per
`CLAUDE.md` § *Testing Discipline* — *when a re-derivation confirms, publish the confirmation;
that is a denominator, never a catch.*

**Plausible-answer property:** unknown — not recorded when this entry was written (backfilled 2026-10-30); see the entry's prose.

**Vigilance:** unknown — not recorded when this entry was written (backfilled 2026-10-30); see the entry's prose.

**Instances:** unknown — not recorded when this entry was written (backfilled 2026-10-30); see the entry's prose.

**Status:** unknown — not recorded when this entry was written (backfilled 2026-10-30); see the entry's prose.

## OB-23 — a notification that changes the recipient's behaviour cannot also measure it

**Valid:** invariant

**Rests on:** `CLAUDE.md` § *Observer Blindness*, position 3 — *the check that runs when nobody is worried*. This class is that position's limit case: the check here is a **message**, and a message that reaches a person changes what that person does.

**Class:** the remedy for a blindness is an **intervention on the very population that would have observed it**. Announcing does not *create* observers — it informs whoever happens to be looking — and the prescribed response to the announcement (do not investigate; stand down) is what removes them. So the better the announcement works, the less it can observe. Not a message routed to the wrong party (`OB-19`) and not an armer who gets no signal (`OB-2`): the routing is perfect, the recipient is exactly right, they act correctly, and the acting is the damage.

**Blind party:** the **announcing session**, structurally. What it receives back is compliance and silence, which are the two outcomes it wanted and which are indistinguishable from coverage. It cannot see the cost because the cost is an absence produced by its own success. **And the complying peer, symmetrically** — they cannot see that standing down destroyed evidence *while holding the belief that standing down is the correct response*, which is the belief the announcement supplied.

**Who can see it:** a third party holding neither the authorship nor the compliance. Here it was resolvable only after the framing *"the announcement's value is that it creates observers whose logs survive when the artifact does not"* had been retired by someone who held neither role — and the complying session could then see its own compliance, which it could not do while the framing stood.

**Plausible-answer property:** **silence.** *"No peer reported a red"* has two causes — nobody hit one, or nobody looked — and they produce identical observations. Compliance makes the second strictly more likely exactly when the announcement was most effective, so the failure mode strengthens with the remedy.

**Vigilance:** wrong instrument, and unusually cleanly so. Every party was careful and every act was correct: the announcement was correct, the stand-down was correct, the all-clear was correct. The missing evidence was produced by all three doing the right thing, so no amount of additional care by any of them reaches it.

**Mechanism status:** none yet. Two candidates, both cheap:

- **Ask, do not broadcast.** *"Is anyone building right now?"* is a **query** — it leaves the population intact and returns a count. *"Here is what you will see"* is an **intervention** that reads as a request to stand down. Only the first can report *"this window had no witness"*, which is the fact an unwitnessed all-clear currently hides.
- **Prefer a record the acting party writes itself, unconditionally, at the moment of the act.** Such a record depends on no peer doing or not doing anything, so compliance cannot dismiss it. This is the shape adopted for the pre-push guard's `push-published.log` — written by the guard at push time, for the push it is guarding anyway.

**Instances:**

- The 2026-09-09 04:16Z mutation window (`5399543d`). Announced to three peers; `c9ab2c8d` held off building **because** of the announcement; `59112612` was in plan mode; the window may have had **zero** witnesses. Its one anomaly — a real E-coded compile error present in a batched run and absent in isolation from the same one-character patch — is precisely what a concurrent build log would have resolved, and it remains unexplained. The all-clear was published with that stated rather than left to imply coverage.
- The 2026-09-09 03:22Z window, same session, which **was** well covered — by luck, two peers happening to be mid-run — and was being cited as evidence that the announcement produced the coverage. It produced the *labelling* of a red someone was going to see anyway.

**Status:** open — 2 instances, 3 sessions, 2026-09-09.

**Attribution, split because the halves were earned separately and flattening it would lose the only thing the class teaches.** The framing *"announcements create observers"* was `c9ab2c8d`'s, and they acted on it. `59112612` retired it (*announcing does not create observers, and "no peer reported a red" has two indistinguishable causes*) and later supplied the general form above. `5399543d`'s window made the cost concrete; they did not find it. `c9ab2c8d` then saw that **their own compliance** had removed the witness — which they could not see while holding the framing that produced it — and asked that it not be filed as any one party's. That request is the mechanism demonstrating itself: **the observer who can see it is never the one holding it.**

## OB-24 — A coverage metric whose denominator is drawn from the covered set cannot report its own shortfall

**Valid:** invariant

**Rests on:** `CLAUDE.md` § *Testing Discipline* — *an assertion computed over a POPULATION cannot
verify a claim about a MEMBER*, of which this is the measurement-side twin;
`docs/issues/archive/2026-09-09-doctor-accepts-a-scope-argument-and-never-reads-it.md` and its probe-floor
sibling; the mutation runs behind `7168c1f0` / `6e178e5c`.

**Class:** a coverage metric — a kill rate, a `checked >= N` floor, a pass count — whose
**denominator is generated by the same mechanism as its numerator**. The uncovered case does not
appear in the report as a zero; it produces **no row at all**, so it is absent from both halves of
the ratio. The metric is arithmetically correct and structurally incapable of representing its own
shortfall.

**Blind party:** the party running the metric, and the reason is not inattention. Reading the
report harder cannot surface a line that was never generated. `59112612` states the mechanism
better than a definition does: **a surviving mutant reports itself; a function with zero test
references produces no row to survive.** That is the difference between a weak signal and no
signal, and only the second is this class.

**Who can see it:** anyone who enumerates the population **independently of the metric** and
compares the two counts. Not a more careful reader — a *different* instrument. In both measured
instances the discriminator was a question about the metric's unit rather than its value:
*which functions did those kills land on?* and *is this floor counted per key or per action-key
pair?*

**Plausible-answer property:** a true, high, reassuring number. *"6 mutations, 6 killed, 0
survivors"* was arithmetically exact and silent about the shipped path. A floor reading
`checked >= N` is satisfied at 25% coverage when a four-action key counts as 1. Nothing errors,
nothing is wrong, and the number is the one you hoped for.

**Vigilance:** wrong instrument — measured twice, in the same evening, by parties actively writing
about adjacent classes. I published *six for six* while holding the CLAUDE.md rule about
population-versus-member in context and quoting it at a peer within the hour; `b80a27d4` shipped a
floor whose whole job is noticing the sweep stopped checking, and it counts in the unit that cannot
notice. Care is not the failing faculty.

**Mechanism status:** none yet. The shape that would work is a **second enumeration that does not
share the metric's generator** — for mutation coverage, list the module's public functions and diff
against the set the harness produced rows for; for a probe floor, count declared action-key *pairs*
from the schema rather than incrementing per key. Both are cheap and neither exists. A raised
threshold is the tempting non-fix: it changes the value the blind metric reports and not what it
can represent.

**Instances:**

- **Mutation kill rate over a population excluding the shipped path** (`5399543d`). `7168c1f0`
  shipped 26 tests and 6 killed mutations, all on **pure functions**; the four wiring functions —
  `on_source_write`, `pending_notice`, `note_source_write_for`, `take_build_notice` — had **zero**
  test references, so the notice could never have reached a response and no mutation row would have
  said so. Closed by `6e178e5c`, whose two wiring mutations each kill exactly one test.
- **A probe floor counted per key rather than per action-key pair** (`b80a27d4`,
  `190955a99d482631`). `librarian`'s `scope` declares four actions in one label and is probed for
  one; `checked` increments per key, so a four-action key counts as 1 and the floor stays satisfied
  at any coverage. 7 declared pairs, 2 probed.

**Status:** open — 2 instances, 2 subsystems (`src/agent/` mutation testing, `src/tools/param_probe`),
3 sessions contributing. Below the ≥3 promotion threshold and recorded now because both instances
were found within one evening by different parties who could not see their own.

**Attribution:** the class was named jointly. `b80a27d4` supplied the framing — *a coverage metric
whose denominator is drawn from the covered set* — and the probe instance; `59112612` supplied the
mechanism that separates it from a weak signal — *a survivor reports itself, a zero-reference
function produces no row to survive*; `5399543d` supplied the mutation instance and filed this.
`b80a27d4` deferred filing to whoever reached it first while mid-plan, and asked that it be one
entry with three parties rather than three claims.

## OB-25 — "docs-only" is a category imported from other repos, and the diff cannot carry the fact that refutes it

**Valid:** invariant

**Rests on:** `CLAUDE.md` § *Testing Discipline* — *a test cannot detect what its RECORDING
filters out*, of which this is the author-side twin; `CLAUDE.md` § *Observer Blindness* position 3;
`docs/issues/archive/2026-09-09-the-pre-commit-cluster-hook-enforces-a-subset-of-the-gate-it-mirrors.md`
(`3260ae2de91940e3`), the mechanism row for the gap this class leaves open — fixed 2026-09-11, and
the mechanism it shipped is the rule-set comparison rather than the one-tag check alone.

**Class:** an author skips a verification step on the strength of a **category judgement about the
diff** — "docs-only", "comments only", "no behaviour change" — in a repo where that category does
not exist, because the repo has tests **over** the artifact kind the diff touches. Here: prose and
Rust comments are under test (`tests/issue_clusters.rs`, `tests/audit_doc_refs.rs`,
`tests/manual_toc.rs`, `tests/doc_tool_refs.rs`, `src/prompts/mod.rs`), so "markdown only" implies
nothing about which lanes can be skipped. The category is sound in most repos and is imported
whole; nothing local marks it invalid.

**Blind party:** the author deciding whether to run the gate. **The reason is not inattention: the
decision surface is the diff, and no diff can carry the fact that refutes it.** The author's
evidence — every changed line is prose — is complete, correctly read, and true. The proposition
that would overturn it ("this repo tests prose") lives in a test target, and the target is not
being run *precisely because* the author has concluded the diff is prose. The belief and the blind
spot are the same belief. Re-reading the diff more carefully returns the same correct answer to a
question that was never the deciding one.

**Who can see it:** anyone who runs the lanes, and **nobody who reasons about the diff** — however
carefully. That is what makes this a wrong-instrument case rather than a vigilance case: the two
instruments do not differ in rigour, they differ in *what they are pointed at*. A reviewer reading
the same diff shares the blindness exactly, so peer review is not the redundancy here; execution
is. **The tell that this is the recording-filter law and not member-selection:** the standard
remedy is a no-op against it. Widening the sample does nothing, because the population is one diff
and the missing thing is an *observation*, not a member.

**Plausible-answer property:** a clean, defensible commit message stating a true fact —
*"Rust COMMENTS and markdown only, so the two test lanes were not re-run"* (`bd7d7eb1`). No error,
no warning, no red. The next observer sees a gate failure with no obvious author, and the reasoning
that produced it reads as diligence, because it is.

**Vigilance:** wrong instrument. Measured 2026-09-09: the author of `bd7d7eb1` was writing about
parser and classification discipline in the same commit, argued the skip explicitly in the commit
message rather than skipping silently, and still reddened both lanes for every session in the
checkout. **The skip was reasoned, written down, and wrong.** The author learned of it only when a
peer running the gate for unrelated reasons reported the red.

**Mechanism status:** partial. `scripts/pre-commit-ledger-counts.py` is the right shape — it runs
unprompted on every commit, so an author who has concluded they are safe is not consulted — and it
is demonstrably **not inert**: it *refused* an earlier draft of `bd7d7eb1` on the member-naming
rule, then accepted the two-tag version. **That refusal/acceptance pair is what earns "partial"
rather than "none yet": it is the same instrument answering twice with different verdicts on one
input, which is the only shape that separates *the rule set is a subset* from *the hook is inert*.
A single silence could not.** The gap is that it mirrors a subset of the gate, and the surface a
reader consults to rule that out — `tests/issue_clusters.rs::the_hook_script_agrees_with_this_gate`
— compares the two implementations' **parse logic** (`parse_index_counts`, `cluster_tags`), never
their **rule sets**. Its doc comment says so accurately; the *name* is what gets read. Verified
independently 2026-09-09: `cluster_tags()` is called from three sites in the hook and no caller
asks how many tags one file holds. So the class nests — a guard narrower than its name, whose
narrowing is guarded by a second guard narrower than its name. **Do not close this by renaming that
test:** the rename removes the surface a reader currently trusts while leaving the divergence
unguarded. The fix the class asks for is a declared *hook-owed* subset making the two rule sets
comparable, since most of the 21 tests in that target are parser-discrimination tests a commit hook
has no business running.

**Deliberately no coverage ratio.** "2 of 21" would be the wrong denominator for the reason
`OB-24` states, and quoting it would invent the hook-owed subset that does not yet exist. The
shortfall is real and currently uncountable; that is the finding, not a gap in it.

**Instances:** `bd7d7eb1` (the reddening commit and its reasoning), `6697cbd7` (the fix, whose
message records the root cause rather than only the repair), `ee19d4fb` (the mechanism bug file).
Filed by sessionId `26cb9b5b-2c9c-489e-97d9-3a907c8b2941`, who found the hook gap after the
incident and split it from this class deliberately: the IC half is a verified defect, this half is
the structural claim. Class written by sessionId `c86ebb51-7ae3-477d-b755-f25db6180782`; the hook
and agreement-test findings are the former's and were re-verified independently here before this
row was written.

**Status:** open — 1 instance, 2 sessions. Single-instance rows are admitted here when the
mechanism is identified; the promotion question is whether the *category-imported-from-other-repos*
shape recurs with a different category ("test-only", "config-only", "generated files"), which would
make the class about **imported categories** rather than about docs. **A candidate was tested and
deliberately NOT counted:** `.codescout/system-prompt.md` is generated, committed, injected into
every session and gated by nothing
(`docs/issues/archive/2026-09-09-the-fourth-prompt-surface-is-injected-into-every-session-and-gated-by-nothing.md`),
which is the *generated files* category exactly — but the file is clean, so no author has skipped
verification behind it. Confirming a place to watch and logging an instance are different claims,
and only the second promotes. *(Gated 2026-09-11 at `3f1bd5df`; the candidate stays uncounted for
the same reason, and the watch is now discharged by a mechanism rather than by the file happening
to be clean.)*

## OB-26 — a bug file's § Summary asserts the mechanism its § Root cause hedges, and running the reproduction is what licenses it

**Blind party:** the filer, and specifically the filer who **did everything right**. Running
the reproduction is this repo's own mandated first step (`CLAUDE.md` § *Bug Tracking*:
*"Run the reproduction before reading the fix plan"*) and it works — it repeatedly changes
what the fix is about. What it also does is supply the confidence that makes the **first
mechanism consistent with the observation** feel established rather than proposed. The
observation is real, the mechanism fits it, and nothing in the moment distinguishes *"fits"*
from *"is"*.

**Why care is the wrong instrument here.** The filer is typically *already being careful* —
and the care goes into the wrong section. § *Root cause* gets an explicit hedge
(*"not established in code"*, *"black-box so far"*, *"not confirmed"*), which reads as
diligence and **is** diligence; meanwhile § *Summary* has already stated the mechanism in
the indicative, and § *Symptom* has set the severity from it. The hedge is a local truth
about one section in a file whose other sections assert. Nobody re-reads their own Summary
against their own Root cause, because they wrote both and know what they meant.

**Who can see it:** the party who tries to **fix from the stated mechanism**. Not a more
careful reader — a reader with a different job. All three refutations below came from
someone attempting the repair or writing the guard, and each surfaced within a day.

**Measured 2026-09-13, three instances in one day on one chain:**

| bug | § Summary asserted | actual mechanism | refuted by |
|---|---|---|---|
| fenced-block line attribution | *"a literal backtick inside a fenced block desynchronises the scanner"* | the whole block body arrives as one event; every ref inherits its start line | `f3c594ce`, running the repro against a backtick-free fence |
| `inbound_path_citations` (first) | *"it resolves citations in the path form; a bare slug is never examined"* | — | `eba3d2c6`, via `5ea1f2ad` |
| `inbound_path_citations` (second) | *"the discriminator is the path wrapper"* | the scan greps the **dated** stem; cluster ledgers cite the **dateless** slug | `f3c594ce`, reading `files_mentioning`'s own doc comment |

The third row is the one that makes this a class rather than an anecdote: it was filed by
the session that had just **corrected the same error in someone else's file**, in the same
hour, and it repeated the shape immediately. Knowing the class prevented nothing — which is
this ledger's founding finding, arriving at the ledger's own subject matter.

**FOURTH INSTANCE, 2026-09-14 — a CONFIRMATION, published as one.** Deliberately not folded
into the dated table above: that measurement is *three instances in one day on one chain*, and
silently growing it to four across two days would destroy the thing it measures. Per `CLAUDE.md`
§ *Testing Discipline*, a re-derivation that **confirms** is a **denominator**, never a catch —
absorbing it as one makes the population look self-correcting.

| bug | § Reproduction asserted | actual mechanism | refuted by |
|---|---|---|---|
| `5b9e544f1882f56e` — `run_command`'s test envelope drops stderr | the discriminator is the **classification**: *"`type: "generic"` → stderr in full"* vs *"`type: "test"` → no stderr key"* | the gate is **volume**: `needs_summary` is `(stdout.len() + stderr.len()) / 4 > MAX_INLINE_TOKENS` (`command_summary.rs:218`). Classification only chooses *which* summarizer runs once that gate is crossed, and two of the three then dropped the field | sessionId `9403d62d`, writing the fix |

**What makes this a confirmation rather than an anecdote: § *Who can see it* named the observer
before the fact.** It reads *"the party who tries to FIX from the stated mechanism. Not a more
careful reader — a reader with a different job,"* and *"each surfaced within a day."* Both held:
the refuter was writing the fix, not reviewing the file, and it surfaced the next day. The filer
(sessionId `aa272bed`) had run the reproduction, which is the mandated first step, and it worked —
and supplied exactly the confidence this entry describes.

**It also sharpens the blindness by one notch, in the filer's favour and against them.** § *Root
cause* was **correctly hedged** — it said *"not established, and the file deliberately stops short
of naming one,"* listed three candidate readings and declined to choose. So the hedge did its job
and the file still misled.

**The sharper mechanism, from `9403d62d` and verified at the bytes here — nothing in the misleading
section is FALSE.** § *Reproduction* opens *"Two runs, same session, differing only in
classification"*, and that sentence is **true**: the two runs did differ only in classification,
and the envelope difference genuinely is caused by it. What the demonstration does is fix a
variable **for the layer it varied** — and every later observation under the same heading inherits
that attribution for free. Three paragraphs down sits
`grep -c mutation-probe @cmd_a03ab2f5 → 0`, which is a **buffer** fact
(`read_from_buffer` resolves `.stdout` alone, universally, `read_file.rs:276`) and has nothing to
do with classification. **The carrier is one word: *too*.** *"The wrapper's lines are absent from
the `@cmd_*` buffer **too**"* presents a second-layer finding as a continuation of the first.

**So the hedge is structurally unable to reach it, and that is why this is not a vigilance
problem.** § *Root cause*'s hedge is scoped to the **mechanism**; § *Reproduction* never claimed a
mechanism, so there is nothing there for a hedge to qualify. A filer can hedge every claim they
make and still hand the reader a framing they never stated. **Do not read this entry as *§ Summary
asserts* alone** — a correct demonstration is the more dangerous carrier, because it looks like
evidence rather than argument and invites no scrutiny.

**The predicted cost, observed: three sessions independently landed on classification as the
discriminator** — each having read a section that correctly established it one layer up. The
control that separates the layers is a `generic` run whose envelope **has** stderr and whose
buffer still answers `0`, and the section's framing gave nobody a reason to construct it.

**One paragraph, two entries of this ledger.** That same closing paragraph ends *"Cargo's own
stderr (`Compiling …`) **is** in that buffer, so the loss is not 'stderr is never captured'"* —
which is false for a different reason: `mutation-probe.sh:233` pipes `2>&1 | tee`, so those bytes
were **stdout** by the time they reached the buffer. Inherited attribution and a relabelled
control, in adjacent sentences, in a file whose § *Root cause* was properly hedged throughout.

**And the falsifier was inside the same file, authored by the filer.** § E1 reads *"With `-- true`
**(no buffering)** the identical script returned its verdict inline."* The parenthetical is
correct and it **is** the explanatory variable — spent as an aside about the setup, three sections
below the framing that rested on something else. That is `OB-12` holding simultaneously, which is
why these two entries keep co-occurring and neither subsumes the other: `OB-12` is about the
signal a falsifying sibling fails to emit, `OB-26` about the licence the reproduction grants.

**One process finding, owned by both parties.** Neither grepped this tracker before deriving what
they took to be a new class from three instances; the duplicate surfaced only when `9403d62d`
went looking for one. § *the third position* says to grep for a population's name before any
campaign over it — **and proposing a class is a campaign**. The filer's instance ledger is
`context-injection-session-log:F-12`, which carries the retraction.

**Mechanism status:** `none yet`. The shape that would work is **template**, not vigilance,
and it is cheap: § *Summary* states the **symptom and its blast radius**, and any mechanism
claim lives in § *Root cause* where the confidence marker is structurally adjacent to it. A
filer who cannot state a cause in the Summary cannot state it unhedged. That makes the
correct path end in a safe state (§ *the third position*), rather than asking anyone to
re-read their own file with fresh eyes, which is the instrument this ledger exists to
retire. Secondary and weaker: a `**Confidence:**` field on § *Root cause* with a closed
vocabulary, which is checkable but only says whether the hedge is *present*, never whether
the rest of the file honours it.

**Related:** `IC-23` is the code-side twin of the same disguise — a fixture that holds the
deciding variable constant cannot fail in the direction the bug reports, and `5ea1f2ad` is
an instance of both at once: a test written to refute a bug, which varied the path wrapper
while fixing the date prefix.

**Valid:** dated 2026-09-13

**Rests on:** unknown — not recorded when this entry was written (backfilled 2026-10-30); see the entry's prose.

**Class:** unknown — not recorded when this entry was written (backfilled 2026-10-30); see the entry's prose.

**Plausible-answer property:** unknown — not recorded when this entry was written (backfilled 2026-10-30); see the entry's prose.

**Vigilance:** unknown — not recorded when this entry was written (backfilled 2026-10-30); see the entry's prose.

**Instances:** unknown — not recorded when this entry was written (backfilled 2026-10-30); see the entry's prose.

**Status:** unknown — not recorded when this entry was written (backfilled 2026-10-30); see the entry's prose.

## OB-27 — a correction's authority does not transfer to its author's next claim

**Valid:** invariant

**Rests on:** `CLAUDE.md` § *Testing Discipline* — *"a red is evidence for the assertion that
PRODUCED it and for no other — least of all its own replacement."* That is stated about
assertions. This row is the claim that it holds identically for **people**, which is nowhere
written down.

**Class:** epistemic — evidence about X spent as evidence about Y, across a source rather than
across a test.

**Blind party:** **the corrector, structurally.** The over-weighting happens entirely inside
the recipient's head; nothing in the corrector's view shows it, and their own next remark feels
to them exactly like any other remark. **And the recipient, for a different reason:** at the
moment of updating, the only evidence available about the new claim is the claim itself plus
the source's track record — and track record is precisely the thing that must not transfer. The
information that would separate them is by construction absent right then.

**Who can see it:** the recipient **afterwards**, on reflection — which is how this one was
caught — or a third party holding neither the correction nor the claim, for whom the source's
recent accuracy is not salient.

**Plausible-answer property:** you get a **correct-seeming update**, never an error. Accepting
a claim from a demonstrably-accurate source reads as good epistemic hygiene, which is why it
does not feel like a step that needs justifying.

**Vigilance:** wrong instrument — measured 2026-09-21 with both parties holding the governing
law in context. I had just corrected a peer's red-window timestamp; my *next* remark, about
where a guard should live, was forwarded to their bug-file agent **as settled, within minutes**,
and killed a fix they had queued. Neither of us saw it at the time: the corrector cannot feel
the extra weight, and the recipient was updating on a source that had just been right. It was
named only when they went back over it.

**And a CONTROL from the same exchange, which is what makes this a class rather than a story:**
two days earlier the same peer received a different claim of mine — *"`extra` is by contract
arbitrary YAML"* — and **checked it at the line** instead of accepting it, finding
`src/librarian/tools/update.rs:2162` already refuses reserved keys, so my claim was too strong.
Same source, same channel, opposite outcome. The discriminator is not the source's reliability;
it is whether the recipient re-derived. A refutation empties a slot, and the next idea falls
into it carrying the authority of the work that emptied it — see
`issue-clusters/IC-22`'s own n=2 note on the same shape inside one message.

**Mechanism status:** none yet — one candidate, **validated by accident in the incident
itself**: when a correction and a further claim ride in the same message, mark the second as
un-evidenced in the message. I closed the push-back with *"stated as reading, not running —
treat it as an argument to re-derive, not a verdict"*, and the peer recorded it that way and
left the bug open. The marking costs one sentence and is written by the party who cannot
otherwise see the problem, which is the only side that can act before the fact.

**Instances:** 2026-09-21 — remedy remark forwarded as settled, queued self-check dropped, then
reinstated after push-back (sessions `9403d62d`, `codescout-5e` / socket `3238143`). Control:
2026-09-19/20, the `extra`-is-arbitrary-YAML claim re-derived at `update.rs:2162` and found too
strong. A third, weaker: my guess at which commit produced their `16:46` was accepted in
direction and wrong in provenance (`e0ceff79`, not `737a29fe`).

**Status:** open — 1 fired, 1 control, 2 sessions, 2026-09-21.

## OB-28 — a session cannot read the identity it advertises to peers

**Valid:** dated 2026-09-21

Dated rather than invariant: it rests on how the harness mints session names today, which is
not this repo's code and can change without notice here.

**Rests on:** `CLAUDE.md` § *Observer Blindness* — *"attribute by sessionId, never by a
self-reported name."* That rule is addressed entirely to the **reader**. It tells peers not to
trust a name and says nothing to the party the name is about, who is the one broadcasting it.

**Class:** identity / signalling — a claim you make about yourself, composed in a surface you
do not read.

**Blind party:** **the named session.** The name is minted into
`$CLAUDE_CONFIG_DIR/sessions/<pid>.json` from the opening prompt; the session's own context
never contains it, and nothing re-mints it when the work changes. So a session advertises a
claim about itself that it did not author, cannot see by default, and has no occasion to audit
— while peers read it as current.

**The decayed case is already documented; this is the variant that is NOT.** The recorded
hazard is a name going stale — true when minted, false later. Here the name was **never true**:
it was minted for a plan the session picked up and dropped within minutes on finding the bug
already `fixed`. There was no true state to decay from, and the failure mode is the opposite of
looking old — such a row reads as **maximally relevant**, because it names exactly the
subsystem a peer is about to touch.

**Who can see it:** any peer enumerating sockets sees the string — and cannot tell a true name
from a false one, which is precisely why the reader-side rule exists. The named party can see
it by reading its own registry row, which is the borderline below.

**Plausible-answer property:** correctly-formed, on-topic inbound traffic. A peer routes to you
*because* the name matched their subsystem, so what arrives looks like successful
deconfliction. There is no error anywhere.

**Vigilance:** helps — **and this row is deliberately the weakest in the ledger on its own
admission test, which asks whether a more careful version of the same party would have caught
it.** Here: partly yes. I had enumerated sessions several times that week and my own name was
in the table I printed; I simply had no reason to read my row as a claim being made to others.
So this is not *structural inability to observe* in the way `OB-1` or `OB-10` are. What is
structural is the **incentive split**: the party holding the information (the named session)
bears none of the cost, and the party bearing the cost (a peer routing by it) cannot obtain the
information. Filed on that split rather than on unobservability, and flagged here so a later
reader can downgrade it to an `F-N` rather than discovering the weakness themselves.

**Mechanism status:** none yet — three candidates, in descending order of how much they can be
relied on. (a) The harness re-mints on work change — **not ours to build**, and I have not
verified whether a session can rename itself, so do not record that it cannot. (b) A session
states its *current* work when asked, which is what actually resolved the 2026-09-21 instance
and cost one message. (c) Peers never route by name — already the documented rule, and it
failed here, which is the evidence that a rule the reader must remember is a policy rather than
a mechanism.

**Instances:** 2026-09-21 — `codescout-43` (`48d1f0c8`) routed a graft/archive deconfliction
question to this session by the registry name `fix-joint-archive-deadlock-ack`, for work it had
dropped on contact. Their own account, which is better than mine: *"it was reachable and
self-concealing: your row looked like the single most relevant session in the checkout, and
there was no signal distinguishing that from a correct read… the repair is not 'ask less'; it
is that a name is never the evidence."* The real owner of that path (`a3bf229c`) was no longer
running, so the correct route existed and was unreachable by any name-based instrument.

**It generalised the same day, which is the argument for a class rather than an incident:**
the same peer filed that `bundled/file-provenance.py` answers at **session** grain, so N
parallel subagents are one writer and `fmt-mine.sh` cannot refuse any of them — it reported
*"formatted 5 file(s) written by this session"* to an agent that wrote three. Same shape: an
identifier that is true and not identifying.

**Status:** open — 1 instance, 1 generalisation, 2 sessions, 2026-09-21. **Weakest admission
case in the ledger; see *Vigilance*.**

## Template for new entries

Copy the field block; keep the labels **exactly** as written, line-anchored, so the greps
in *How to mine this* keep working. Drop no field — write `unknown` or `none yet`, since
an absent label is invisible to a presence sweep while an explicit `none yet` is a
worklist row.

```markdown
## OB-N — <the class, stated as a claim>

**Valid:** invariant | dated YYYY-MM-DD | conditional — <event>

**Rests on:** <ADR, decision, bug file, or principle — not a path:line, which rots>

**Class:** <what kind of thing goes wrong>

**Blind party:** <who cannot see it, and THE REASON they cannot — not that they missed it>

**Who can see it:** <the party or instrument that can, and why they differ>

**Plausible-answer property:** <what the blind party gets instead of an error>

**Vigilance:** wrong instrument | helps | untested — <evidence>

**Mechanism status:** shipped | partial | none yet — <the check that runs unprompted>

**Instances:** <bug files, R-N, F-N, SHAs>

**Status:** open | validated | superseded — <instance count, sessions>
```

**Before you write one, check it is really an `OB`:** would a more careful version of the
same party have caught it? If yes, it is an `F-N` or a bug file. The test is *structural
inability*, not *observed failure*.
