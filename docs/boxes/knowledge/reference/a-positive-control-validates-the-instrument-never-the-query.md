---
kind: entry
status: in-force
title: a positive control validates the instrument, never the query
created: 2026-12-17
entry_kind: reference
log:
- '2026-12-17 new created codescout:28c74d07-82b2-4a16-82e4-2beddb82a7ad'
- '2026-12-17 new -> in-force codescout:28c74d07-82b2-4a16-82e4-2beddb82a7ad'
revisit_by: 2027-03-17
status_since: 2026-12-17
---

## F-8 — a positive control validates the instrument, never the query

**Valid:** dated 2026-09-14

**Severity:** med
**Status:** mitigated

**Observed:** Before renaming a bug file, I checked what cited it:

```
git grep -l "2026-09-14-pre-edit-dirty-check-claims-this-session-did-not-write-its-own-rename" HEAD
  -> 0 hits
git grep -lc "issue-clusters.md" HEAD          # positive control
  -> 122 hits
```

and reported the zero as conclusive, explicitly citing the control as what made it a
measurement rather than a broken grep. `doc(action="move")` then returned
`inbound_path_citations: ["docs/trackers/issue-clusters/IC-2-..."]` — a citation that was
present in the working tree **and** in HEAD the whole time.

**Cause:** [[ic-2-gate-keyed-on-unobservable-event:IC-2]] names its members by **bare slug**, without the date prefix:
`` `pre-edit-dirty-check-claims-this-session-did-not-write-its-own-rename` ``. I searched
for the full filename. The pattern and the corpus's citation form never overlapped, so the
zero was correct about the string I typed and silent about the question I asked.

**The control was real, and structurally could not catch this.** A positive control
establishes that the **instrument** works — `git grep` reads HEAD, matches, returns hits.
It says nothing about whether the **query** matches how the corpus actually writes the
thing being counted, because the control uses a *different* pattern that happens to be
well-formed. Both halves of the reasoning were sound and the pair still had a hole:

| what was verified | what it covers | what it misses |
|---|---|---|
| control returns 122 | the tool runs, the tree is readable, the method is sound | whether *my* pattern is the form the corpus uses |
| target returns 0 | that exact string is absent | that the same referent appears under another form |

So *"a suspicious zero needs a control"* is necessary and not sufficient. The missing
question is **what does a citation of this thing actually look like** — answered by reading
one known citation, never by adding a control.

**What caught it:** `doc(action="move")`'s `inbound_path_citations`, which **enumerates**
rather than matching a pattern I composed. The standing lesson: when a tool already answers
"who references this", prefer it over a grep — not because grep is unreliable, but because
the tool's pattern is derived from the corpus and mine is derived from my belief about the
corpus. This is [[ic-6-addressing-without-an-escape-hatch:IC-6]]'s shape from the query side: I addressed the file by one of its names
and the corpus indexes it under another.

**Cost if uncaught:** the rename would have orphaned [[ic-2-gate-keyed-on-unobservable-event:IC-2]]'s only pointer to this member,
leaving a cluster row naming a file that no longer exists — and `audit_doc_refs` rates an
unresolvable backticked path `high`, so it would have reddened CI for the *next* session,
reading as their breakage.

**Rests on:** the `move` response's `inbound_path_citations` field, which exists precisely
because path citations decay across moves. Nothing here generalises to corpora with no such
enumerator; there, reading one real citation first is the only available check.

**IT RECURRED THE SAME HOUR, AFTER THIS ENTRY WAS WRITTEN** — which is the more useful
datapoint, and the reason this is an addendum rather than a second entry. About to change
the dirty-check advisory's wording, I checked what pinned that text:

```
grep -n "did not write\|already has uncommitted" hooks/pre-edit-dirty-check.test.sh
  -> nothing
```

and proceeded. A SECOND suite, `tests/test-pre-edit-dirty-check.sh`, pinned the exact
phrase and went red. The pattern was right this time; the **directory** was wrong — I
searched the colocated test and never the `tests/` tree, on a repo whose runner globs both.

