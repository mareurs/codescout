# Review of phase B (B1 b6a756136, B2 642463daf, B3 638af9741, B4 7d1181fd1, B6 71c08608e)

Reviewer: independent Opus subagent, 2026-11-25. Read-only on the repository.

How I checked behaviour: I read the code at HEAD (line numbers below are HEAD) and the diff. For the B3 and B6 edge cases I ran the live release binary (`target/release/codescout`, built after B6) against throwaway git repos under `scratchpad/phaseB/probes/`. Each repo had its own catalog (`LIBRARIAN_DB`, `LIBRARIAN_WORKSPACE`, `XDG_DATA_HOME` pointed into the scratchpad), so no repository file and no shared catalog was touched. The probe driver is `scratchpad/phaseB/probe.sh`. Its body files are `b-exact.txt`, `b-indexslug.txt`, `b-nonascii.txt` and `b-fence.txt`. I ran no cargo test.

Counts: Critical 0, Important 4, Minor 11.

---

## Important

### I1. B3 (638af9741): the split checks normalised titles, but the keys come from slugs. A key collision or a heading with no slug stops the split after it has written child entries.

- `src/memory/intent/boxes.rs` `file_split`, the pre-write loop:
  `let wanted = normalise(title); if seen.contains(&wanted) || live.iter().any(|e| normalise(&e.title) == wanted)`.
  The children are then created one by one (`create_entry(...).map_err(|e| after_writes(&keys, e))?`), and the index entry is created last.
- `normalise` (boxes.rs:776) removes punctuation: "A-B notes" becomes `ab notes`, while "A B notes" becomes `a b notes`. The key comes from `naming::slug` (naming.rs:66), which turns every non-`[a-z0-9]` run into `-`: both titles give `a-b-notes`. A heading with no ASCII letter gives no slug at all, and `doc(create)` refuses it.
- What triggers it, verified with the live binary:
  1. Two sections `## A-B notes` and `## A B notes`. Output: `NOT DONE — the split stopped after it wrote 2026-11-25-alpha-one, 2026-11-25-a-b-notes: path exists: …/2026-11-25-a-b-notes.md; give another title, or update the entry that is there`, exit 2. Two files are left untracked in a `commit: new-entries` box.
  2. Index title `Cache policy` with a section `## Cache-policy`. All children are written, then the index create fails on `path exists: …/2026-11-25-cache-policy.md`. Two orphan files are left and there is no index.
  3. A section `## 日本語`. Output: `the split stopped after it wrote 2026-11-25-first-part: … title "日本語" is not a one-line title with a slug`. One orphan file is left.
  4. By the same code path (read, not run): a section whose slug equals a terminal entry filed the same day. `naming_the_key_holder` covers this case for a single add, but the split has already written the earlier children when it happens. Two headings longer than `SLUG_MAX` (60) that share a 60-byte prefix also collide.
- Why it matters: the global constraint says "a refusal writes nothing". Here the agent gets a NOT DONE with exit 2 while files are already in the working tree, uncommitted, in a box whose rule is to commit new entries. If the agent sends the same add again, the live-title check now refuses it on the orphans. The pass-through hint "update the entry that is there" points at the split's own child. Every one of these failures could be found before the first write: compute `slug(title)` for the index and for each section, and check each key against the others and against the folder.

### I2. B3 (638af9741): a split files child entries that are already over the cap.

- boxes.rs `file_split` refuses a section only when `text.len() > cap`. Afterwards it appends `\n\n**Part of:** [[<index_key>]]\n` to each child through `rewrite_entry(door, key, &id, &path, None, None, …)`. The cap argument there is `None`, so nothing checks the result.
- What triggers it (live binary, cap 200): sections of 199 chars + `\n` (200 B each) produce children whose bodies are 234 B. Sections of 150 B with a code fence produce a 210 B child (probe `fence`).
- Effect: an entry that `add` itself filed breaks its own cap. From then on, any `edit` or `now` that grows it by a single byte is refused with "move a section to a new entry". The section check must leave room for the `**Part of:**` line: `cap - (16 + index key length)`, or the check runs after the line is added.

### I3. B2 (642463daf): an anchor on a kind other than `decision` can be written but is never judged or re-hashed. The failure hint of `file_decision` sends a law to a verb that refuses it.

- B2 opened the write gate only (`ensure_box_anchors` in `src/librarian/tools/lifecycle_anchors.rs:41-67`; the check against `declared.anchored_kinds` in `file_decision`). Every reader and repairer of anchors still accepts `decision` only:
  - `src/memory/intent/decisions.rs:555`: `if meta.entry_kind != DECISION { … "only a decision is reaffirmed" }`. So `reaffirm --anchor` cannot re-hash or repair the anchors of a `law`.
  - `src/librarian/lifecycle/timeline/mod.rs:357`: `decisions()` filters on `m.entry_kind == DECISION`. `src/cli/boxes/timeline.rs:636` returns no judgement for a box that holds no decision, and `src/cli/boxes/check.rs:228` (`judge_box`) gets its judgements there. So `box laws check` and `box laws decisions` never report a law whose anchor has gone stale.
  - `decisions.rs:756-765`: when the anchor write fails after the entry is filed, the refusal says `the decision `{key}` is filed, but its anchors are not written` and gives the hint `write them with: codescout box {box_key} reaffirm {key} --anchor <target>`. For a `law`, `reaffirm` refuses (line 555), so the route the refusal names is a dead end.
