---
kind: entry
status: done
title: 'SRI-1: Catalog append-only audit trail (WAL of mutations)'
closed: 2026-11-25
created: 2026-11-25
entry_kind: task
log:
- '2026-11-25 done created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-11-25
---

**Old id:** SRI-1
**Task:** Catalog append-only audit trail (mutation WAL, in-transaction)
**Status:** done
**Notes:** landed 2026-09-01: 9 commits merged to experiments at 10972335 (patch-id e2076003a9cd); phase 2 = [[codex-pilot-checks-2026-10-13:T-7]]

## SRI-1 — Catalog append-only audit trail (WAL of mutations)

**Why:** The catalog's most valuable failure (`sdd-ledger-and-catalog-rows-vanished`, zombie, high severity) is root-cause-undeterminable *by construction* — no record of which process wrote/deleted what, when. Same gap is [[observer-blindness:OB-4]]'s "which instrument actually ran". Highest-leverage change in the review: converts the entire silent-loss class from undeterminable to forensic.

**Shape:** a small append-only mutation log inside the catalog (who: pid/session/verb; when; what: table, row id, op, before-hash or delta). Written in the same transaction as the mutation so it cannot lie by omission. Needs a retention story and a query surface (doctor and/or a `librarian` action).

**Acceptance:** every catalog mutation path emits exactly one audit row in-transaction; a deliberate out-of-band deletion is reconstructible from the log alone; a test proves a mutation cannot commit without its audit row (guard must be shown able to fire — demand a deliberate break).

**Design settled 2026-09-01** (brainstorming, three decisions + phasing): capture via SQLite **triggers** so any writer — including raw `sqlite3` shells and foreign processes — is recorded and a mutation cannot commit without its audit row; payload = full OLD image on delete, changed-fields diff on update, id-only on insert; retention = keep forever, manual dry-run-by-default prune. Identity via per-connection `TEMP TABLE audit_ctx` seeded from `SessionKey::resolve`; out-of-band writers record as `'unknown'` — itself the forensic answer. Triggers reinstalled on every `Catalog::open` after migrations (table-copy migrations drop triggers; same-open reinstall closes the self-heal window). New surfaces: `librarian(action="audit_log")` + a doctor `audit` block. Full design: `docs/superpowers/specs/2026-09-01-catalog-audit-trail-design.md`. Git sharing of the trail is deliberately split out as [[2026-11-25-sri-7-committed-audit-shards-phase-2-of-sri-1:SRI-7]].
