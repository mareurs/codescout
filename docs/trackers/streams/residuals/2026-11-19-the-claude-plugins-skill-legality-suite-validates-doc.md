---
kind: entry
status: done
title: The claude-plugins skill legality suite validates doc examples against tools/list and fails on nine examples after the rebuild
closed: 2026-11-20
created: 2026-11-19
direction: memory-and-surface
entry_kind: residual
log:
- '2026-11-19 open created codescout:65d9443f-3f79-48a6-b3a9-0aaf1d44c2d2'
- '2026-11-20 open -> done codescout:305b2f32-c048-42f9-a16d-0fdd4ef56073'
source: claude-plugins:docs/superpowers/specs/2026-11-19-skill-call-legality-reads-the-callable-doc-schema-design.md
status_since: 2026-11-20
---

`claude-plugins/tests/lib/skill_contract_calls.py:111-112` builds its schemas from `tools/list`. After `./scripts/rb.sh` installs the step-2 binary, nine skill examples name an action outside the advertised enum: `tracker-hygiene/SKILL.md` lines 18, 68, 115, 174, 191, 211, 383, 438 and `spec-drift/SKILL.md` line 71. A local `tests/run-all.sh` and the `release.sh` preflight go red; CI only SKIPs (no binary).

**What closes it:** the design in the `claude-plugins` spec (id `054a59826c4caa91`, commit `claude-plugins:d706906`): validate `doc` against `codescout call doc --schema`, keep `tools/list` for the other tools, add unit tests, a mutation check and an INFO line that counts out-of-list examples (9 today). Do it before or with the rebuild.

**Second part, undecided:** how the skills tell an agent to call the nine actions (leave, add one sentence, or door form). It waits for the R7 wire check.

**Instrument limit:** the list of nine sites was read from the files, not run against the new binary.