- Effect: the `laws` box (anchored_kinds `[law]`) is the case S1 and S2 are built on. S2 delivers its entries at the edit by anchor. When the anchored code changes, no verb reports the drift and no verb re-hashes it. Checked by reading each gate named above; I found no other verb that writes anchors (`core.rs:32-97`: only `add`, `reaffirm` and `supersede` take `--anchor`).

### I4. B3 (638af9741): "every write answer names its bytes" holds on the MCP route only. The CLI drops `bytes` and `entry_cap`.

- `src/cli/boxes/write.rs` `file()` (HEAD 953-1253) builds `done = json!({"done": true, "box": key, "key": entry_key, "path": rel})` and adds `pending`, `split`, `children`, `related`, attach and readme fields. It never copies `created["bytes"]` or `created["entry_cap"]`. The text form prints only the key, `split:` and `related:`.
- `src/cli/boxes/write/rewrite.rs:566-587`: the answer of `box_now` or `box_edit` is used only to locate the entry (`located.unwrap_or_else(|| located_by(root, &answer))`). Its `bytes` and `entry_cap` are thrown away.
- Seen in the probe `exact`: the add printed `2026-11-25-big` and the `split:` line, and no size.
- The ADR's S1.5 (c) asks for "`<used> of <cap>` in every write answer", and the commit subject says the same. This repository writes boxes through the CLI (`doc_over_mcp = false`, and the card teaches `codescout box <key> add`), so the agent that most needs the number never sees it. Later commits changed both functions (attach, promote); the gap is still there at HEAD.

---

## Minor

### M1. B3: the hint of `after_writes` is the same when nothing was written.
`boxes.rs` `after_writes`: the message says "the split stopped after it wrote nothing" and the hint still says "the written entries are in the working tree; remove them or finish the split by hand". Seen in my first probe, which hit the temp-workspace guard before any write. The hint also names no command (for example `rm <paths>`), which costs the agent a turn (IRON LAW "few turns").

### M2. B3 test rigor: the cases the split was written for have no test.
None of these strings has a test: `would be about` (the index-estimate refusal), `another section already` with two equal sections or a section equal to the index title, and `split stopped` (`after_writes`). The search for those strings over `src` hits the code only. Mutations that no test catches:
- delete the whole `if estimate > cap` block;
- remove `seen.contains(&wanted) ||`;
- `index_body = format!("## Parts\n\n{parts}")`, which drops the intro. `an_add_over_the_cap_with_sections_files_an_index_and_one_child_per_section` checks only `## Parts` and the order of the lines, not the intro;
- `entry.body.len() > cap` → `>=` in `file_entry_in`, and the same change in `rewrite_entry`. No test uses a body exactly at the cap.

### M3. B6 test rigor: no test has a terminal or archived holder, and overlap is tested in one direction only.
- Removing `.filter(|e| e.live)` in `near_entries` passes every test, because every fixture writes `status: open`. The behaviour itself is right: probe 6 closed the holder, and the next add with the same anchor was filed.
- `anchors_overlap(new, held)`: the tests cover a new whole-file anchor against a held `#f` symbol (boxes.rs tests and door.rs:452). No test has a held whole-file anchor against a new symbol, so removing `fb.is_none() ||` is not caught.

### M4. B1 (b6a756136): the guard looks for one spelling of the import, and `read.rs` keeps a second path to the moved items.
- `memory_intent_imports_nothing_from_the_cli` (boxes.rs tests, ~2099) flags only lines that contain the literal `crate::cli::`. `use crate::{cli::boxes::read}` and `super::super::cli` would pass it. Nothing in `src/memory` uses those spellings today (`grep 'crate::\{' src/memory` finds nothing), so the guard holds for now, but it is easy to get past.
- `src/cli/boxes/read.rs:24`: `pub(crate) use crate::librarian::lifecycle::listing::{rows, unparsed_only, unread_json, Row};`. Its callers (`write.rs:1904,1920,1947,1959`, `write/rewrite.rs:17`, `open.rs:139`, `promote.rs:311`) keep going through `super::read::…`, so each item now has two paths (IRON LAW "one way per job"). This is harmless.
- Boundary result: no code outside tests imports the CLI from `src/memory`, `src/librarian` or `src/tools/memory`. The remaining hits are all in test modules: `decisions.rs:781`, `librarian/adapter.rs:3169`, `librarian/tools/artifact.rs:978`.