So the class has two axes and the first instance only showed one:

| axis | the query said | the corpus said |
|---|---|---|
| **form** ([[knowledge-log-context-injection-session-log:F-8]] above) | full filename | bare slug |
| **location** (this one) | `hooks/*.test.sh` | also `tests/test-*.sh` |

**And the stated mitigation did not cover this one.** *"Prefer a tool that enumerates"*
works when an enumerator exists; for "what pins this string" there is none. What actually
caught it was **running the whole suite** — `tests/run-all.sh`, whose globs are the
authoritative answer to "what tests exist" precisely because the runner derives them rather
than me. Generalised: when the question is *"what else depends on this?"* and no enumerator
answers it, **the build IS the enumerator** — run it before trusting a grep that says
nothing depends on anything.

That it recurred within the hour, to the session that had just written the entry, is
`CLAUDE.md` § *Observer Blindness* holding exactly as stated: *knowing the class prevented
none of the four*. Recorded as a denominator, not as a second catch.

**THIRD AXIS, same day: LINE WRAPPING.** Checking whether `CLAUDE.md` had absorbed [[knowledge-log-context-injection-session-log:F-7]]'s
claim, I grepped the phrase as the served copy renders it:

```
grep -c "indistinguishable from one that survived" CLAUDE.md   -> 0
```

and was one sentence from reporting that the corpus had not taken it. It had. The text sits
at `CLAUDE.md:215-216`, wrapped mid-phrase:

```
  pattern occurs exactly once (a mutation that never applied is indistinguishable from one that
  survived), and reverts before its process exits.
```

`grep` is line-oriented; the phrase is not. **Prose wraps at a column chosen for the line,
not for the reader's query**, so any multi-word search over a hard-wrapped document has a
per-query chance of straddling a break — invisible, arbitrary, and unrelated to whether the
fact is present.

The class now has three axes, and each was found by a different failure:

| axis | the query assumed | the corpus did |
|---|---|---|
| **form** | full filename | bare slug |
| **location** | one directory | two, in different trees |
| **wrapping** | the phrase is on one line | it spans two |

**What survives as the actual rule.** The first two both have the same repair — read one
real instance before trusting a zero. The third does not: reading an instance shows you the
rendered text, not the wrap points. Its repair is *make the pattern short enough that no
wrap can split it* — here `never applied` (2 words, 1 hit) and `mutation-probe` (1 token,
1 hit) both answered correctly while the 6-word phrase returned 0. **The shorter query is
the more reliable one**, which inverts the usual instinct that a more specific pattern is
a safer one.

**INDEPENDENTLY CORROBORATED, which is what takes the third axis from anecdote to class.**
`scripts/mutation-probe.sh` counts occurrences with Python's `str.count` rather than
`grep -F -c`, and says why at `:95-103`:

> `grep -c` counts matching LINES, so it is wrong … Given a single-line one it still counts
> lines, so a line holding the pattern twice counts once.

Same root, reached from the opposite direction. I hit it as **one phrase spanning two
lines**; that author hit it as **two occurrences on one line**. Neither case is about
patterns or corpora — both are `grep` being line-oriented while the thing being counted is
not, so the line is a unit the question never asked for.

That pairing is worth more than either instance alone. A single "my grep missed it" reads
as carelessness and invites *look harder*, which is the wrong instrument. Two independent
discoveries in one codebase on one day, in different contexts, by parties who never
compared notes, make it a property of the **tool** rather than of the reader — and the
repairs are correspondingly structural: shorten the pattern until no wrap can split it, or
stop using `grep` to count at all.

**Valid:** dated 2026-09-14

**Index row:** | F-8 | 2026-09-14 | med | tooling | mitigated | A positive control validates the instrument, never the query |

**Promoted from:** [[2026-09-14-a-positive-control-validates-the-instrument-never-the-query]]
