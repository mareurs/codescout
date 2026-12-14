# Task 8 report: Step 1, the 25 existing fragments move their text into the box

Status: DONE_WITH_CONCERNS. The move is byte-neutral and committed. One gate test now fails on real data: `doc_tool_refs::a_documented_tool_parameter_exists_on_that_tool`. Details are in Concerns 1. I did not change any prompt text, so the controller must decide.

Worktree: `/home/marius/work/claude/codescout/.worktrees/prompt-text-in-the-box`. Base: `b804e0afb`.

## Commits

| SHA | Subject |
|---|---|
| c0fa798e0 | refactor(prompts): the 25 segments that have a fragment take their text from the box (byte-neutral) |
| 5cb9d49c9 | docs(trackers): context-engineering/composition: the 25 migrated fragments anchor their text files |
| e7d5029cd | docs: re-hash what the prompt-text move changed in the four segmented files |
| be528ab42 | test(doc_tool_refs): the present-tense scan reaches at least one prompt text file in the box |
| 3e6007e2c | docs(trackers): runtime/residuals: the buddy Law 6 decision anchors Law 6 in its box text file |

## Per step

**Step 1 (dump before).** `PROMPT_SURFACE_DUMP=.../scratchpad/t8/s1-before scripts/with-slot.sh cargo test --lib surface_dump -- --ignored` passed (1 test). It wrote 15 files, 84197 bytes: the 7 public guides, 3 internal guides, onboarding_prompt, workspace_onboarding_prompt, reminder_opening, subagent_opening and server_instructions.

**Step 2 (move).** The `git grep` in the brief gave exactly 25 names: 16 in `source.md`, 6 in `project-activation-bootstrap.md`, 1 in `-reminder.md` and 2 in `-subagent.md`.
- I ran the script on `quickref-know-name` first and inspected the result. I then ran it on the other 24 names in one call (exit 0, 24 `attached:` lines, no refusals).
- Result: 25 folders, 25 `*.md` text files and 25 `<!-- @box -->` lines (16+6+1+2).
- Committed by explicit file paths in c0fa798e0 (29 files).

**What a real `box edit --attach` printed and did (first name).**
- It printed the entry key, then `attached: docs/boxes/context-engineering/composition/files/<key>/quickref-know-name.md (committed)`, then the `git add ... && git commit ...` line.
- `(committed)` is a classification, meaning committed as opposed to `.hidden`. It does NOT mean a git commit was made. The verb commits nothing, as `box help edit` says: "the answer names each file `committed` or `hidden`; commits nothing".
- It changed no entry file. It copied the body (95 bytes, ending in LF) into `files/<key>/`. The script then replaced the body in `source.md` with the marker line.
- Everything landed in the worktree. `git status` of the main checkout shows none of my paths. Its only change in `src/prompts/` is a peer's prose edit to `progressive-disclosure.md`, unrelated to this task.

**Step 3 (byte-neutral proof).** The after dump has 15 files.
```
cd .../scratchpad/t8 && diff -r s1-before s1-after; echo "diff exit=$?"
diff exit=0
```
The diff printed nothing. Two checks show the dump really reads the assembled files:
- no file in `s1-after` contains `@box`;
- `server_instructions.md` contains `Know name`.

**Step 4 (anchors).**
- I checked one entry before and after. `quickref-know-name` held one anchor, `src/prompts/source.md#@quickref-know-name sha256:c3d2…`. After `reaffirm --anchor`, it holds one anchor, `docs/boxes/.../files/<key>/quickref-know-name.md sha256:c3d2…`, with the same hash.
- I then ran the 24 other printed `reaffirm` lines (exit 0).
- Result: all 25 anchors were re-pointed, and no composition entry anchors `src/prompts/...#@` any more.
- The 25 removed hashes and the 25 added hashes are the same set (`diff` of the two sorted lists is empty).
- Committed in 5cb9d49c9.

**Step 5 (re-hash).**
- `codescout box check` without a key checks only the root ledger: `no findings.`
- `codescout box context-engineering/context-map check` listed 5 suspect entries. Three of them come from the four files I changed. I re-read each against the code before I reaffirmed it:
  1. `2026-12-13-every-mcp-client-reads-server-instructions-in-the-system` (whole `source.md`). I edited Fed by: the slice is now assembled at build time, and a `@box` segment takes its text from its box text file. I also refreshed the line reference `mod.rs:14-15` to `:29-30`. Then I reaffirmed it with a reason.
  2. `2026-12-13-a-session-reads-the-text-of-its-opening-guide-whole-short-or` (the 3 bootstrap files). I edited Fed by the same way: the files are assembled and come in through `assembled!` from `OUT_DIR`. I refreshed the line references to `mod.rs:759-767` and `:779-780`. Then I reaffirmed it with a reason.
  3. `2026-12-13-the-onboarding-agent-reads-onboarding-prompt-in-the-response` (whole `source.md`). No onboarding segment moved, so the text is unchanged. I reaffirmed it with a reason.
