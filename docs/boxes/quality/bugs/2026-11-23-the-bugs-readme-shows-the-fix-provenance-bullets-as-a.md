---
kind: entry
status: fixed
title: the bugs readme shows the fix provenance bullets as a template and the core parser reads only backticked values, so 13 of 31 entries with a SHA bullet hold a bare pair that the parser does not see
closed: 2026-11-28
created: 2026-11-23
entry_kind: bug
log:
- '2026-11-23 open created codescout:c49182f2-8453-42a6-ac0e-5ec4bc58f43a'
- '2026-11-28 open -> fixed codescout:2fafbbf1-9bcd-438a-81f9-de0c81cbbb46'
status_since: 2026-11-28
---

**Summary:** an agent that writes the `## Fix provenance` bullets by hand from the bugs readme writes bare values, and the core parser `structured_fix_pointers` (src/librarian/tools/doctor.rs) reads only values in backticks. Affects every entry closed `fixed` or `mitigated` with a hand-written pair.

**Symptom:** none visible so far: `codescout box bugs close <entry> fixed` accepted a bare pair and printed no advisory (2026-11-23), and `codescout box bugs check` printed nothing for it. Whether anything downstream refuses or stays silent is not verified (see Resume).

**Reproduction:** `grep -l '^- \*\*SHA:\*\* [^`]' docs/trackers/ledgers/bugs/*.md` lists 13 entries; `grep -l '^- \*\*SHA:\*\* `' ...` lists 18; 31 entries hold a SHA bullet (counted 2026-11-23 at `46fb958d3`).

**Root cause:** two sources say different things. `docs/boxes/quality/bugs/readme.md:64` shows `- **SHA:** <sha> (<branch>)` and `- **patch-id:** <id>` as a template and does not say that the values go in backticks. `structured_fix_pointers` reads `backticked(rest)` for both values (read, not run; its tests use backticked values only). `codescout box bugs provenance` writes backticks, as the parser reads them. A bare pair gives the parser no pointer.

**Evidence:** the two greps above; the parser's body and tests; the review of the provenance verb on 2026-11-23 named the consumers of the parser: the archive refusal (`mv.rs:571`, `update.rs:1468`), the closing advisory (`update.rs:1482`) and `box end` (`end.rs:162`), by reading, not by running.

**Fix:** not made. Options, one per line: (1) the readme shows the backticked form and says the verb writes it, so an agent follows one model; (2) the parser also reads a bare value. Option 1 costs the fewest bytes and keeps one model; option 2 makes 13 existing entries readable at once.

**Tests added:** none.

**Resume:** run the consumers once on an entry with a bare pair (close it as fixed with the core, try `box end` on a throwaway box) and read what each says; then pick option 1 or 2 with the operator. The 13 entries stay as written until then; `codescout box bugs provenance` keeps a bare pair as written and refuses to drop it.

## Closed

Fixed in e131e9c1c (patch-id f6db0aaf81a2), a8f05328d (patch-id b129e230b453) on experiments, reviewed by an Opus reviewer and green in the gate: Reworked structured_fix_pointers in src/librarian/tools/doctor.rs. pointer_value now reads a bare <repo>:<hex> cross-repo pointer, and a backticked value counts only when it leads the field. A prose-then-code line such as 'none (`experiments`)' no longer yields a bogus pointer. The hex-check gap is 
