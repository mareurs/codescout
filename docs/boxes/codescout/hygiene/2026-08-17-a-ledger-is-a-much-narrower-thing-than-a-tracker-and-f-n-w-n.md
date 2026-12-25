---
kind: entry
status: done
title: A ledger is a much narrower thing than a tracker, and F-N/W-N cannot be declared at all as currently namespaced
closed: 2026-12-25
created: 2026-08-17
entry_kind: meta
log:
- '2026-12-25 open -> done codescout:f89fb351-d513-4860-a36f-08913d1233cd'
status_since: 2026-12-25
---

## HY-10 — A ledger is a much narrower thing than a tracker, and F-N/W-N cannot be declared at all as currently namespaced

**Type:** finding + blocker · **Observed:** 2026-08-17, wiring server-side id allocation to the ledgers.

**What now exists.** `append_entry` serves prose ledgers (`50d7453e`, `fddb7408`):
omit `entry_collection` and the server reserves the next id under an `IMMEDIATE`
transaction, deriving the maximum from the body's own headings and index rows. Four
ledgers allocate this way today — R-N, U-N, H-N, and HY-N. This entry's own id was
the first that HY-N issued.

**The ratio that matters, and why "declare every tracker" is the wrong instinct.**
`artifact(find, kind="tracker", augmented=false)` returns **27** rows under
`docs/trackers/`. Exactly **three** were ledgers. The rest are design docs, research
notes, and finished session logs — prose files with no id namespace at all.
Declaring them would guard files nobody appends entries to, route every typo fix
through `artifact(update)`, and buy nothing. **Ledger is narrower than tracker, and
here the ratio is 3:27.** Any sweep or detector that reasons over "trackers" while
meaning "ledgers" will be wrong by an order of magnitude — worth pinning before D11
or D12 is written against the wider set.

**The blocker: F-N and W-N cannot be declared as they are namespaced.**
`docs/TAXONOMY.md` scopes them per work stream — "per-work-stream friction
observation" — so every session log owns its own `F-1..F-N` counter, and there are
at least **eight** live session logs. Declaring them individually would create eight
artifacts each defining `F-1`. The resolver's rule for a token with several definers
is: prefer the sole *active* one, otherwise report **Ambiguous**. Eight active
definers means every bare `F-N` citation resolves to nothing usable.

That is not a projection. `link_scan` currently reports **418 ambiguous**
citations, and the first one sampled is `W-13`, defined in two artifacts —
[[bug-fix-session-log]] and `fbe98d949fe0f026` (release-promotion
session log). D10's own distill-then-archive note already says per-file `F-1`/`W-1`
numbering "pollutes citation resolution". Declaring more of them would
industrialise the pollution rather than fix it.

**Three ways out, none free — this needs a human call:**

1. **One shared F/W namespace** allocated centrally across all session logs.
   Citations resolve. Cost: an id no longer says which work stream produced it, and
   existing per-file citations become wrong.
2. **A prefix per work stream** (`BF-1` for bug-fix, `RP-1` for release-promotion).
   Citations resolve *and* stay attributable. Cost: a new prefix per stream, which
   TAXONOMY explicitly resists — "ask whether it really earns a slot".
3. **Leave F/W undeclared.** They keep hand-allocating and stay ambiguous, but
   nothing degrades further. A legitimate choice for a namespace whose entries are
   mostly consumed inside one work stream and then distilled away by D10.

**Implication for the proposed D12.** Report `dangling` and `ambiguous` separately
and treat them differently. A dangling token is usually a missing heading, fixable
per entry. An ambiguous one is usually a **namespace design defect**, not fixable
per entry — a per-finding fix attempt would thrash, and batch-gating the two classes
together would be the wrong shape.

**A caveat that changes where the declaration should live.** These four declarations
sit in the **augmentation row**, and the catalog is machine-local and git-ignored. So
a fresh clone has no declarations at all: `append_entry` there answers "no
augmentation" for every ledger, and the allocation high-water marks vanish with the
DB. The *reservations* are recoverable — `body_claimed_indices` re-derives the maximum
from the committed body, which is exactly why the allocator reads the body — but the
**declaration is not**. That is a direct argument for putting `entry_prefix` in
**frontmatter**, which is committed, rather than in the augmentation: a ledger's
identity should travel with the repo, not with one profile's SQLite file. Same defect
family as [[codescout-hygiene:HY-8]]/BL-29, where 54 of 68 rows existed nowhere but one DB on one of three
profiles.

**Promote-when: FIRED 2026-08-17 — decision taken, and it is a fourth option this
entry did not list: keep per-log numbering and QUALIFY THE CITATION.** `link_scan`
now resolves `<file-stem>:F-33` to that log's entry. Consequences, all of which the
three listed options traded away:

- **No renumbering**, so no existing citation becomes *wrong*. Bare ones stay exactly
  as ambiguous as they are today until rewritten — a degradation, never a breakage.
  Both of the renumbering options would have silently repointed live citations.
- **Attribution survives**, because the qualifier names the work stream. That was the
  cost of the shared-namespace option.
- **F/W stay undeclared as ledgers**, which is now a coherent end state rather than a
  deferral: per-log counters are citable, so there is nothing to unify.

The qualifier is the **file stem**, deliberately not `artifact.slug`. Slugs are
lazily minted from `slugify(title)` with `-2` dedup, so `"Session Log — Bug-Fix Work
Stream"` becomes `session-log-bug-fix-work-stream` — unguessable from the filename,
and absent entirely until something calls `ensure_slug`. A citation form nobody can
predict is not a citation form.

**What decided it was measuring who cites F/W**, which this entry had not done. Of 50
sampled ambiguous citations the citers were `reconnaissance-patterns` (27),
`tracker-hygiene-log` (13), `codescout-usage-frictions` (5),
`windows-platform-support` (3), `codescout-usage-hookify` (2) — **every one a durable
ledger, not a single session log.** So option 3 ("leave it, nothing degrades") was
weaker than written here: the loss is the permanent record's links to its own
evidence, and R-N is the biggest victim. Sample of 50 of ~400, not a census.

**Still owed:** the ~400 bare citations resolve only once rewritten to the qualified
form. That is a sweep, not a migration, precisely because nothing breaks in the
meantime. One useful property for the sweep: a qualified citation whose stem resolves
but whose entry does not exist now reports as **dangling**, not ambiguous — so a
rewrite that got the stem right and the number wrong announces itself.

**Kin:** [[codescout-hygiene:HY-9]] (D12, and the ambiguous half of the same scan), [[reconnaissance-patterns:R-98]] (the allocation
race), [[reconnaissance-patterns:R-100]], [[capability-proposals:CAP-5]].

## Closed

the decision was taken on 2026-08-17: the citation is qualified by the file stem
