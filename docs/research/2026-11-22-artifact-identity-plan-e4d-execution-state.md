---
title: Artifact identity Plan E4d execution state
status: landed
date: 2026-11-22
---

# Artifact identity Plan E4d: execution state

**Valid:** dated 2026-11-22

Plan E4d (doctor, link scanner and hex lint on the derived index) is landed on the integration branch. Nothing is pushed.

## Where it stands

- Integration branch `integration/identity-e4-e8-20261117` is at `98bd24d4a`. It was `eb56f1a32` before. The move is a fast-forward.
- `98bd24d4a` is the merge of `experiments` (`fa6eae7db`) into the E4d branch. The E4d branch head before the merge was `371f884d5`.
- The E4d branch ran from base `35812a1c3`. It holds 13 task commits (`396f46ba8` to `ef5d1936e`) and 5 fix-wave commits (`bc9269f24` to `371f884d5`).
- The gate on `98bd24d4a` is green: FMT, CLIPPY, LEAN and DEFAULT exit 0, and the Python lane passed (2,352 tests). The run took 8 min 39 s with `CODESCOUT_GATE_TMPFS_BASE=/dev/shm`.
- The plan is `docs/superpowers/plans/2026-11-21-artifact-identity-plan-e4d-doctor-scanner-hexlint.md`. The spec is `docs/superpowers/specs/2026-11-11-repo-relative-artifact-key-design.md`.

## What E4d delivers

- **Task 1:** a hex lint. A live legacy id is `LegacyId` (Low). A dead id keeps `ArtifactMissing`.
- **Task 2:** doctor key checks (`duplicate_key`, `invalid_key`).
- **Task 3a, 3b, 3c:** doctor reads the derived index per checkout. It reports a `served` list and a `not_run` list, and it counts exposure across the session repository's checkouts.
- **Task 4:** `link_scan` refuses `write=true` on the derived path. It reports `counts.dangling`, `counts.ambiguous`, `counts.cross_repo` and `legacy_forms`. `get` reads its links from the derived edges and adds `links_note`.
- **Task 5:** guides, manual, and a companion patch.
- **Fix wave:** `cite_as` on every legacy form that names a document. Code spans are skipped in `legacy_forms`. `audit_doc_refs` gives no key advice for a shared key. A guard test covers a test module above production code in eight files.

## Open for the operator

- **P19.** At `scope=project` in a worktree session, each shared document is reported twice. The final review recommends keeping this for the merge. Before the cutover, report the main checkout's copy only where the worktree has no document at that path or the content differs. That changes `by_check` between sessions.
- **P20.** Files outside a checkout's key space get no derived check ("no key, no check"). The final review recommends accepting this, adding a per-checkout count (for example `served[].outside_key_space`), and adding one guide sentence.
- **P33.** Whether a hex id written in inline code stays lint on the derived path. The branch follows the guide and the spec: code is literal. This repository writes about 2,306 ids in inline code and about 1,604 in prose, so `audit_doc_refs` and the dead-id hook report more ids than the derived `link_scan`.
- **R11.** `codescout-companion` 1.22.8 is released and installed in all four profiles (checked 2026-11-22 in each `installed_plugins.json`; `claude-plugins` at `b2f8139`, plugin folder clean). That release does not carry the E4d text edits: `tracker-hygiene/SKILL.md` and `patterns-tracker.md` hold no `cite_as` or `legacy_forms`. A release with them is a new version bump and needs the operator's word.
- **Companion patch.** `docs/research/data/2026-11-22-e4d-task-5-companion.patch` is not applied. It passes `git apply --check` against `../claude-plugins` at `b2f8139` (re-checked 2026-11-22). Applying it needs the operator's word, because that repository has live peers.
- **I4.** `doctor(scope="repo")` has no total time bound (39.3 s measured against a 60 s server guard). It is filed as `docs/issues/2026-11-22-doctor-scope-repo-has-no-total-time-bound-outside-the-fanout-deadline.md`. It is not fixed.
- **Pre-commit hook.** The merge commit used `--no-verify` with the operator's word. A peer's ledger on `experiments` (`docs/trackers/ledgers/frictions/2026-11-21-memory-box-frictions-refuses-every-action-a-vanished-catalog.md`, lines 26 and 34) quotes a vanished row id outside a code fence. The hook refuses any merge that stages that file. The file was not edited. The author should fence the two mentions.

