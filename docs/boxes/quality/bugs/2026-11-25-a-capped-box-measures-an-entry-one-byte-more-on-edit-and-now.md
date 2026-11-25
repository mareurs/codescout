---
kind: entry
status: open
title: A capped box measures an entry one byte more on edit and now than on add, so an entry at cap minus one cannot grow by one byte
anchors:
- src/memory/intent/boxes.rs sha256:5c2b0028f06204d3483ade4edc037519ddccd1532b22abf70dbf6b2547bfbe86
created: 2026-11-25
entry_kind: bug
log:
- '2026-11-25 open created codescout:0bed4486-6e89-40e4-a3bd-d29d9c5c4294'
severity: low
status_since: 2026-11-25
---

**Summary:** In a box with `entry_cap`, `add` accepts a body of exactly the cap, while `edit` and `now` count the stored body one byte larger. An entry filed at cap minus one therefore cannot grow by one byte, although the cap would allow it, and the `bytes: <used> of <cap>` line that the CLI now prints after `add` suggests one byte of room that `edit` then refuses.

**Symptom:** with `entry_cap: 200`, an entry filed at 200 B takes a same-length edit and refuses growth by one byte (correct). An entry filed at 199 B takes a same-length edit and REFUSES growth to 200 B ("the change would make the entry ... move a section to a new entry"). An entry filed at 198 B grows to 199 B and refuses 200 B. So the growth limit is 199 B, and `add` allows 200 B.

**Reproduction:** run on 2026-11-25 at the tip of `experiments` in an isolated throwaway repo (own `LIBRARIAN_DB`, `LIBRARIAN_WORKSPACE`, `XDG_DATA_HOME`; the readme is `entry_cap: 200`, `entry_kinds: [note]`, `commit: new-entries`). Body of N bytes = `Q` once, then `x` repeated N-1 times. For N in 200, 199, 198: `codescout box capped add --title "Mark N" --text body - < body`; then `codescout box capped edit <key> --old Q --new R` (same length: accepted for all three); then `--old R --new RR` (growth by 1: refused for 200 and 199, accepted for 198); then `--old RR --new RRRR` (refused for 198). The probe script is in the scratchpad of the session that filed it; the setup is that of `docs/research/data/2026-11-25-phase-b-review/probe.sh`.

**Root cause:** not confirmed. The review of the size line (`4d70004f4`) read it as: `add` reports and checks `entry.body.len()` (`boxes.rs` about 298-304); `rewrite_entry` checks `new_body.len()` of the body that `doc(get)` returns, and the door stores `render_body` = a leading newline, the trimmed text, and a trailing newline (`src/librarian/frontmatter.rs` about 245-247), so the two measures differ by the newline that `get` keeps.

**Evidence:** the probe above; the Opus review of the size line (Task 2 of `docs/superpowers/plans/2026-11-25-help-ranking-and-size-line.md`), Minor 3.

**Fix:** none yet. Make `add` and `rewrite_entry` measure the same normalised body. Take the stored body as the truth, and say in the readme key's doc what the cap counts.

**Tests added:** none.
