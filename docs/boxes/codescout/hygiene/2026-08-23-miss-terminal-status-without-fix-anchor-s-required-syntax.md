---
kind: entry
status: done
title: 'Miss: `terminal_status_without_fix_anchor`''s required syntax (`- **SHA:**` / `- **patch-id:**`, bold) is undocumented, and two independent authors wrote checker-invisible provenance on the first try'
closed: 2026-12-25
created: 2026-08-23
entry_kind: meta
log:
- '2026-12-25 open -> done codescout:f89fb351-d513-4860-a36f-08913d1233cd'
status_since: 2026-12-25
---

## HY-18 — Miss: `terminal_status_without_fix_anchor`'s required syntax (`- **SHA:**` / `- **patch-id:**`, bold) is undocumented, and two independent authors wrote checker-invisible provenance on the first try

**Valid:** dated 2026-08-23

**Type:** miss · **Observed:** 2026-08-23, this sweep.

Neither `get_guide("tracker-conventions")` § Bug files nor the `terminal_status_without_fix_anchor`
violation's own `detail` text ("Record both lines — the SHA, and the patch-id from `git show
<sha> | git patch-id --stable`") states the exact syntax the checker parses. Both a delegated
subagent and this session (independently, reading the same convention prose) wrote:

```
- SHA: `c551f19b`
- patch-id: `ce19b400...`
```

for 6 bug files. All 6 re-appeared in the very next `doctor` run, completely unchanged,
`## Fix provenance` heading and all — the writes were real, verified by re-fetch, and still
invisible to the checker. Root cause, read from `src/librarian/tools/doctor.rs`'s own fix
history (`docs/issues/archive/2026-08-19-terminal-bug-file-with-no-recoverable-fix-anchor.md`
§ Fix): `structured_fix_pointers` "keys on `- **SHA:**` and `- **patch-id:**` lines and nothing
else" — bold-labelled, one bullet each. Confirmed against ~70 already-passing bug files via
`grep -rn '\*\*SHA:\*\*'`. Corrected all 6 to the bold form; re-verified clean (only the one
cross-repo entry remains, correctly, as `archived_fix_sha_unresolvable`).

**Why this is a miss, not an authoring error to blame on the writer:** the bug file that shipped
this exact checker (linked above) itself documents the opposite failure mode — a two-commit fix
recorded as a *table*, invisible to a parser "keyed on `- **SHA:** lines`" — as a defect that got
fixed by widening the parser. The convention prose was never updated to state the syntax the
parser actually requires; it states the *intent* ("record both lines") without the *shape*.
A prose-only convention and a syntax-only checker will keep producing this exact gap for any
future author who reads only the prose.

**Proposed fix (skill-external, substrate-facing):** either (a) the violation's `detail` string
should show the literal expected line shape, not just describe it in prose, or (b) the
convention doc should give one canonical worked example with the exact markdown, adjacent to
the existing "Record both lines" instruction.

**Kin:** [[codescout-hygiene:HY-8]], [[codescout-hygiene:HY-9]] (a structural-syntax miss with the same "invisible until you diff against a
passing example" shape); the bug file `2026-08-19-terminal-bug-file-with-no-recoverable-fix-anchor.md`
this entry cites.

## Closed

the readme of the bugs box gives the two lines in their literal form

Evidence: docs/boxes/quality/bugs/readme.md
