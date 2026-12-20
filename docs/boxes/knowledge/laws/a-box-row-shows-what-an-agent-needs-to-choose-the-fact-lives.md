---
kind: entry
status: in-force
title: A box row shows what an agent needs to choose; the fact lives in a field, not in prose
created: 2026-11-26
entry_kind: law
log:
- '2026-11-26 new created codescout:f28fefc6-99c0-4659-8dd2-25250cd05f33'
- '2026-12-20 new -> in-force codescout:986e20a8-71f3-4d22-b814-26b1e187157d'
revisit_by: 2027-03-20
status_since: 2026-12-20
---

**Law.** A box row must carry what an agent needs to choose an entry. A fact that decides the choice lives in a field (`status`, `last_observed`, a tag), not in the body prose. The hot view and `list` show fields. They do not show prose.

**Measured case.** Session `8fe4d13e`: 4 of 7 subagents worked bugs that needed no change, about 830 K tokens. The facts "not reproduced" and "fix committed" sat in the body of entries that the rows showed as plain `open`.

**Rule.**
- Not reproduced: set `status zombie` and `last_observed` with `codescout box <box> edit <entry> '{"status":"zombie","fields":{"last_observed":"<date>"}}'`.
- A fix is committed: run `codescout box <box> provenance <entry> <sha>`, which sets `landed`.
- Rank and sink in the readme (`rank: [severity]`, `sink: [zombie]`, `hints`) put `landed` and `zombie` where the reader sees them.

**Check.** You know a bug from memory or a summary: run `codescout box <box> show <key>` first, and read its status and `last_observed`, before you act on it.
