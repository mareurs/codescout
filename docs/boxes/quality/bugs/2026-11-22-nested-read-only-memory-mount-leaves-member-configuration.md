---
kind: entry
status: open
title: Nested read-only memory mount leaves member configuration parent unwritable for the native importer
created: 2026-11-22
entry_kind: bug
log:
- '2026-11-22 open created codescout:5443bcbc-7b96-44df-a06c-1956269648bb'
severity: low
status_since: 2026-11-22
---

## Symptom (Effect)

External memory-cache setup imports all eight root topics with exit0/upserted8/skipped0, then nu-cli exits1 with Permission denied. A separate same-profile diagnostic measures uid1000, parent /testbed/crates/nu-cli/.codescout uid0/mode0755, nested memories uid1000, and an attempted write into the parent denied. The read-only facts themselves are not changed. No LLM/provider/credential calls.

## Reproduction

`/tmp/external-memory-cache-01a15ca9-20261105.py` with Nushell. Evidence BASE=/home/marius/.cache/codescout-resident/codescout/external-memory-cache-20261105/nushell__nushell-18863: incomplete.json, projects/nu-cli/{launch.json,stderr.log,result.json}, and parent-permission-diagnostic{,-launch}.json. Diagnostic script /tmp/diagnose-memory-parent-01a15ca9-20261105.py. Exact diagnostic container removed and independently absent.

## Root cause

The setup binds only the logical memory directory to <member>/.codescout/memories, read-only. Its absent .codescout parent is created by Docker, with root ownership, while Codescout runs as1000:1000 and needs to initialize metadata beside memories. A readable child does not imply a writable parent.

## Containment

Keep immutable authored facts separately and mount them read-only. Supply an isolated user-owned writable parent configuration directory for each member. Reuse the already successful root memory cache and resume only failed/missing member imports; do not repeat onboarding or discard partial vectors. No repair admission until native root/member recall succeeds.

## Tests added

Actual import failure and independent metadata/write-denial witness preserved. Recovery `/tmp/external-memory-cache-recovery-01a15ca9-20261105.py` completed all44 project imports: native reports352 upserted, zero skipped; all logical fact hashes unchanged; each recorded importer container exit0/noOOM/removed and independently absent. Reused the already successful8 root imports, resumed only failed/missing members with isolated user-owned parent mounts. Native `memory(action="recall")` on a fresh physical clone returns root conventions/domain-glossary/architecture and nu-json domain-glossary/architecture/gotchas (three entries each); exact probe container absent/noOOM. Evidence `BASE/external-memory-cache-20261105/nushell__nushell-18863/results.json` and `BASE/external-memory-recall-20261105/nushell__nushell-18863/`. This verifies the research setup containment; no production MAIN fix is claimed.
