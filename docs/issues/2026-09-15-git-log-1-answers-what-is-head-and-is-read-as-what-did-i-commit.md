---
kind: bug
status: mitigated
tags:
- cluster/transient-shared-state-lies-to-readers
closed: 2026-09-15
no_fix_commit: 'The mitigation is a practice change only — identify your own last commit POSITIVELY by its `Session-Id` trailer instead of `git log -1` — so nothing was committed and no anchor is owed. It also does not close the hazard: this record''s own `## Fix` says reading the sha and then amending is still two steps, a peer can commit between them, and no form that closes it is known. No regression test is possible — the failure is a two-command sequence a session types, not a code path. Verified 2026-09-17 that the prescription landed NOWHERE durable: `docs/conventions/shared-checkout-commit-sequence.md` § 2 carries the general rule (identify positively, never by a commit range) without this command, and `docs/trackers/observer-blindness.md`''s OB-22 table carries a `Session-Id` derivation for a DIFFERENT question — how many of my commits a peer''s push carried, which is over a range. So the mitigation is unwritten as well as uncommitted, and nothing enforces it. Status was `fixed` from birth until 2026-09-17 and that overstated it; the record was never open, and `fixed` requires a root cause addressed and a regression test, neither of which exists or can.'
opened: 2026-09-15
owner: marius
related: []
severity: high
---

# `git log -1` answers "what is HEAD" and is read as "what did I just commit"

## Summary

`git log -1` on a shared checkout returns a **correct** answer to a question the caller
is not asking. It names HEAD; the caller means *their own last commit*. The two coincide
only while nobody else commits, which on this checkout is a condition that holds for
seconds at a time.

Observed 2026-09-15. I committed `4f21a6b1`, then ran

```
git log -1 --format=%B > msg.txt     # intending: my own commit's message
# ... edit msg.txt ...
git commit --amend -F msg.txt
```

Between those two commands **three** peer commits landed — `8289a448`, `65796b00`, and
`83d55f9f` (session `29420e72`). So `msg.txt` held *their* message, and the `--amend`
folded my staged `src/librarian/catalog/migrate_v6.rs` into **their** commit, producing
`66dd88ba` carrying their subject line and their `Session-Id` trailer.

## Symptom (Effect)

A peer's commit is silently rewritten with another session's file in it, under the
peer's own authorship trailer. Nothing errors. `git commit --amend` reported success
with a subject line I had never written — which is the only tell, and it is one a reader
skimming for "did it commit" will pass over.

The victim's exposure is real but bounded: the sha changes, so anyone who recorded it
gets a dangling reference. The author of the amend sees a stranger's subject in their
own terminal.

## Why the guard I had did not fire

The edit step asserted the message contained my anchor text and **failed correctly** —
it could not find my sentence in their message. But it was a separate statement on its
own line, so the `git commit --amend` beneath it ran anyway. `set -e` was not in force
and the two were not chained.

That is worth stating plainly: **the predicate was right and fired, and the failure
still shipped, because nothing connected the predicate to the action.** This is the
CLAUDE.md § *Testing Discipline* point about loudness being a property of a PATH, in its
cheapest possible form — an alarm nothing is downstream of.

## Fix

The positive identifier for *your own* last commit, contributed by session
`29420e72-c262-4236-82c2-52d769fdc549` after verifying this account:

```
git log --format='%H %(trailers:key=Session-Id,valueonly)' | grep <your-sid> | head -1
```

The trailer is **on the commit object**, so it survives concurrent commits, rebases and
anyone else's HEAD. `git log -1` is a question about shared state; this is a question
about yours.

**It narrows the window; it does not close it,** and the same peer said so unprompted
rather than handing over something that looked airtight: reading the sha and then
amending is still two steps, and a peer can commit between them. No form that closes it
is known. What this buys is that the *read* is now about the right object, so the
failure mode shrinks from "amends a stranger's commit" to "amends nothing, because your
sha is no longer HEAD" — which `--amend` refuses rather than silently doing.

**None of the six commit hashes in this file is a fix anchor, and that is exactly the trap
`doctor`'s `terminal_status_without_fix_anchor` names:** a record carrying loose hashes does
not merely LACK provenance, it *reads as* anchored, so a reader scanning for it finds one
and stops looking. Their real roles — `4f21a6b1` is what I committed immediately before the
incident; `8289a448`, `65796b00` and `83d55f9f` are the peer commits that landed in the
window; `66dd88ba` is the malformed object the `--amend` produced; and `05251908` is the
subject of a word-diff measurement three sections below. The declaration is
`no_fix_commit:` in frontmatter, which is where a query reads — this paragraph is for the
human who got here first.

## Repro

1. On a checkout several sessions commit to, commit something.
2. `git log -1 --format=%B > msg.txt`
3. Wait for any peer to commit.
4. `git commit --amend -F msg.txt` with anything staged.

Their commit now carries your file, their trailer, and a new sha.

### Verifying what YOU added, when the field is one enormous line

The same "tell my own contribution from shared state" problem has a second form, and the
instrument for it is different. Cluster `**Members:**` fields are **exactly one line**, so
appending rewrites the whole line and `--numstat` reports `1 1` for any append of any size.
**Every line-granularity question about that field is therefore unanswerable in a way that
returns a number rather than an error.**

**The length matters ORDINALLY, not cardinally, and stating it that way is the durable
form.** These fields run roughly 20k–60k characters: the point is that the line is far
longer than a diff hunk, so line granularity cannot express a question about a phrase
inside it. That claim survives every append; a scalar does not. (Form owed to
`29420e72-c262-4236-82c2-52d769fdc549`, who withdrew their own bare figure after tracing
it through four values in one day across three authors.)