### M5. B2: `holds_anchors` is now used by tests only, and the rule is written out again in two places.
`src/librarian/lifecycle/schema.rs:153`: `holds_anchors` has no caller outside the schema tests. The rule is spelled again as `anchored.contains(&kind)` in `lifecycle_anchors.rs` (`ensure_box_anchors`) and as `declared.anchored_kinds.iter().any(|k| k == kind)` in `decisions.rs` (`file_decision`). That is one rule in three places (IRON LAW "simplicity").

### M6. B6: `distinct_from` ignores `[[key]]` and unknown keys without saying so.
Probe 4 (`["no-such-key"]`) and probe 5 (`["[[2026-11-25-pick-alpha]]"]`) both got the same NearDuplicate refusal, with no line saying which input was not understood. `[[key]]` is this repository's citation grammar, so an agent will write it. The refusal repeats the plain key, so the second try works, but it costs a turn. IRON LAW 6 ("lenient … say in one line what you understood") asks for the opposite.

### M7. B6: the refusal hint leaves out what the CLI already knows.
`write.rs` `refusal_of`, NearDuplicate arm: "update that entry with `codescout box <key> edit`, or, if this one is different, send the add again with {"distinct_from": [...]} in its JSON". `<key>` is a placeholder even though the box key is known, the hint does not name the entry key to edit, and "in its JSON" is unclear to an agent that used flags only. That `add` takes a trailing JSON argument next to the flags is true (probe 4), but the hint does not say so.

### M8. B2/B6 token economy: the `add` summary of the card has become a long paragraph.
`src/cli/boxes/core.rs:33`: at 71c08608e the summary of the `add` verb has about 700 characters (later commits added `--attach`). Every `codescout box help` pays for it.

### M9. B3/B6: `supersede` goes through the default `file_entry`, so it splits in a capped box and skips the anchor-overlap check.
`decisions.rs` `box_supersede_tracked` (HEAD ~371) calls `file_entry(door, box_key, &new)`, which uses the default `AddContext`, with no anchors. In a box with `entry_cap`, a successor body over the cap is split. The children become decisions in force with no anchors and no `**Supersedes:**` line, and the anchors and the `Superseded by` labels go to the index. A successor whose anchors overlap a third live entry is not refused. I read this code path and did not run it.

### M10. B3: a `reaffirm` reason can grow an entry past the cap.
`decisions.rs` (HEAD ~651) passes `Some(&meta.status)` and `None` for the cap, so a `## Reaffirmed` paragraph is never checked against the cap. This is in line with `close`, but the code does not say it is intended.

### M11. B3: `children[].path` is relative on the derived route, while the index path is absolute.
`file_split` sets `path = child["abs_path"].or(child["rel_path"])`. On an opted-in checkout, the derived route leaves out `abs_path`, so `box_add` answers with an absolute index path (`created_path` in `file()`, `path` in `box_add`) and git-root-relative child paths. The CLI's `rel_of` copes with both forms, but the MCP answer mixes them. I read this code path and did not run it.

---

## Checked and found sound

- B1: the moved bodies of `rows`, `unparsed_only` and `unread_json` are byte-identical to the old ones (diff read). The liveness rule is unchanged. The new `listing.rs` tests check both the sort order and the liveness. No code outside tests imports from domain to CLI (greps above).
- B2 default: with no `anchored_kinds`, `anchored()` returns `["decision"]`. When the readme or the placement does not load, `ensure_box_anchors` falls back to `decision`. `file_decision` reads the box's own schema. I found no path where a box without the key behaves differently from before. `a_box_without_anchored_kinds_keeps_decision_beside_a_box_that_sets_them` does tell the two boxes apart: the message names the box's own kinds.
- B3:
  - A heading inside a code fence does not split the body (`parse_all_headings` skips fences; probe `fence`).
  - The cap counts bytes (`the_cap_counts_bytes_not_chars`).
  - A body exactly at the cap is not split (`>`, read).
  - An edit that does not grow an entry passes; this test catches a change of `>` to `>=`. A close passes.
  - A split in a `commit: new-entries` box commits the index and all children in one commit (probe `exact`: "3 new file(s)"). The known bug is the promote route only (below).
  - No content is lost between the sections: the intro plus the sections cover every line.
- B4: `contract` is present only when the schema sets a key. The test catches an unconditional `null` (`get(...).is_none()`).
- B6:
  - A terminal holder does not block an add (probe 6).
  - `./src/a.rs` cannot get past the overlap check, because `prepare` refuses it before the check runs (probe 2: "git does not track the file").
  - A `distinct_from` that leaves out one holder still refuses for that holder (test).
  - Different symbols of one file do not clash (test).
  - The words layer refuses nothing, as the ADR amendment requires.
- Known bug, not filed again: `bugs:2026-11-25-promote-of-an-entry-that-the-target-splits-under-entry-cap` (the commit line of a promote into a capped box names only the index).

Ledger checked: bugs (`find` split / entry_cap / anchor), residuals (`find` split / anchored_kinds). The only related entry is the promote bug above.