## Follow-ups (parked, not fixed in this branch)

- **Guard test (P34).**
  - Move three pre-existing test modules below their production code: `src/tools/read_file.rs` (`mod read_hook`), `src/librarian/tools/link_scan/extract.rs` (`mod memo_tests`) and `src/librarian/tools/audit_doc_refs/parser.rs` (`mod prose_tests`).
  - Widen the guard's file list to every file `served_text` reads.
  - Give the retired-call-forms scan (`prompts/mod.rs`, it stops at any `#[cfg(test)]` line) its own check.
- **Minors from the re-review:**
  - Add a `README.md` folder-index fixture so the stem-uniqueness mutation goes red.
  - Make the `stem_token` hint say the token is not checked against the document.
  - Reword `LINKS_NOTE` to the current situation, with no history words.
- **Can-wait list (P31):** t1m1, t1m3, t1m4, t2m*, t3am*, t3bm*, t3cm1-2, t3cm4, t3cm5, t3cm6, t3cm8-17, t4m1, t4m7-t4m10, t5m2, t5m3, t5m6-t5m10, t5m12, O1, O2, m1, m2, m3, m5, m6, m7. Their texts are in the ledger and the final review (see Evidence).
- **Companion patch text:** for `stem_token` items it can read `cite_as` instead of `raw`.

## Environment notes

- Two LEAN tests are load- or disk-sensitive: `tools::run_command::tests::a_command_gets_its_grace_to_finish_cleaning_up_after_sigterm` and `worktree_remove_script the_worktree_remove_suite_passes`. Each failed once in a gate while the RAM pool was full and passed alone and in the later gate.
- The gate RAM pool `/var/cache/codescout-gate-ram` (44 GB zram) fills up. The remedy is `scripts/gate-ram-evict.sh`. A full pool shows as "No space left on device" and linker bus errors in the DEFAULT lane.
- Targeted test runs never cover the tests that read source text (they cut each file at the first `#[cfg(test)]` module). Only the gate runs them.

## Byte margins at the end

- `doc.update_entry` 4,223 of 4,232. `doc.append_entry` 5,472 of 5,522. `doc.link` 1,421 of 1,443. Doctor repairs 2,486 of 2,500. `DOCTOR_CEILING` 5,692 of 5,735. `scripting.md` 2,109 of 2,150.
- No budget constant moved.

## Evidence (in `docs/research/data/`, uncommitted)

- `2026-11-22-e4d-sdd-ledger.txt`: the full SDD ledger (pre-flight table, all rulings, deferred-minor lists).
- `2026-11-22-e4d-final-review.txt`, `2026-11-22-e4d-final-fix-report.txt`, `2026-11-22-e4d-merge-report.txt`.
- `2026-11-21-e4d-scout-full.txt`, `2026-11-21-e4d-plan-review.txt`.

## Rulings made by the controller

Each line below is a `Ruling:` line from the ledger, with the cost if it was wrong. Rulings P1 to P35 (P33 is an open question, not a ruling).