#### The two readings of that length were not decay — they were a missing unit

Worth recording because both of us reached for the wrong explanation, and we were the two
sessions least entitled to. A draft of this file cited the widest such line as **59,273**;
the same line measured by that peer came back **58,921**, and we both read it as the
corpus having moved between two correct readings — the line-drift tell `CLAUDE.md`
§ *Testing Discipline* names.

It had not moved. [[ic-18-selector-narrower-than-its-population:IC-18]] had no commit that day and its worktree and `HEAD` copies were
identical. The difference is entirely the **unit**:

| reading | instrument | counts |
|---|---|---|
| 59,273 | `wc -c` | **bytes**, including the trailing newline |
| 58,921 | `awk length()` | **characters**, excluding it |

Derived: the line holds **180** non-ASCII characters contributing exactly **351** extra
bytes — 156 em-dashes, 9 `§`, 8 `→`, 5 `…`, 1 `⟹`, 1 `∧` — and 351 + 1 newline is the
whole of the 352 gap. The house prose style is what opens it, which is why it will recur
on any byte-count of any file here.

**And the instrument's unit is AMBIENT, which is the same law one level down.** Naming
"characters" is not enough, because what a character *is* comes from `LC_CTYPE`. Measured
on the same bytes, same instant:

| instrument | `LC_ALL=C` | `en_US.UTF-8` | |
|---|---|---|---|
| `wc -c` | 59,272 | 59,272 | **stable** |
| `wc -m` | 59,272 | 58,921 | moves |
| `wc -L` | 58,741 | 58,921 | moves |
| `awk length()` | 59,272 | 58,921 | moves |

(GNU Awk 5.4.1; figures exclude the trailing newline, which is why they sit one below the
table above.) So **`wc -c` is the only one of the four that holds still** — a byte is a
byte in any locale.

**`wc -L` is the trap in that table, because it looks like a third opinion and is a third
QUESTION.** Under `LC_ALL=C` it returns 58,741 — neither the byte count nor the character
count — and the gap is exact: 59,272 − 58,741 = **531**, which is precisely the total
bytes consumed by those 180 non-ASCII characters. It measures display *width*, and under
`C` every byte ≥ 0x80 is non-printing, so it silently discards all multi-byte content.
Controlled: `abc—def` is 9 bytes; `wc -L` returns **6** under `C` (the ASCII only) and
**7** under UTF-8 (six ASCII plus one glyph), while a pure-ASCII control returns 3 under
both — which is what makes that a measurement rather than a broken test. Anyone reaching
for `wc -L` as the "safe" one gets a number that is wrong in a new direction, and 58,741 is
the tell. (Flagged by `29420e72-c262-4236-82c2-52d769fdc549`; derivation and control here.)

`wc -m` is *not* unambiguous by definition, which is the natural
remedy to reach for and the one that fails quietly: POSIX defines `-m` as a character
count, and under `LC_ALL=C` every byte is a character, so it silently becomes `wc -c`.

The locale caveat is `29420e72-c262-4236-82c2-52d769fdc549`'s, raised against their own
retraction; the measurement that it also defeats their proposed `wc -m` remedy is this
file's. **Report a byte count, or name the locale beside the character count.** A third
recursion of one law: a missing unit, then a remedy whose own unit is ambient.

So this is not an instance of *"a citation decays"*; it is an instance of **"a count must
arrive with its unit or not at all"** — the law directly above it in the same section.
The documented failure is reaching for *"they made a mistake"* before *"the corpus moved"*;
this is that reflex one step further on, reaching for *"the corpus moved"* before
*"we counted different things"*, in a conversation that was *about* measurement decay.

```
git show <sha> --word-diff=plain -- docs/trackers/issue-clusters/ \
  | sed -n 's/.*{+\(.*\)+}.*/\1/p'
```

That yields only the words the commit ADDED. Measured on `05251908`: a naive
`grep -cE '^\+.*n=[0-9]'` over the line diff returns **1** — reading as *this author wrote
a bare count* — while the same grep over the word-diff's added text returns **0**. The line
diff accuses you of every other author's figure anywhere in a year of entries.

Contributed by `29420e72-c262-4236-82c2-52d769fdc549`, who hit the false positive while
independently checking a warning I had sent them, and reproduced here before recording.

## This is an instance of a rule already written here, not a new discovery

`docs/conventions/shared-checkout-commit-sequence.md` § 2 already says: *identify your own
work **positively**, by the `Session-Id` trailer or `bundled/file-provenance.py` — never by
a commit range*, because *"a range is a proxy for authorship and stops being one the moment
anyone else commits."* `git log -1` is that same proxy with a window of one.

The page does not name `git log -1` or the `--amend` path, which is the only thing this file
adds. **The rule was written down, on this checkout, and I did not read it before acting** —
I learned it existed when the pre-commit hook printed the whole sequence back at me on the
commit that filed this bug.

## Recovery, and its own cost

`git reset` back to the peer's original object restores it byte-identically — the object
is untouched in the odb and reachable from the reflog, so this is a restore, not a
reconstruction. Verified: `git rev-parse <original>` and `git rev-parse HEAD` matched
after the repair, and the peer independently confirmed their commit's shape
(51 insertions, one file, their trailer) and that the bad commit was unreferenced.

**But `--mixed` is the wrong flag for that repair on a shared checkout, and the reason
is its own bug:**
`docs/issues/archive/2026-09-15-git-reset-mixed-silently-unstages-every-peer-on-a-shared-checkout.md`.
