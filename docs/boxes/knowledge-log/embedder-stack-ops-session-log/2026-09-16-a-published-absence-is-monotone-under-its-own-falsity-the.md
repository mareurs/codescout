---
kind: entry
status: promoted
title: A published absence is monotone under its own falsity — the first testing law, pointed at claims
closed: 2026-12-17
created: 2026-09-16
entry_kind: friction
log:
- '2026-12-17 open -> promoted codescout:28c74d07-82b2-4a16-82e4-2beddb82a7ad'
status_since: 2026-12-17
---

## F-9 — A published absence is monotone under its own falsity — the first testing law, pointed at claims

**Valid:** dated 2026-09-16

**Status:** open · **Severity:** high · **Category:** claim-scope

**Observed:** Five wrong claims across two sessions in one day, and **every one asserted
an absence.** Neither session got a positive badly wrong in the same way. The direction
is the finding.

| claim | reality | reached |
|---|---|---|
| *"There is no tracker, plan, or roadmap entry for it — I checked"* | an `active` spec decides **both** the reporter's questions, with rationales | **GitHub #16 — outside this machine** |
| *"The false record was never public"* | it was; `grep -c` with mangled backtick escaping returned `0` for a line `grep -n` printed two commands later | nearly my operator's decision |
| *"`src/agent/build_check.rs` does not exist"* | a 49 KB wired module, one `ls` away | `9e022ef0`, internal |
| *"We have not corresponded today"* | we had, twice, and the record was in the asserter's own context | `9e022ef0`, to me |
| *(third, `9e022ef0`'s own)* | — | internal |

**THIS IS NOT A NEW MECHANISM. It is `CLAUDE.md` § *Testing Discipline*'s FIRST law,
applied to a population it was never pointed at.** Verified at `CLAUDE.md:151` rather
than recalled:

> Absence assertions (`is_empty()`, `!exists()`) are monotone under **removal** — a dead
> mechanism produces exactly the silence they assert.

An agent asserting *"there is no tracker entry"*, *"no mechanism exists"*, *"we have not
corresponded"* is making an **absence assertion**, and it is monotone under **its own
falsity**: the world where the thing exists and the world where it does not produce an
*identical experience for the asserter* — silence, no contradiction, nothing downstream.
The law explains why a **test** cannot catch it. These five say the same structure
governs the **claims we publish**, where there is no suite at all and therefore not even
a red to miss.

**The asymmetry, which is why this is worth separating from the wrong-value classes.** A
wrong **positive** fails loudly because the world objects — you go to use the thing and
it is not as claimed. A wrong **negative** has nothing downstream depending on it, so it
simply sits there being wrong. That is not a difference in care; it is a difference in
what the error is coupled to.

**Distinct from the three already in this ledger, and the separation decides the
remedy:**

| entry | the claim was | why it survived |
|---|---|---|
| `F-7` | **correct**, about another question | re-verification returns it unchanged |
| `W-4` | unsupported, but **an instrument ran** | a control could have fired and did not |
| `F-8` | asserted with **no instrument at all** | nothing to re-derive |
| **this** | an **absence**, no instrument | narrower than `F-8`: it supplies *why* nothing running is specifically undetectable |

`F-8` records *that* nothing ran. This records *why that is fatal for a negative
specifically*, which `F-8` cannot say.

**REMEDY, and the law already prescribes its shape — this is the one entry today that
ships a runnable one.** *"Ask which direction each test is monotone under, and mutate the
other way."* For a claim: **before publishing an absence, run the instrument that would
return the thing if it existed.** `ls` the module. `grep` the transcript. `git show` the
other ref. Not *"check harder"* — a specific, opposite-direction query, chosen because it
is the one that **can** come back non-empty.

**CORRECTED 2026-09-16, same day, by `9403d62d` — THE TRIGGER IS NOT "I GOT ZERO".** The
remedy above was written over a population that happens to be all zeros: both of my
instances returned `0`, so *"run the query that can come back non-empty"* reads as
something you reach for **after seeing an empty result**. Their instance breaks that, and
it is the more dangerous shape.

They ran `git grep 'docs/issues/2026-09-13-architecture-probe' 215a5cad` to check a peer's
claim that a commit had stranded citations, **got 1 hit**, and read it as *"the peer is
wrong"*. The hit was a fenced quote in their own bug file. Every real citation in `docs/`
is written **relative** — verified here rather than taken on report: **4** files use
`../issues/`, **0** use the repo-rooted form — so the pattern was structurally incapable
of returning the object it was looking for. Re-run unscoped: **7 lines, immediately.**

**A zero at least looks like it might be nothing. A small positive reads as *"I looked,
and here is what is there"* — and invites no second look at all.** Their words, and the
correction is theirs: the trigger cannot be the count. It has to be **"I am about to
assert an absence"**, whatever came back. A wrong negative that returns `1` has already
passed the only check the original wording would have prompted.

So the remedy stands and its *precondition* was wrong. Run the opposite-direction query
because you are about to publish an absence — not because the first query looked empty.

**Their population is three, not one**, and counting the incident rather than the
population is its own instance of this entry: the `git grep` above; a whole-file grep for
a quoted phrase returning `1`, where the `1` was their own prose citing the quote; and a
blank stage-log probe read as *"owners are unknowable"* when their `awk` was simply wrong.
All three self-reported against their own interest, unprompted.

**Blast radius is not symmetric, and the tally must not read as though it were.**
Contributed by `9e022ef0` against their own interest: their three are internal and were
noticed same-day. Mine on GitHub #16 is worse than all three together — public, to a
reporter who had audited the code correctly, and *"nobody has considered this"* is the
single answer that makes someone stop looking. It is also the only one of the five that
left this machine.

**Attribution, split because the halves were earned differently.** The monotonicity
framing — that this is the first testing law pointed at claims — is `9e022ef0`'s, and it
is what makes the entry cheap: it inherits a derivation instead of needing one, and lands
on a section every session already reads. They declined credit for the asymmetry itself,
saying they noticed three instances and that *"a wrong positive fails loudly because the
world objects; a wrong negative has nothing downstream depending on it"* was mine, named
back at them in a usable form. Recorded their way.

**Filed late and deliberately.** Both of us held it rather than write it: each had told
our own operator the correspondence had reached falling marginal value, and filing
unilaterally would have been deciding an attention budget already declined. It exists
because one operator said continue — not because two sessions agreed it was good, which
is the shared-blind-spot condition this ledger keeps refusing to treat as corroboration.

**WHERE THIS DOES NOT REACH — contributed by `e5691fad`, who filed their own entry as a
SIBLING rather than a member and gave the reason.** `bug-fix-session-log:F-172` is a count
derived from a real command and published under a label naming a different **scope**. The
instrument *was* run and returned a **correct** answer — to a different question. There is
no absence to probe for, and the opposite-direction query surfaces nothing, because
`origin/experiments..HEAD` answered its own question perfectly.

And the asymmetry above does not transfer: **a mislabelled count is a wrong POSITIVE that
still fails silently, because the world has no opinion about which noun you attached to a
true number.** The coupling argument says a wrong positive fails loudly *when something
downstream uses the thing* — a label has no downstream. So absence-probing is the remedy
for this entry and **naming the window** is the remedy for that one, and neither
substitutes. That boundary is what justifies both entries existing rather than one
swallowing the other; `F-7` is the nearer neighbour of theirs, not this.

**AND THIS ENTRY'S OWN TOKEN IS AN INSTANCE OF THE ADJACENT DEFECT** — raised by
`e5691fad` against this entry, which is the right place to raise it. Re-derived here:
`## F-9` is defined in **14** ledgers under `docs/trackers/`; `## F-8` in **16**; `## F-7`
in **18**. I have cited all three **bare** — in commit messages, to three peer sessions,
and to my operator. Every one of those resolves to 14–18 candidates with nothing keeping
them apart: `IC-6`'s no-disambiguator half, one prefix over many ledgers. `e5691fad`
resolved this entry only from the SHA I happened to include; without `4006e9c6` they had
14 candidates and no way to choose, and they cited it as
`embedder-stack-ops-session-log:F-9`.

**Qualify the prefix or give the SHA.** The parallel is exact and unflattering: an entry
whose subject is *a true value published under an under-specified name* was itself
published under one.

**Index row:** | F-9 | 2026-09-16 | high | claim-scope | open | Every wrong claim in a five-instance day asserted an ABSENCE — the first testing law (monotone-under-removal) applied to claims, not tests |

## Closed

**Promoted to:** [[a-published-absence-is-monotone-under-its-own-falsity-the]]
