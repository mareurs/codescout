---
kind: entry
status: open
title: 'SRI-4: Escape hatches for IC-6 top offenders'
created: 2026-11-25
entry_kind: task
log:
- '2026-11-25 open created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-11-25
---

**Old id:** SRI-4
**Task:** Escape hatches for [[ic-6-addressing-without-an-escape-hatch:IC-6]] top offenders (link_scan escape, heading disambiguator errors)
**Status:** open
**Notes:** [[ic-6-addressing-without-an-escape-hatch:IC-6]], 27 instances / 5 subsystems

## SRI-4 — Escape hatches for IC-6 top offenders

**Why:** [[ic-6-addressing-without-an-escape-hatch:IC-6]] (addressing-without-an-escape-hatch) is the largest class (27 instances, 5 subsystems). Flagship: `link_scan` binds any `[A-Z]{1,3}-\d+` token, backticks included — an entry id cannot be *mentioned* without being cited, so the ledger cannot describe its own bugs (`docs/issues/archive/2026-08-31-an-entry-id-cannot-be-mentioned-without-citing-it.md`).

**Shape:** per the CLAUDE.md § Parsers Over a Namespace contract — every parser owes an escape and a disambiguator, answered *in the code*. Start with link_scan (inline escape syntax), then the identical-headings disambiguator gap (`occurrence` exists — verify the refusal sites actually prescribe it).

**Acceptance:** a token can be written literally near link_scan without minting an edge; each fixed refusal site names its escape in the error text.