- The other 2 suspect context-map entries have anchors in `src/prompts/mod.rs` (`#topic_body`, `#SUBAGENT_OPENING_BODY`, `#REMINDER_OPENING_BODY`). Their drift dates from Tasks 1-7; this task did not touch `mod.rs`. I left them alone.
- Documents: the brief's `git grep` found 49 docs under `docs/superpowers`. I ran `codescout anchors` on each and filtered for changed/gone anchors on the four files. Only one was hit: `docs/superpowers/specs/2026-11-09-subagent-bootstrap-short-variant-design.md`, with a whole-file anchor on `project-activation-bootstrap-subagent.md`. The file is still the body file, so I ran `--reaffirm`. All 3 anchors were kept, and only that hash changed.
- No spec holds a frontmatter anchor `src/prompts/source.md#@quickref-know-name`. The only match is prose: an example line at `docs/superpowers/specs/2026-12-13-prompt-engineering-graph-design.md:150`. Nothing to re-point.
- Committed in e7d5029cd.
- Found later by the check over all boxes: `runtime/residuals/2026-11-18-buddy-gates-md-law-6-is-not-synced-to-source-md` was suspect on its whole-file `src/prompts/source.md` anchor. That hash (`c6263…`) was already stale before this task, but the entry is about Law 6, and Law 6 is one of the migrated segments. I read the Law 6 text file at the bytes; it is unchanged from the decision's quote. I reaffirmed the entry with `--anchor` on the `iron-law-subagent-brief` text file and a reason (3e6007e2c).
- Total re-hashed outside composition: 3 context-map entries, 1 spec and 1 residual.

**Carry-in (`tests/doc_tool_refs.rs`).**
- `the_scan_is_not_reading_an_empty_corpus` now asserts that `present_tense_surfaces()` holds at least one path that `starts_with` `repo_root()/docs/boxes/context-engineering/composition/files`.
- Mutation check: I renamed the walked directory to `files-MUTANT`, and the test failed with the new message. I reverted the mutation.
- Committed in be528ab42.

**Step 7 (gate):** skipped, as instructed.

## Test results

