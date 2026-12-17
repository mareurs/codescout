---
kind: entry
status: done
title: 'SRI-4: Escape hatches for IC-6 top offenders'
closed: 2026-12-17
created: 2026-11-25
entry_kind: task
log:
- '2026-11-25 open created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
- '2026-12-17 open -> done codescout:28c74d07-82b2-4a16-82e4-2beddb82a7ad'
status_since: 2026-12-17
---

**Old id:** SRI-4
**Task:** Escape hatches for [[ic-6-addressing-without-an-escape-hatch:IC-6]] top offenders (link_scan escape, heading disambiguator errors)
**Status:** open
**Notes:** [[ic-6-addressing-without-an-escape-hatch:IC-6]], 27 instances / 5 subsystems

## SRI-4 — Escape hatches for IC-6 top offenders

**Why:** [[ic-6-addressing-without-an-escape-hatch:IC-6]] (addressing-without-an-escape-hatch) is the largest class (27 instances, 5 subsystems). Flagship: `link_scan` binds any `[A-Z]{1,3}-\d+` token, backticks included — an entry id cannot be *mentioned* without being cited, so the ledger cannot describe its own bugs (`docs/issues/archive/2026-08-31-an-entry-id-cannot-be-mentioned-without-citing-it.md`).

**Shape:** per the CLAUDE.md § Parsers Over a Namespace contract — every parser owes an escape and a disambiguator, answered *in the code*. Start with link_scan (inline escape syntax), then the identical-headings disambiguator gap (`occurrence` exists — verify the refusal sites actually prescribe it).

**Acceptance:** a token can be written literally near link_scan without minting an edge; each fixed refusal site names its escape in the error text.

## Closed

Swept 2026-12-17. The derived grammar skips inline code and fences (src/librarian/identity/grammar.rs:183, test code_frontmatter_headings_and_labels_are_never_citations). The manual says code is literal (docs/manual/src/concepts/link-scan.md:41). The flagship bug is fixed (closed 2026-10-06). The ambiguous-heading refusal names occurrence=N (src/markdown/headings.rs:265).
