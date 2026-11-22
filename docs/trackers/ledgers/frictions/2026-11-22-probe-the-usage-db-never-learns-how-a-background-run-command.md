---
kind: entry
status: inbox
title: 'probe: the usage db never learns how a background run_command job ended'
created: 2026-11-22
entry_kind: friction
friction_kind: other
log:
- '2026-11-22 inbox created codescout:5443bcbc-7b96-44df-a06c-1956269648bb'
session: 5443bcbc-7b96-44df-a06c-1956269648bb
severity: low
status_since: 2026-11-22
tool: run_command
---

## Evidence (auto)

- row 405025 · call:doc · unanchored_archive_refused · 2026-11-22 10:51:03.273 · doc(action="move") refused: this `fixed` bug declares no fix anchor, and archiving it would leave the fix without any pointer to it — hint: Add a `## Fix provenance` section with two bullets, `- **SHA
- row 405020 · call:doc · missing_required_param · 2026-11-22 10:50:59.199 · doc(action="move") requires 'id' and 'new_rel_path': missing field `new_rel_path` — hint: e.g. doc(action="move", id="<16-hex>", new_rel_path="docs/archive/foo.md"). new_rel_path is relative to the re
- row 404710 · memory · memory_target_not_found · 2026-11-22 10:40:43.422 · no sections matched — hint: available sections: Done this session, find_symbol fix and a capture (2026-11-09, claude-plugins), Decision sweep, part 1: the 15 bugs that need a choice (triage; options a
- row 404135 · read_file · il1_read_overlaps_symbol · 2026-11-22 10:30:57.698 · source range overlaps named symbol(s): 'run', 'tests/today', 'tests/Repo' and 5 more — hint: Use symbols(name='run', include_body=true) to read the body directly. Pass force=true to read the raw line 
- row 404128 · call:box repoint/open · - · 2026-11-22 10:30:50.709 · exit code 2: no collection "repoint" has a readme in docs/trackers/ledgers, streams or temp; pass the key of an existing collection, or the folder of an archived one