| Command | Result |
|---|---|
| `scripts/with-slot.sh cargo test --test prompt_text_in_the_box --test packaged_includes --test build_rs_reads_its_own_tree` | 9 + 13 + 1 passed. Includes `the_checkout_passes_all_three_checks` and `every_file_the_build_assembles_is_packaged`. |
| `scripts/with-slot.sh cargo test --test doc_tool_refs` | **30 passed, 1 FAILED**: `a_documented_tool_parameter_exists_on_that_tool` (Concerns 1). My new assertion passes. |
| `scripts/with-slot.sh cargo test --lib prompts` | 202 passed, 1 ignored |
| `scripts/with-slot.sh cargo test --lib librarian::code_refs` | 22 passed |
| `scripts/with-slot.sh cargo test --lib server::tests::static_doc_sources` | 2 passed |
| `python3 -m pytest tests/test_build_git_dirty.py tests/test_prompt_text_to_box.py tests/test_context_composition_copies.py -q` | 41 passed, 24 subtests |
| `python3 -m pytest --import-mode=importlib .codescout/box/templates/context-composition/scripts/tests docs/boxes/context-engineering/composition/scripts/tests -q` | 204 passed |
| `python3 ./scripts/python-tests.py --lane light` (the gate's Python lane) | 3273 passed, 7 skipped |
| `scripts/with-slot.sh cargo package --list --allow-dirty -p codescout` | exit 0. It lists exactly 25 files under `docs/boxes/context-engineering/composition/`, all 25 of them text files. |
| `codescout box context-engineering/composition check` | `no findings.` (1 note: readme at 2949 of 3000 bytes) |
| `codescout box context-engineering/composition compose tracking verify` | exit 0. It prints the text of `deeper-guidance-box.md` and `bootstrap-subagent-verify.md` from the text files. |
| `codescout box <c> check` over all 45 collections | Only one finding touched our files: the Law 6 residual, now fixed. Not mine: the 2 `mod.rs` context-map suspects, and an unrelated `guides` tag note in frictions. |

## Concerns

1. **The gate will fail: `doc_tool_refs::a_documented_tool_parameter_exists_on_that_tool`.**
   - What it reports: `docs/boxes/context-engineering/composition/files/2026-12-13-quickref-activate-home-return-to-the-home-project/quickref-activate-home.md:1`, text `- After workspace(activate, foreign) → activate home before turn end`. The scan reads the bare `foreign` as a parameter of `workspace`, which has none by that name.
   - Why it fails now: `source.md` was never in `present_tense_surfaces()`, which walks `src/prompts/guides`, not `src/prompts/`. Task 5 added the box text folder to the walk, so the server_instructions text is scanned for the first time. The line is old and was never checked; Task 8 did not create the defect.
   - Why there is no in-test escape: the test refuses an allowlist by design. `ANCHOR_FALSE_POSITIVES` covers only the dead-tool test.
   - The remedy the test itself names is a prompt text change, for example `workspace(activate, <foreign>)`. That breaks byte-neutrality (server_instructions would change), so I left it for the controller and operator.
   - Choices: (a) an operator-approved text edit to `quickref-activate-home.md`; (b) keep the box folder out of the parameter scan for now.
2. Pre-existing drift that I left alone:
   - the 2 context-map entries anchored in `src/prompts/mod.rs` (from Tasks 1-7);
   - `quality/bugs` entries `2026-12-01-the-onboarding-prompt-*` with old whole-`source.md` hashes (`50d7…`), which are fix anchors;
   - specs whose changed anchors are in `build.rs#emit_prompt_surfaces`, `mod.rs#topic_body`, `code_refs.rs#read_by_a_program`, `server.rs#static_doc_sources` and others (Tasks 1-7).
3. Prose citations, not anchors: three `context-engineering/claude-patterns` entries cite `src/prompts/source.md#@iron-law-full-read` and `#@iron-law-subagent-brief`. Those segments still exist but now hold only the marker; the text is in the box file.
4. The `attached: ... (committed)` wording is easy to misread as "a git commit was made". It is only the committed/hidden class.
5. The check `the_checkout_passes_all_three_checks` does not assert the counts. I verified 25 text files and 25 `@box` lines by count instead (find and grep).

## Fix round 1 (Ruling F: stay scan-neutral and byte-neutral)

**Commits**

| SHA | Subject |
|---|---|
| 367aa1b88 | docs(trackers): box flush: 1 entries in runtime/residuals (the follow-up entry, committed by `codescout box flush` by its own path) |
| 96a341a16 | test(doc_tool_refs): leave the box text files out of the scan until quickref-activate-home is reworded |

**What changed**

- `tests/doc_tool_refs.rs`:
  - I removed the `walk_md(... composition/files ...)` line, which Task 5 added in ac904052a.
  - I removed my be528ab42 assertion.
  - I added a 4-line comment in its place. It says the folder is not walked yet, gives the `workspace(activate, foreign)` reason, and names the follow-up entry key.
  - `git diff ac904052a~1 -- tests/doc_tool_refs.rs` now shows only that comment, so the scan reads the same surfaces it read before Task 5.
- Follow-up entry: `runtime/residuals` `2026-12-13-doc-tool-refs-does-not-scan-the-prompt-text-files-in-the-box` (kind residual, direction `box`).
  - I looked for duplicates first: `codescout box find "doc_tool_refs"` and `find "quickref-activate-home"` found none.
  - I chose `runtime/residuals` because it is the box for "what a finished step left open". `knowledge/horizon` is limited to the box and ledger system, and `work-streams` holds one entry per stream.
  - The entry's What / Why / Fix:
    - **What:** the scan stops at the box text folder.
    - **Why:** the quoted line in `quickref-activate-home.md` makes `foreign` read as a parameter of `workspace`.
    - **Fix:** reword the line in a deliberate prompt-text change. That change updates `tests/fixtures/prompt_surfaces/server_instructions.md` (line 24 holds the same text). Then re-add the walk and a one-line assertion that the scanned list holds a path under `composition/files`.
- The `DEFAULT_AUDIT_EXCLUDES` entry for audit_doc_refs is unchanged.

**Tests**

| Command | Result |
|---|---|
| `scripts/with-slot.sh cargo test --test doc_tool_refs --test prompt_text_in_the_box --test packaged_includes` | 31 + 9 + 13 passed, 0 failed |
| `scripts/with-slot.sh cargo test --lib audit_doc_refs` | 200 passed |
| `./bundled/fmt-mine.sh --check` | clean |

**Concern for the controller (not acted on):** the spec and the plan still say the box text files are scanned:
- `docs/superpowers/specs/2026-12-13-prompt-text-in-the-box-design.md` § "Scanners that read prompt text" says `tests/doc_tool_refs.rs` reads the assembled text after this step;
- `docs/superpowers/plans/2026-12-13-prompt-text-in-the-box.md` Task 5 Step 3 adds the `walk_md` line.

Both now disagree with Ruling F. I left them for you, since you own the plan, spec and drift.

## Fix round 2 (Ruling G: wording only)

**Correction to fix round 1.** I wrote that the scan "reads the same surfaces it read before Task 5". That is true of the file list only, not of the text scanned:
- `present_tense_surfaces()` walks `src/prompts/guides`, so before Task 8 it read the three `project-activation-bootstrap*` guides in full.
- Their 9 migrated segments are now `<!-- @box -->` there, and their text is in a folder that nothing walks.
- In total 25 texts left the scan: 9 from the bootstrap guides, which were scanned before, and 16 from `source.md`, which never was.
- In round 1, with the box text folder walked, the only failure was `foreign`. So the 9 texts are clean at this head.

**Commit:** ffff360ed `docs: the doc_tool_refs follow-up names the nine bootstrap-guide texts that left the scan`. It carries:
- the residual's "What is open" paragraph, reworded with `box edit --old/--new`;
- the 3-line comment in `tests/doc_tool_refs.rs`, which states the same facts and cites `[[2026-12-13-doc-tool-refs-does-not-scan-the-prompt-text-files-in-the-box]]`.

The edit verb batches its commit, so I committed by explicit path. `box flush` then dropped the matched record.

**Tests:** `scripts/with-slot.sh cargo test --test doc_tool_refs` passed 31 of 31. `fmt-mine --check` is clean.
