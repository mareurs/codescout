---
kind: entry
status: done-archived
title: 'BL-43: complete BL-41''s coverage: an undeclared, undefined ledger is still invisible'
closed: 2026-11-26
created: 2026-11-26
entry_kind: task
log:
- '2026-11-26 done-archived created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-11-26
---

**Old id:** BL-43
**Task:** Complete [[2026-11-26-bl-41-link-scan-s-dangling-count-is-prefix-gated-so-a-whole:BL-41]]'s coverage: a ledger that declares no `entry_prefix` AND defines nothing is still invisible to the dangling gate — declare `entry_prefix` on the ledgers that define nothing
**Status:** done-archived
**Phase:** 1
**Bug:** [[2026-08-18-link-scan-dangling-count-is-prefix-gated-so-a-whole-namespace-reads-as-healthy]]
**Next:** CLOSED — bug [[2026-08-18-link-scan-dangling-count-is-prefix-gated-so-a-whole-namespace-reads-as-healthy]] is `fixed` and archived (2026-08-18-link-scan-dangling-count-is-prefix-gated...). Row said `dropped`, which read as abandoned; the work shipped.
**Status note:** **done-archived** 2026-09-13 — bug is `fixed` + archived. `dropped` read as abandoned; the work shipped

### BL-43 — complete BL-41's coverage: an undeclared, undefined ledger is still invisible
**dropped from this queue 2026-08-18 — handed off, not withdrawn.** Both remaining targets are other repos (stefanini `CR`×8, researcher `T`×2).

**Codescout's half is already done.** `entry_prefix` is declared on all four ledgers backfilled in `c7bdfd22`, and every one of the nine prefixes declared in this repo now has at least one defining heading. Nothing here is affected.

**The finding stands** and lives in the [[2026-11-26-bl-41-link-scan-s-dangling-count-is-prefix-gated-so-a-whole:BL-41]] bug file: a ledger that declares no `entry_prefix` AND defines nothing is still invisible to the dangling gate, so [[2026-11-26-bl-41-link-scan-s-dangling-count-is-prefix-gated-so-a-whole:BL-41]]'s retrospective coverage is incomplete by construction — measured, not predicted. Its prospective value is unaffected: the next ledger created here with `entry_prefix` and row-only entries dangles loudly.
#### Measurement (2026-08-18) — recorded while BL-43 was still open

**open** — measured 2026-08-18, and it is the honest counterpart to [[2026-11-26-bl-41-link-scan-s-dangling-count-is-prefix-gated-so-a-whole:BL-41]]'s result. [[2026-11-26-bl-41-link-scan-s-dangling-count-is-prefix-gated-so-a-whole:BL-41]]'s marginal effect on the current corpus is **zero**: all nine declared prefixes (`GF`, `CAP`, `U`, `H`, `FND`, `T`, `R`, `SD`, `HY`) now have at least one defining heading, and `SD`/`GF`/`FND`/`T` got their declaration and their headings in the *same* commit (`c7bdfd22`), so the widened gate never had a case to fire on.

The surviving hole is concrete rather than hypothetical: `stefanini/…/june-fixes-review-followups.md` holds 8 `CR` entries, defines none of them, and declares no `entry_prefix` — so a wholly-broken namespace is **still** invisible, which is the exact defect [[2026-11-26-bl-41-link-scan-s-dangling-count-is-prefix-gated-so-a-whole:BL-41]] reports, surviving its own fix. The bug file predicted this limit ("improves coverage without completing it"); it is now instantiated.

Remedy is one frontmatter line per ledger. Both targets are outside the working dirs of the session that shipped [[2026-11-26-bl-41-link-scan-s-dangling-count-is-prefix-gated-so-a-whole:BL-41]], so it needs the owner's go-ahead — and it shares its two files with [[2026-11-26-bl-39-the-two-sanctioned-entry-formats-are-not-equivalent:BL-39]] step 4's remainder, so doing them together makes one citation sweep instead of two.
