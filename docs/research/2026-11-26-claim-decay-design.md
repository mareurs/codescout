---
id: '7d813ce54cb9f1c5'
kind: research
status: reference
title: Claim decay — the class, the inclusion test and the questions
tags:
- decay
- drift
- doctor-candidates
---

The reasoning behind the box `claim-decay`. It was the prose of the tracker `claim-decay`, whose entries moved into the box on 2026-11-26. The box readme holds the short rules; this note holds the longer argument for them: why the ledger exists beside its neighbours, the inclusion test with its three states, and the questions the ledger is built to answer. The entries are `DC-N` entries of the box: `codescout box claim-decay`.

# Claim Decay — durable claims with no scheduled repair

**The class:** a durable written claim that is (or becomes) false, where **no process
event is scheduled that would ever repair it**. The defect is not the wrong text — it is
the *absent repair trigger*. A claim nobody is required to re-check survives until a
reader happens to follow it.

This ledger is **evidence, not narrative.** Each `DC-N` is a structured row plus a short
section citing where the story is told in full. It exists to be *queried*: the point is to
find which decay kinds recur on which surfaces with no instrument watching, and to promote
the recurring ones into automated checks — `librarian(action="doctor")`,
`audit_doc_refs`, `link_scan`, or a test.

## Why this ledger and not an existing one

| Neighbour | Covers | Why this is different |
|---|---|---|
| `F-N` / `W-N` session logs | Per-work-stream friction + wins, narrated | DC is cross-stream and structured; a DC row **points at** the F-N that narrates it |
| `R-N` reconnaissance-patterns | Meta about the recon *skill* | DC is about the corpus, not the skill |
| `U-N` codescout-usage-frictions | Friction *using* codescout tools | DC is about claims decaying in artifacts |
| `T-N` tool-usage-patterns | Tool-*selection* quality | Unrelated axis |
| Statements spec + `**Valid:**` | Declared validity on **tracker entries** | DC covers claims *anywhere* — code comments, guides, CI config, memories — and records **why nothing repaired it**. It is the evidence base that would justify extending Statements coverage past tracker entries |

### The inclusion test

**Is the claim's truth coupled to a substrate that can change after the claim is written,
with no event scheduled to re-check it?** That is the whole test.

Whether the claim was *true at write time* is **not** the discriminator, and using it as
one is a mistake this ledger made on its own first day. `DC-1` was true and decayed;
`DC-2` was false and would have *become* true had the archive completed. Both are hostage
to an unwatched substrate, which is the thing being tracked.

Three states, two of them in scope. (Distinction contributed by peer session
`codescout-77` on 2026-08-26, after it cost a real misclassification.)

| State | What it is | Example | Goes to |
|---|---|---|---|
| **`decayed`** | True when written; substrate moved; nothing re-checks | `DC-1` (10.4 KB → 33.4 KB), `DC-3` (prefix count) | **DC** |
| **`anticipated`** | False when written, but truth is hostage to an event that could still fire, and nothing re-checks either way | `DC-2` / `bug-fix-session-log:F-69` (prospective `archive/` path) | **DC** |
| **`never-true`** | False when written, and **no** substrate change could ever have made it true | a citation added 16 days *after* its target was deleted; a path that never existed at any commit; a conclusion its own predicate could not support | **`F-N` / `W-N`** — authoring error, not decay |

**Name these states, never number them.** This table was referred to once as *“states one
and two”* in a cross-session message, against a peer's prose that ordered the same three
differently — which inverted `anticipated` and `never-true`, the exact pair the test exists
to separate. The ledger's row order is not a shared referent between two readers; the names
are. The inversion was caught in the message and never reached this file.

**`never-true` impersonates `decayed`**, which is the trap: it reads as
correct-then-invalidated from the prose and separates only on history.

**The probe below is mandatory, not advisory.** *“Was this true when written”* presents as
a fact about prose and is only ever a fact about history. On this ledger's first day every
unaided attempt at it went wrong somewhere: `codescout-77` expected the kotlin-lsp citation
to be `decayed` and found `never-true` only by running `--diff-filter`; `CLAUDE.md`
describes that same file as *“pruned as a dupe”*, which reads as `decayed` and is not; and
this ledger shipped with two incompatible criteria and did not notice for a commit. Run the
probe before classifying — including on your own claims, and especially when the prose
sounds settled.

```
git log --all --diff-filter=AD --name-status -- <target-path>   # the target's lifecycle
git log -S '<text of the citing line>' -- <citing-file>          # when the citation landed
```

If the citing line **postdates** the target's deletion, it was wrong when written — `F-N`.
Measured 2026-08-26: across 6 dead `docs/issues/archive/` citations, `codescout-77` found
three real ones and **none was DC** — two authoring errors (one citing a file deleted 16
days earlier, one citing a file that has never existed at any path) and one `DC-2`-shaped.

> ⚠️ **That zero is not evidence the DC class is small.** It describes the *dead*
> population only, and a citation that decayed and was then repaired never shows up as
> dead at all. The honest reading is *“among dead archive-citations in this sample, none
> was correct-when-written”* — survivorship, not prevalence. (`codescout-77` stated the
> scope alongside the finding; it is recorded here so a later reader cannot mistake the
> one for the other.)

Also out of scope: a plain typo; any claim where a trigger **did** fire and someone ignored
it (a process friction, `F-N`, not an absent trigger); and a statement that is **true but
incomplete** — one that licenses a false inference without ever becoming false itself.

That last one is the subtlest boundary and it has a worked example. `CLAUDE.md` says the
kotlin-lsp bug file *“was pruned as a dupe in `c6184884`”*. Probed 2026-08-26
(`--diff-filter=AD`, both paths): `c6184884` (2026-04-30) did delete
`docs/issues/2026-03-24-kotlin-lsp-concurrent-instances.md`, so the sentence is accurate
and **cannot decay** — it is a fact about history. What it omits is the second copy:
`cbf7456d` added `docs/issues/archive/…` on 2026-04-21, and `771d9516` deleted it
separately on 2026-05-02. One sentence, one commit named, two paths and two deletions in
fact — which leaves a reader to infer the archive path was live until the prune, and that
inference is what reads as `decayed`.

Nothing there is hostage to a changing substrate, so it is not DC however much the
misreading it produces looks like one. It belongs in `F-N` (filed by `codescout-77` as
`bug-fix-session-log:F-70`). Keeping this boundary sharp matters: scope is the thing this
ledger has already gotten wrong twice, and *“true, and misleading”* is the case most likely
to be argued into it.

## The questions this ledger is built to answer

Every field exists to serve one of these. If a proposed field serves none, leave it out.

1. **Which `decay_kind` recurs most with no shipped check?** → what to automate next.
2. **Which `surface` leaks most?** → where instrumentation is missing, not where authors are careless.
3. **How many were `automatable: yes` but still found by a human?** → the coverage gap, in one number.
4. **What is the `repair_trigger` distribution?** → distinguishes "no gate exists" from
   "a gate exists and is capped below failing", which need opposite fixes.
5. **How were they `found_by`?** → if `recon-scout` dominates, detection depends on a
   skill someone has to remember to invoke.

Each field is a `**Field:** value` line in the entry, so a query is a text search of the box that names the value: `codescout box claim-decay find "measured-value-drift"`.
