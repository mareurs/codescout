---
kind: entry
status: done
title: 'bare_token_triage.py and bare_token_sample.py: triage and sample the bare-id rewrites of cutover export commits'
closed: 2026-12-17
created: 2026-12-06
entry_kind: script
log:
- '2026-12-06 open created codescout:3b34d05e-1eab-45a3-8e7b-ff91ac1b4237'
- '2026-12-17 open -> done codescout:28c74d07-82b2-4a16-82e4-2beddb82a7ad'
status_since: 2026-12-17
---

**What it does:** `bare_token_triage.py` reads each repository's export commit (`git show -U0`), finds every `[[ledger:ID]]` that replaced a bare `ID`, resolves the ledger file through `.codescout/derived.db`, and classes each row: `self` (the citing file is the ledger), `named` (before the export the citing file held `[[ledger`, the ledger path or its file name), `suspect` (neither). It writes `bare_token_triage.json` beside itself. `bare_token_sample.py [repo-regex]` prints a stratified sample of `suspect` rows (one per repository-and-ledger group, two for groups of 10 or more) with the context and the ledger entry's heading line.

**Where:** attached to this entry (`files/<entry-key>/`). The `EXPORTS` table holds the O2 run's 15 export commits; edit it for another run. A later step in the run added `backlinked` (the ledger names the citing file) inline; it is not in the attached file.

**Measured precision:** `named` and `backlinked` held few errors in the samples; `suspect` held most of them (eduplanner-ui 71 of 79, backend-kotlin 198 of 545). A definition-shaped-line detector tried on top had low precision and was not used to repair.

## Closed

Swept 2026-12-17. One-shot scripts for the O2 run; they exist next to the entry. The EXPORTS table holds the 15 commits of that run and must be edited for another run.