- Ruling: P1 — Task 4 reads Task 1's `LegacyId` verdict for the report's legacy-form counts, and its Interfaces block says so in the brief — the plan text omits it — cost if wrong: Task 4 re-implements a lint check. 
- Ruling: P2 — the key checks run once per fanned-out checkout under `scope=umbrella|all` (Task 3 carries the test `doctor_umbrella_runs_the_key_checks_per_checkout`) — the plan's R4 fans out every other derived scan, so one checkout would be an inconsistent half — cost if wrong: one more test and one loop in Task 3.
- Ruling: P3 — the Global Constraints wording about `CLAUDE_CODE_SESSION_ID` is corrected in the briefs ("`run_cmd` in `tests/cli_doc.rs` strips it; a new test that runs `codescout call doc` must too") — cost if wrong: none.
- Ruling: P4 — C3 resolved by option (a): a dead hex id keeps `ArtifactMissing` on the derived path, and only an id the catalog resolves, or an empty catalog, becomes `LegacyId` (Low, `Resolved` bucket, no tracker issue) — it keeps the pre-commit hook working and never gates CI (CI's catalog is empty) — cost if wrong: about 2,500 Low findings appear in reports, and the hook stays tied to the old catalog until cutover step 3.
- Ruling: P5 — I11 resolved by a mixed-store doctor with a `served` list, not `find`'s whole-call fallback — `claude-plugins` is never opted in, so a whole-call fallback would send every umbrella doctor run to the old catalog — cost if wrong: one new answer field that consumers must read.
- Ruling: P6 — C1 resolved by leaving `duplicate_key` and `invalid_key` out of `summary.by_check` on a run that is not opted in — it keeps the old-path key set byte-identical (Global Constraint 1) — cost if wrong: none beyond two names in the pins.
- Ruling: P7 — the review's fixes 1-15 are all applied to the plan text (version 2, same id `bdb215895f9b1c20`); no second plan review is run, because the task reviews and the whole-branch review stay as the net — cost if wrong: a plan defect found in implementation, one fix round.
- Ruling: P8 — the self-citation carve-out (a document quoting its own id stays `Resolved`) is kept before the three-way split — it is existing behavior and R7 is silent — cost if wrong: a one-line move to make it `LegacyId`.
- Ruling: P9 — `derived_checkout(ctx)?` at the top of the audit stays (it matches the helper's documented contract; CI's checkout is readable and opted in, so CI now runs the derived path with unchanged exit code) — cost if wrong: a repository git cannot read now refuses the audit, and the dead-id hook then passes open (`SKIPPED`) where base audited.
- Ruling: P10 — Task 2's Important finding I1 (a failed derived read makes the whole doctor run refuse, so R14 is unmet; reach: opted-in repositories on index failures, and also a repository that is not opted in when git2 cannot open it or read HEAD, because `derived_checkout(ctx)?` now runs there) is parked at Task 3, which defines `not_run` and `served` — fixing it in Task 2 would define the shape twice — cost if wrong: this branch has doctor refusing on a broken index until Task 3 lands; the branch must not ship or release between the two commits.
- Ruling: P11 — `duplicate_key` is one row per holder, each naming every holder, so `by_check.duplicate_key` counts holders — it matches how other checks count one row per affected document — cost if wrong: Task 5's guide text must state the unit (carried to its brief).
- Ruling: P12 — Task 3 is split into 3a, 3b and 3c, each with its own review — the task was too large for one reviewable commit and the implementer found real plan-versus-code gaps that need rulings — cost if wrong: two more review cycles.
- Ruling: P13 — a `derived_checkout` refusal counts as having tried the derived path (`not_run` lists the derived checks), and a derived check that did not run is not a `by_check` key — R10's "0 means ran" is conditional on running; `not_run` is the record of what did not — cost if wrong: `by_check`'s key set differs between a healthy and a broken-index run of one repository; `tracker-hygiene` reads `by_check` and must read `not_run` too (Task 5).
- Ruling: P14 — `terminal_status_with_caveat` (check 33) on the derived path resolves a tracked home named by a 16-hex id through the old catalog (`OldIds::for_root`: a hex id is an old id by definition) and a key through the derived index; 3b records the exact code and may skip the lookup with a `not_run`-style reason only if the old catalog cannot resolve it — cost if wrong: one check's tracked-home lookup is partial until E6.
- Ruling: P15 — `entry_prefix_declared_twice` names rival files by `rel_path` on the derived path (G6: no absolute path as a document reference); the old path keeps today's text — cost if wrong: none.
- Ruling: P16 — 3c settles two code facts the implementer found: doctor iterates members itself so that one member whose opt-in cannot be read is reported as `failed` in `served`, where `members_of` refuses the whole call (R16), and for a linked-worktree session `scope=project` adds the main checkout (R4), as `doctor/scope.rs` already does for the old path — cost if wrong: doctor does not reuse `members_of` as written, and a small helper is added.
- Ruling: P17 — R14's text is amended in the plan in Task 5's text pass: on a derived-read failure doctor runs the file-grain checks against the OLD catalog and lists the derived-only checks (`duplicate_key`, `invalid_key`) in `not_run`; 3c's `served` names the population — it matches what 3a and 3b built and what the reviewer found — cost if wrong: none (text only).
- Ruling: P18 — decision 4 stands (a key check can be a `by_check` key and also listed in `not_run` for a checkout it did not cover): the alternative breaks `summary_total_partitions_by_check`; Task 5's text pass amends R10 to "a key in `by_check` when it ran on at least one checkout of the scope; each checkout it did not cover is in `not_run`" and tracker-hygiene must read `not_run` per checkout — cost if wrong: a text edit.
- Ruling: P19 — c1 (each shared document reported twice at `scope=project` in a worktree session) is not a 3c defect: R4 asks for "plus the main checkout" and the baseline did the same; whether to report the main copy only where it differs is the operator's call, carried to the final review and to the E4d state doc as an open question — cost if wrong: report noise, no wrong figure.
- Ruling: P20 — files outside a checkout's key space are not documents of the derived index, so the derived doctor does not check them (consistent with E4's design: the key migration cannot rename them); not a 3c defect, no fix round. It is a visible change for repositories that exclude directories from the key space, so it goes to the final review and to the E4d state doc as an open question for the operator (should doctor still read out-of-key-space files from the catalog, or is "no key, no check" the rule?) — cost if wrong: rows for excluded directories vanish from the derived report; the old path still reports them until E8.
- Ruling: P21 — P1 stands, fix option (a): the derived `link_scan` splits legacy hex ids into live (item carries the target's `[[key]]`) and dead (counted apart and named in the hint) by reusing Task 1's resolver; the own-id carve-out (P8) stays before the split; old path byte-identical — cost if wrong: one more fix round; option (b) would have let two reports disagree on dead ids.
- Ruling: P22 — Task 5's companion edits (`../claude-plugins`: tracker-hygiene `SKILL.md`, `patterns-tracker.md`) are prepared as a patch file `task-5-companion.patch` in the SDD workspace and tested on a copy, not applied: `claude-plugins` is another repository with a dirty tree and live peers, and a write there needs the operator's word (standing rule: a cross-repo step needs an ask; R11: the companion version bump and the four-profile cache update are a separate word) — cost if wrong: one `git apply` after the operator's word.
- Ruling: P23 — Task 5 also takes the text-only minors t3cm7, t4m2, t4m3, t4m4 and t4m12 and the t1m2 derived own-id test; every other minor stays for the final review — cost if wrong: none.
- Ruling: P24 — the Task 5 gate runs on the committed SHA in the background (CODESCOUT_GATE_TMPFS_BASE=/dev/shm, with `timeout_secs`) in parallel with the whole-branch review; the current CLAUDE.md rule on `experiments` (f7852c214: a linked worktree gates once, at integration) means the landing gate on the merged commit is the one that counts — cost if wrong: one extra gate run.
- Ruling: P25 — I1 is fixed in the TEXT: key checks run on each checkout served from its index; `served` names every other checkout of the scope (`old_catalog`, `pending`, `failed`); `not_run` lists the `pending` and `failed` ones with the reason; doctor code is not changed (`served` already names an `old_catalog` member) — cost if wrong: a later code change to list `old_catalog` members in `not_run`; this amends P18.
- Ruling: P26 — on a derived-index checkout a bare token is a citation only inside the document that defines it; across documents write `[[key:TOKEN]]` (or `[[repo/key:TOKEN]]`); the old-path statements stay, routed as "on a repository that has not opted in" — cost if wrong: guide text.
- Ruling: P27 — `patterns-tracker.md` (outside R11's line list) joins the companion patch, routed by path; still not applied to claude-plugins — cost if wrong: patch text.
- Ruling: P28 — a factual error in the very text being rewritten may be fixed in the round (M1: the reason for not comparing `counts.dangling` across the opt-in; the old scanner counts dead ids too); all other Minors wait for the final review — cost if wrong: none.
- Ruling: P29 — fix by moving both declarations below the code (pure move) as a separate commit by the Task 5 implementer after its fix-1 commit, with a sweep of the branch for the same pattern elsewhere; a gate re-run follows on the final commit — cost if wrong: none.
- Ruling: P30 — fix wave scope (ONE fix subagent, one commit per concern, no second wave): I1+t4m13; I2 (path_link: `cite_as` from the index document, null for a shared key; stem_token: `cite_as` only where the stem names exactly one indexed document, else null with the hint saying so; the spec line stands, the hex_id behavior stays); I3+t4m6 (skip inline-code ranges in `legacy_forms`); t3cm3 (`doc_of_old_id` takes `doc.member`); t5m11+O3 and t5m4 (text, replace words not add: margins 15 B and 14 B); t4m11 (reuse `relation_labels`/`rel_of_label`); t4m5 (a derived `link_scan` row in the G6 sweep); m4 (`LINKS_NOTE` wording, bytes permitting); a guard test for a `#[cfg(test)] mod x;` declaration above non-test items in files that source-text tests cut; I4 filed as a bug file in `docs/issues/` with its measurement (not fixed) — cost if wrong: one more small fix; there is no second wave.
- Ruling: P31 — can-wait list of the final review accepted as written (t1m1, t1m3, t1m4, t2m*, t3am*, t3bm*, t3cm1-2 (P19), t3cm4 (I4 follow-up), t3cm5, t3cm6, t3cm8-17, t4m1, t4m7-t4m10, t5m2, t5m3, t5m6-t5m10, t5m12, O1, O2, m1, m2, m3, m5, m6, m7): carried into the E4d state doc as follow-ups, not fixed in this branch — cost if wrong: each is a known small gap.
- Ruling: P32 — dispatch ONE scoped Opus re-review of `review-ef5d1936e..371f884d5.diff` (76,916 B) against the final-review findings, with the I3 in-code-hex concern put to the reviewer as a judgment (defect, spec-conforming, or operator question); no second wave — cost if wrong: an unseen regression in the fix diff reaches the merged gate.
- Ruling: P34 — the guard-test gap, the three pre-existing modules and minors (a)-(d) are NOT fixed in this branch (no second wave; none changes a result today: the three modules make the schema-read test lose lines loudly if it ever matters, and the test passes); they go to the state doc as follow-ups: move the three modules below their production code and widen `CUT_FILES` to the files `served_text` reads, give the retired-call-forms scan its own cut check, add the `README.md` fixture, reword the HINT and `LINKS_NOTE` — cost if wrong: a future test module placed above code in a cut file is found by the gate only if its cut is loud; the prompts-scan cut stays silent.
- Ruling: P35 — Task wave closed: final fix wave complete (commits `bc9269f24`..`371f884d5`, review: all addressed, 4 Minor and 1 partial, parked at P34). Next, at the operator's word: merge `experiments`, gate the exact merged commit, land. Open operator questions: P19, P20, P33 (in-code hex ids), I4 (filed), R11.
