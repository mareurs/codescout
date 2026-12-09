# Handoff to claude-plugins: the `tracker-conventions` cut

> Note (2026-12-09): a bare name in `codescout box new <template> <name>` now makes the collection in the template's default box, and `box new` takes `<box>/<collection>`; see `2026-12-09-box-default-layout-design.md`. The text below records the earlier rule.

Written 2026-11-23, read-only research. Nothing in either repo was changed. Line numbers are those of `claude-plugins` at `14af68a`; `0da78f5` on top of it changed a tracker document only. Re-run the `git grep` of section 3 before editing. Cut under review: codescout `86c7fc926` .. `ce46d35ce` on `experiments`.

New guide (1,021 B): `/home/marius/work/claude/codescout/src/prompts/guides/tracker-conventions.md`. Its headings are `# Tracker Conventions`, `## Citing`, `## Two entry lines the server reads`. It holds: what a box is, `[[key]]` / `[[key:TOKEN]]` / `[[repo/key]]`, `**Valid:**`, `**Rests on:**`. Nothing else.

## Status

Rows 1-9 are applied in claude-plugins `d4fae4c` (local, not pushed; 58 + 80 + 38 + 9 + 57 + 90 tests pass). Row 3 differs from the text in 1.2: the parenthetical is deleted, because the manual section named there holds the counter rule, and step 4 already states the heading rule in full. Row 8 names the manual page in prose, so link scanning reads no cross-repo token. Rows 16-23 and 34 (reconnaissance, its references, the legality and split tests, four buddy eval fixtures) are applied in claude-plugins `6479434` and `92f06d2` (merged to `main` locally, not pushed; the evals were not run). Row 28 (`migrating-trackers` writer table and `migrating-trackers.test.sh`) is applied in claude-plugins `7da3724` (local, not pushed; the test passes 89 of 89): the `*-session-log` row is gone, because reconnaissance files into the `recon` box. The R-N ledger evidence format is applied in claude-plugins `e5e426b` (local, not pushed): new ledgers use `Evidence (recon entry)` and `**Source recon entry:** [[<key>]]`, and the live graph test of the qualified token is removed, because the old scanner reads `<stem>:TOKEN` and not `[[key]]`, so it would measure the binary. Rows 24, 26 and 30-32 stay flat in this round (D-3, D-4). Open: the readme text of the `recon` box says "The log of one work stream. It ends: when every entry is terminal, the stream is archived whole." (review M3). Codescout frictions filed: `box new` and `box close` in a linked worktree. The E6b session was told which line ranges to leave alone (session-bridge notices 204 and 206).

## 0. Findings in five lines

1. `reconnaissance/SKILL.md`, `references/`, `spec-drift/` and `migrating-trackers/SKILL.md` contain no `tracker-conventions` citation (`git grep` over the repo). The cut hits `tracker-hygiene/SKILL.md` (4 cites + 1 claim the cut left unsupported), one test comment, and `docs/trackers/INDEX.md` (3).
2. The cut's larger effect is the flat-tracker model: reconnaissance, tracker-hygiene, the SessionStart banner, passover, pika and sdd-init all write flat files with `append_entry` or `doc(create)`. Section 2 designs reconnaissance; the rest waits for the operator decisions (section 4).
3. The E6b scout exists: `/home/marius/work/claude/codescout/docs/research/data/2026-11-23-e6-seams-e6b.md` section F, and `.../2026-11-23-e6b-seams-after-e6a.md` "Task 13". Its tracker-hygiene line numbers still match the file. Reconnaissance Phase 3 is the one place where the two edits conflict.
4. Box writes work today from the main checkout. From a linked worktree they are refused unless the checkout opted in to the derived index. `claude-plugins` has not opted in (no `derived.db` line in `.gitignore`, `grep` exit 1).
5. The spec's open question 3 says the worktree lift (`5c91e69a2`) is "not yet on experiments". It is: `git merge-base --is-ancestor 5c91e69a2 HEAD` succeeds on `experiments` (`4554d191c`).

## 1. The hits

Verdicts: TRUE = the new guide still holds it; STALE = cites a deleted section or assumes deleted content; HISTORY = a frozen record, leave. Owner: OURS = only this cut touches it; E6B = the identity plan edits it, this cut does not; BOTH-DIFFERENT = both edit it and the edits conflict. Replacement texts are in section 1.2 under the row number.

### 1.1 Table

| # | path:line | old text (verbatim) | verdict | owner |
|---|---|---|---|---|
| 1 | `codescout-companion/skills/tracker-hygiene/SKILL.md:16` | `` `CONVENTIONS.md`, `TAXONOMY.md`, archive policy docs, `get_guide("tracker-conventions")` defaults `` | STALE: the guide holds no status vocabulary, archive dir or index format | OURS (E6B edits L18 of the same table: one edit on L16-18) |
| 2 | `tracker-hygiene/SKILL.md:234` | `` (`get_guide("tracker-conventions")` § Cross-linking.) `` | STALE: section deleted | OURS (E6B lists L219 in the same paragraph: one editor reads both) |
| 3 | `tracker-hygiene/SKILL.md:264` | `` grep for both. (`get_guide("tracker-conventions")` § Compaction and archival.) `` | STALE: section deleted | OURS |
| 4 | `tracker-hygiene/SKILL.md:321` | `` historical record, not drift — the same rule `audit_doc_refs`' `archive_drop` and `` / `` `get_guide("tracker-conventions")` already apply. Rewriting one falsifies the record to `` | STALE: the rule (old guide L44) is deleted; `archive_drop` stays in code | OURS |
| 5 | `tracker-hygiene/SKILL.md:295` | `` Verify with a scoped `audit_doc_refs` (0 high findings as the gate), plus a `` | STALE: assumes a gate that cannot see the failure; the old guide's correction ("Why a green gate proves nothing about the sweep") is deleted | OURS |
| 6 | `codescout-companion/hooks/il3-deny-hook.test.sh:209-210` | `` # The reported workflow, end to end: get_guide("tracker-conventions") mandates `` / `` # recording a patch-id beside a fix SHA, and every spelling of it was refused. `` | STALE: the guide held no `patch-id` at `41803619b` (grep empty); the rule is in `docs/issues/_TEMPLATE.md:122-162` | OURS |
| 7 | `docs/trackers/INDEX.md:94` | `` `draft` | `archived` | `superseded` — see `get_guide("tracker-conventions")`), `` | STALE: no status table in the guide | OURS |
| 8 | `docs/trackers/INDEX.md:98` | `` `get_guide("tracker-conventions")` § Entry ids. `` | STALE: section deleted | OURS |
| 9 | `docs/trackers/INDEX.md:106` | `` (`F-3`, `T-12`) per `get_guide("tracker-conventions")` § Citing an entry. `` | STALE: heading is now `## Citing` | OURS |
| 10 | `codescout-companion/hooks/subagent-guidance.mjs:128` | `` ... workspace-state, librarian, tracker-conventions, untrusted-content), CALL get_guide on it ... `` | TRUE: topic still exists; `project-activation-bootstrap` lists the same six topics (read this session). The brief said ~L97; it is L128 | OURS (no edit) |
| 11 | `tests/test-subagent-guidance.sh:93` | `` assert_context_contains "$OUT" "tracker-conventions, untrusted-content)" `` | TRUE: pins row 10; the two change together or not at all | OURS (no edit) |
| 12 | `hooks/agent-guide-snapshot.mjs:121` | `` // (59,381 B for tracker-conventions alone). Until 2026-10-16 this gate skipped `` | HISTORY: a measurement of a past delivery | none |
| 13 | `hooks/principal-stamp.mjs:10` | `` // a full `tracker-conventions` body, then `librarian` section "Filter Syntax" -- `` | HISTORY: measured 2026-09-14 | none |
| 14 | `codescout-companion/docs/plans/2026-07-03-tracker-hygiene-skill-{design:62,plan:213}.md` | the table row of row 1 | HISTORY: dated plan documents | none |
| 15 | `docs/trackers/{roster-audit-session-log:50,349,429,459,546; repo-hygiene-session-log:50,276; reconnaissance-patterns:666; prompt-hamsa-audit-log:661; validation-domain-coverage:1016; tracker-hygiene-log:122,169; repo-remediation-backlog:318; archive/passover-...:31,72}.md`, `docs/issues/*`, `docs/superpowers/*`, `.superpowers/*` | citations of old sections, written as records (e.g. `roster-audit-session-log:546` `**Rests on:** get_guide("tracker-conventions") § *Citing an entry — bare, or qualified*`) | HISTORY: records dated when written; a rewrite falsifies them | none |
| 16 | `reconnaissance/SKILL.md:3` and `:8` | `` Appends friction (F-N) and wins (W-N) to the project's session-log tracker. `` / `` externalize the gap as a session-log entry with a monotonic ID — IDs make lessons portable across sessions; entries without IDs don't compound. `` | STALE after the design (section 2): entries have keys, not `F-N` ids | OURS |
| 17 | `reconnaissance/SKILL.md:74-105` | `` Findings go into `docs/trackers/<topic>-session-log.md` in the active project. `` and the `cp <codescout-repo>/docs/templates/session-log.md` block, `ID + append — one call`, the `doc(action="append_entry", ... id_prefix="F", anchor_heading=..., index_row=...)` call, `` `edit_file` is not the append path ``, `Never reuse an ID. Never skip an ID.` | STALE: a flat file is not a box; `append_entry` is the flat model | BOTH-DIFFERENT (E6B lists `:91`, `:94-98`, `:101`, `:103`, `:105`) |
| 18 | `reconnaissance/SKILL.md:109-119` | `**Severity rubric (F-N).**` table and `` **Status vocabulary.** See the template's `## Status vocabulary` section — `open | mitigated | fixed-verified | ...` `` | STALE after the design: the `worklog` template has statuses `open`, `done`, `promoted`, `dropped` and no severity | OURS |
| 19 | `reconnaissance/SKILL.md:121-128` | `` Right after the `append_entry` call lands, bump the session counter ... `` | STALE after the design (the counter itself stays) | BOTH-DIFFERENT (E6B lists `:121`) |
| 20 | `reconnaissance/SKILL.md:33-34, 138-143, 152, 155, 160, 167` | `If gap → plan drift: F-N entry`, `citing the F-N / W-N ID`, `F-N written: Recon: gap captured as F-7 ...`, `an F-N entry with an ID, or an inbox entry`, `Externalize as F-N` | STALE after the design | OURS |
| 21 | `reconnaissance/references/append-entry-anchoring.md` (108 lines; E6B lists `:17-20`, `:36-43`, `:47`, `:65-69`, `:73-78`, `:88-93`) | `` high-water mark and the Index row land together. That is what "one call" means. `` (L19); `` What that makes `append_entry` is the sole **id allocator** `` (L88) | STALE after the design: a reference to a call the skill no longer teaches | BOTH-DIFFERENT |
| 22 | `reconnaissance/references/worked-examples.md:5,14` | `` vocabulary and the `append_entry` call all stay in `SKILL.md` § Phase 3 — `` / `` Pattern your new entries on these, not the bare template. `` | STALE after the design: the examples use the F-N entry shape (Observed, Severity, Category) | OURS |
| 23 | `reconnaissance/references/tool-friction-routing.md:46-47` | `` In that project a tool friction takes an `F-N` entry, as before. `` | STALE after the design (and "as before" is a history word) | OURS |
| 24 | `reconnaissance/references/{reconnaissance-patterns-template.md:7,21,56-60,80-98,127; patterns-tracker.md:14-45,68,77}` | the R-N patterns ledger: `` doc(action="append_entry", id=tracker_id, id_prefix=prefix, `` ... `` Search the catalog for an existing ledger `` | STALE in principle (a flat ledger), but no box template exists for it (section 4, D-4) | E6B (L7, L20, L37, L44-45, L68, L80-98, L149) |
| 25 | `tracker-hygiene/SKILL.md:18, 20, 37-65, 103, 108-126, 181-183, 197, 199, 219, 397-409, 448-464` | catalog states: `` librarian catalog, `doc(action="list_stale")` ``, the precondition gate, `` `librarian(action="reindex")` ``, `augment` restore, `doc(move)`, `link` | TRUE for this cut (they describe the catalog, which stays) | E6B |
| 26 | `tracker-hygiene/SKILL.md:3, 161-171, 200, 236-296, 412-438, 476-484`; `references/tracker-hygiene-log-template.md:143-147`; `hooks/session-start.mjs:235-250`; `codescout-companion/README.md:424` | the flat model: `*session-log*.md` decay detector D10, `tracker-hygiene-log.md` with `next-sweep-due:` frontmatter, HY-N via `` doc(action="append_entry", id="<ledger artifact id>", id_prefix="HY", ``, the banner that reads that file | STALE in principle (flat model); waits for D-3 | BOTH-DIFFERENT for L412-438 and `template:143-147` (E6B lists `:413-428`, `:413-432`); OURS for the rest |
| 27 | `spec-drift/SKILL.md:14, 17-23, 68, 71`; `spec-drift.test.sh:2-3, 24` | `` a catalog id ``, `` doc(action="event_create", id="<spec-artifact-id>", ``, `` Read back with `doc(action="event_list", ... `` | TRUE for this cut: the skill records a verdict on a spec; no tracker word occurs in it (grep) | E6B |
| 28 | `migrating-trackers/SKILL.md:21-23` | `` | every `*-session-log` (for example `foo-session-log.md`) | the `reconnaissance` skill copies its template to `docs/trackers/<topic>-session-log.md` and appends to it | `` and the rows for `reconnaissance-patterns`, `tracker-hygiene-log` | STALE after the design: when reconnaissance writes a box, a flat `*-session-log` has no writer and may migrate | OURS (also `migrating-trackers.test.sh:34`, which pins the needles `'tracker-hygiene-log' '-session-log'`) |
| 29 | `migrating-trackers/SKILL.md:3` | `` Use when a flat tracker file (docs/trackers/<name>.md with many records) should become a lifecycle collection ... `` | TRUE: `references/mapping.md:60,97` offers `lifecycle = "ledgers"`, `streams`, `temp`, so the result is a box | none |
| 30 | `CLAUDE.md:337-371` (Session Passover) | `` doc(action="create", kind="tracker", tags=["passover"], topic="<thread>", ... rel_path="docs/trackers/passover-<topic>-YYYY-MM-DD.md", body=…) `` and the `find kind="tracker"` discovery query, the `session-log` positive control (L361), the `doc(move)` consume step | STALE in principle (flat file under `docs/trackers/`); waits for D-4 | OURS |
| 31 | `buddy/skills/codescout-pika/SKILL.md:122-131, 306-308` | `` `docs/trackers/codescout-usage-frictions.md` — observed tool-misuse violations (U-N entries). `` `` Always allocate the next ID (`U-7`, `H-3`, ...). `` | STALE in principle (flat files with allocated ids); waits for D-4 | OURS |
| 32 | `sdd/commands/sdd-init.md:35-37` | `` rel_path="docs/trackers/constitution.md" `` ... `` augment={"prompt": "Rules the agent must follow. Add rules with append_entry; ``| STALE in principle (flat augmented tracker); waits for D-4 | OURS |
| 33 | `buddy/skills/planning-crane/SKILL.md:4` | `` inject_trackers: ["docs/trackers/active-plan.md"] `` | TRUE for now: a path to a flat file; moves when `active-plan` migrates | OURS (no edit now) |
| 34 | tests coupled to rows 17-21: `tests/test-recon-skill-split.sh:106` (`for marker in 'append_entry' 'Severity rubric' 'Status vocabulary' 'recon_count.py'`), `:50-58` (core cap 14,056 B; `SKILL.md` is 14,049 B), `tests/lib/skill_call_legality.py:167-171,544` (extracts and runs the `append_entry` call of `SKILL.md`), `tests/recon_bootstrap_test.py:228` | the markers and extraction | STALE after the design | BOTH-DIFFERENT |
| 35 | citations of flat logs by token: `explore-project/SKILL.md:94,96`, `CLAUDE.md:83,407`, `hooks/detect.mjs:54`, `hooks/pre-tool-guard.test.sh:48,152`, `.codescout/memories/development-commands.md:37` | `` `subagent-bootstrap-session-log:F-8` `` | HISTORY: citations of dated entries; the old token stays a heading inside a migrated entry | none |

Tally of the 35 rows (section 6): STALE 24 (9 fixable now, 15 after D-1 to D-5), TRUE 6, HISTORY 5.

### 1.2 Replacement texts for the rows that need no design answer

**Row 1** (`tracker-hygiene/SKILL.md:16`):
```
| **Convention** | The local dialect: status vocabularies, archive dir, index format | `CONVENTIONS.md`, `TAXONOMY.md`, archive policy docs, the box readmes (`codescout box <key>` prints a box's statuses, fields and rules) |
```
Reason: the readme of a box holds its statuses and fields (`codescout box frictions` prints `kinds:`, `fields:`, `statuses:`, read this session).

**Row 2** (`tracker-hygiene/SKILL.md:234`): delete the line. Reason: the paragraph above it states the rule and the direction (L223-232), and `src/librarian/tools/link.rs` enforces it; no section is left to cite.

**Row 3** (`tracker-hygiene/SKILL.md:264`):
```
   grep for both. (Why a compacted ledger keeps its counter: `codescout:docs/manual/src/concepts/entry-citations.md` § The counter travels with the repo.)
```
Reason: that heading exists (L74); it holds the hazard the deleted section named (a compacted-then-archived ledger reissues `HY-1`).

**Row 4** (`tracker-hygiene/SKILL.md:321-322`):
```
historical record, not drift — the same rule `audit_doc_refs`' `archive_drop` already applies. Rewriting one falsifies the record to
```
Reason: `archive_drop` is in `src/librarian/tools/audit_doc_refs/{resolver,severity}.rs`; the guide carries no such rule.

**Row 5** (`tracker-hygiene/SKILL.md:295`): replace the clause
```
      Verify with `git grep -F '<old path>'` (no hit outside `docs/trackers/archive/**`) beside the control `git grep -F '<new path>'` (must hit): `audit_doc_refs` reports a moved path cited under `docs/trackers/**` at `Med`, so `--fail-on high` passes with the citation still stale. Also run a
```
and continue with `` `link_scan` report with no `CrossRepoToken` ... `` as in L295-297. Reason: `src/librarian/tools/audit_doc_refs/severity.rs:73-77` says a location drop for `docs/trackers/**` lands `Med`, and the old guide L82-88 said "the gate is silent by design; the grep is the check". The codescout runtime note `2026-11-23-follow-ups-of-the-tracker-conventions-cut-the-claude-plugins` open decision 3 asks whether `librarian.md` § Archiving / Moving Trackers restores that fact; the skill states it itself either way.

**Row 6** (`hooks/il3-deny-hook.test.sh:209-210`):
```
# The reported workflow, end to end: a bug file's `## Fix provenance` section (codescout
# docs/issues/_TEMPLATE.md) mandates recording a patch-id beside a fix SHA, and every spelling of it was refused.
```
Reason: `_TEMPLATE.md:140` reads "Write the SHA and patch-id as a `## Fix provenance` section".

**Row 7** (`INDEX.md:93-94`): drop the pointer.
```
- Every tracker's frontmatter carries `kind: tracker`, `status:` (`active` |
  `draft` | `archived` | `superseded`), and `title:`.
```
**Row 8** (`INDEX.md:97-98`): `` `entry_prefix:` — this is what guards it against direct hand-edits; see `codescout:docs/manual/src/concepts/entry-citations.md` § Ledgers, and entries that live in prose. `` (heading at L39 of that page; it shows the `entry_prefix` declaration).

**Row 9** (`INDEX.md:105-106`): `` (`F-3`, `T-12`) as `[[<file-stem>:F-3]]` per `get_guide("tracker-conventions")` § Citing. ``

## 2. DESIGN: where a reconnaissance F/W entry goes

### 2.1 What exists (all read or run this session)

- `reconnaissance/SKILL.md:74-105` writes to `docs/trackers/<topic>-session-log.md`: `cp <codescout-repo>/docs/templates/session-log.md` (14,405 B), then `doc(action="append_entry", id="<tracker artifact id>", id_prefix="F", anchor_heading=..., title=..., body=..., index_row=..., index_after_line=...)`. `docs/templates/session-log.md` declares `entry_prefix: [F, W]`.
- Plan drift is `F-N`, a win `W-N`, a tool friction goes to `codescout box frictions note` (`SKILL.md:76`, `references/tool-friction-routing.md`). That route already depends on a box and says what to do when the project has none (L43-47).
- The built-in template `worklog` (`src/cli/boxes/templates/worklog.md`, 1,258 B): `lifetime: stream`, `entry_kinds: friction, win, residual`, statuses `open`, `done` (terminal), `promoted` (terminal), `dropped` (terminal), `commit: new-entries`, `hot_cap: 12`, `stale_after: 30d`, `exit_when: every entry is terminal`. Entry template: `**What happened:**`, `**What I did:**`, `**Worth keeping:**`. Its body says a friction is "something that cost a failed call, a retry or a wrong turn" and a win is "a way of working that prevented a worse outcome. Say what would have happened without it." This is the session log under another name. The spec's sketch (`codescout box new worklog <key>`, `--kind friction|win`) matches it.
- `codescout box help add`: `codescout box <key> add [--title T] [--kind K] [--status S] [--text FIELD SOURCE] ...`; "a live entry with the same title refuses it, and a readme with commit: new-entries commits it". `tests/cli_box.rs:3444` runs `["capped","add","--title","Big","--text","body","-"]` with stdin and expects exit 0; `:3549` runs `add --title Rowed --kind residual --text body ...`.
- `codescout box new worklog <key> --title T` creates `docs/trackers/streams/<key>/readme.md` and prints the `git add` / `git commit` lines (`tests/cli_box.rs:1695-1730`).
- The companion SessionStart hook shows the hot view of every box whose readme declares `hot_cap` (`hooks/hot-view.mjs:1-9`), at most `MAX_COLLECTIONS = 8` (`:11`). Open entries of a worklog box reach the next session with no call. The old log needed a read.
- `close` and `end` print the git line and commit nothing (`codescout box help close`, `help end`). `end` moves a finished stream to `streams/archive/<key>` with entry keys unchanged, which is the D10 distill-then-archive step without a rename.

### 2.2 Recommendation (one) — superseded by the revision at the top of section 4

One work stream is one `worklog` stream box with the key `<topic>-session-log` (the 13 flat logs of this repo, the writer table of `migrating-trackers` and the existing citations all use that stem). The first entry makes the box once; every entry is then one `box add` call.

Core text of `reconnaissance/SKILL.md` Phase 3 (replaces L74 and L82-107; L76-80 stay, with `F-N` read as `--kind friction`):

```
Findings go to the work stream's box, a stream made from the `worklog` template. `codescout box` lists the boxes; `codescout box <key>` prints one box's rules and statuses.

**Topic naming.** Pick a topic from the work stream, not the seam: `bug-fix`, `auth-refactor`, `migration-2026-q2`. One topic is one box, key `<topic>-session-log`. If `codescout box` lists it, append. If not, make it once:

    codescout box new worklog <topic>-session-log --title "<topic> session log"

**One call per entry.**

    codescout box <topic>-session-log add --kind friction --title "<one line>" --text body - <<'EOF'
    **What happened:** ...
    **What I did:** ...
    **Worth keeping:** ...
    EOF

`--kind friction` is plan drift; `--kind win` is a pattern that prevented worse, and it names what would have happened without it. A title that a live entry holds is refused. The call files the entry, commits it and prints its key: cite it as `[[<key>]]` in the next subagent prompt and in the commit message. An entry ends with `codescout box <topic>-session-log close <entry> done|promoted|dropped --text reason -`; a promoted one names its destination in a `**Promoted to:**` line.
```

Phase 4 lines become `Recon: gap captured as [[<entry key>]] ...`. The `recon_count.py` paragraph says "Right after the `box add` call lands". `references/append-entry-anchoring.md`, `worked-examples.md` (F-N shape), and the Severity rubric and Status vocabulary paragraphs (L109-119) go; the box readme holds the statuses.

### 2.3 Turns and bytes, old call against new

| | old (flat, `append_entry`) | new (stream box) |
|---|---|---|
| calls for the first entry of a stream | 5: resolve `<codescout-repo>` (`claude mcp list`), `cp` the template (writes a 14,405 B file), `doc find` for the artifact id (the skill does not say how to get it), read `append-entry-anchoring.md` (5,383 B, "read it before your first entry"), `append_entry` | 2: `box new worklog`, `box add` |
| calls for each later entry | 1 (2 if the artifact id was lost) | 1 |
| skill bytes read | Phase 3 mechanics L82-108: 2,734 B, plus 5,383 B reference | 1,186 B (the draft block above, fences included, measured with `wc -c`) |
| guide bytes pushed on the first `append_entry` | 12,928 B (old guide, spec measurement); 1,021 B once the new guide is served | none (the box card is read once, `codescout box help add` on demand) |
| commits | none; the file edit waits for the agent | one per entry (`commit: new-entries`), by pathspec |
| next session | reads the log by hand | open entries show in the SessionStart hot view |

The new column is computed from the draft text and the verified test calls, not from a run of `add` on a worklog box (section 5).

### 2.4 IRON LAW weights

Pays: Simplicity (one model: the flat log, its counter, its index table, `entry_prefix` and 14 KB of template go; `references/append-entry-anchoring.md` goes), Token economy (about 8 KB of skill and reference text per first entry, plus the guide push), Few turns (5 calls to 2, then 1).
Costs: Known patterns (a plain markdown file an agent could open and edit becomes `codescout box` syntax, which only codescout has; `--kind` and `--text body -` are not guessable), and information (the F-N shape carried `Severity`, `Category` and a Wins Index with `Impact`, `Pattern`, `Counterfactual`; the worklog has none of those columns, and `docs/evals/reconnaissance-output.md` may read them: not checked). The first cost is worth paying because the agent already runs `codescout box frictions note` in the same skill; the second is operator decision D-2.

### 2.5 Rejected

- **Keep the flat file and `append_entry` until the machinery is removed.** Two models in one skill, against the spec's decision 2, and E6b spends Task 8-13 effort on the allocator of a path that ends. Kept only as the interim fallback (2.6).
- **`codescout box frictions note` for plan drift and wins.** The `frictions` box is a codescout-repository box (`codescout box` of this repo lists it); another project has none (the skill's own fallback says so), `note` requires `--tool`, and a win is not a friction.
- **The root ledger `runtime` (`codescout box add`).** It takes what no box takes, with kinds `note` and `decision`, has no per-stream end and mixes topics.
- **One box per project, not per topic.** One fewer `box new`, but `box end` needs every entry terminal, so the box never ends; the D10 decay policy and the per-topic citations (`<topic>-session-log:F-3`) lose their unit.
- **`commit: batched` for session logs.** Fewer commits (the companion's `box-flush-stop.mjs` flushes at turn end), but a batched box keeps the worktree refusal (`5c91e69a2` message: "batched boxes keep the refusal"), and SDD sessions log from worktrees. Operator decision D-1.

### 2.6 What the box machinery cannot yet hold, and the interim

1. **A linked worktree.** `codescout box help` card: "A linked worktree refuses writes unless opted in (derived index) and unbatched." The refusal reads `NOT DONE — ... linked worktree of the main checkout <main>: ...`, exit 2 (`src/cli/boxes/end.rs:1049-1053`, `write/rewrite.rs:1317-1321` tests). `claude-plugins` is not opted in, so a worktree session of this repo cannot log until it opts in. The spec's open question 3 is answered for opted-in checkouts only.
2. **The released binary.** `docs/manual/src/concepts/tracker-migration.md` calls the `trackers` commands unreleased; this session's `codescout --version` is 0.15.0 for both the self-bin and the cargo-bin, so the version does not tell whether `add` and the worktree lift are in the installed build. `codescout box help` of the self-bin lists `add`; R7 is in `experiments` but I did not check the build's commit.
3. **The R-N patterns ledger, the hygiene log, passovers.** No built-in template fits them (`codescout box new` lists `adr`, `issues`, `runtime`, `worklog`); a repository adds one as `.codescout/templates/<name>.md`, which a plugin skill cannot install. D-3 and D-4.

Interim text, for a project whose session log is still a flat file or whose session is in a worktree that cannot write: move L82-107 and L109-119 verbatim into `references/flat-session-log.md` (E6B edits that file for the derived allocator, once), and in the core add one sentence: "A project whose `<topic>-session-log` is still a flat file takes its entries by the call in `references/flat-session-log.md`; `migrating-trackers` moves it." The core then shrinks by about 1.5 KB, which keeps `test-recon-skill-split.sh` under its cap. The reference is deleted when the last flat log has migrated.

## 3. Order of work for the claude-plugins session

**Mechanical, no decision, one commit (OURS):** rows 1-9 (replacement texts in 1.2). After them run `tests/test-subagent-guidance.sh`, `hooks/il3-deny-hook.test.sh`, and `git grep -n 'get_guide("tracker-conventions")' -- codescout-companion docs/trackers/INDEX.md` (expect no hit; the grep must also be run with a pattern that finds the new text, for example `grep -c 'box readmes' codescout-companion/skills/tracker-hygiene/SKILL.md`, which must return 1).

**Waits for D-1 and D-2, then one commit:** rows 16-23 and 34 (reconnaissance). Edit the tests in the same commit: `test-recon-skill-split.sh:106` (markers become `codescout box`, `recon_count.py`), `tests/lib/skill_call_legality.py:167-171,544` (the `append_entry` call now lives in `references/flat-session-log.md`), `recon_bootstrap_test.py:228` stays (it reads the R-N template). Row 28 (`migrating-trackers` writer table, test `:34`) in the same release, after the reconnaissance commit.

**E6b session's:** rows 25 and 27 (tracker-hygiene catalog lines, spec-drift `:71` read-back and `spec-drift.test.sh:24`), rows 21 and 24 (reindex and allocator wording) except as below. To keep one edit per line: the E6b session does not touch reconnaissance L74-105, L121, `append-entry-anchoring.md`, tracker-hygiene L413-432 or `tracker-hygiene-log-template.md:143-147` until the claude-plugins session has decided rows 17 and 26; if the flat fallback reference exists, it applies its Task 13 wording there.

**Waits for D-3, D-4, D-5:** rows 24, 26, 30, 31, 32 (R-N ledger, hygiene log and its banner, passover, pika, sdd-init).

## 4. Operator decisions

**Revised 2026-11-23 (operator): one `recon` box per repository, created by the skill at its first run.** This replaces the per-topic `<topic>-session-log` boxes of section 2.2 and drops D-5. It is not a codescout default box and needs no codescout change.

- **Create (first run only).** The skill runs `codescout box` and, when it does not list `recon`, makes it from the built-in `worklog` template: `codescout box new worklog recon --title "Reconnaissance log" --exit-when "the repository stops using reconnaissance"`, then the commit lines the command prints. In a linked worktree it passes `--project <main checkout>` (the first line of `git worktree list`): `box new` is NOT refused in a worktree, it writes the box into the worktree where the main checkout cannot see it (friction filed in the `frictions` box of codescout).
- **Entry.** `codescout box recon add --kind friction|win --title "<topic>: <one line>" --text body - <<'EOF'` with `**What happened:**`, `**What I did:**`, `**Worth keeping:**`. The title starts with the work-stream topic, because the worklog template has no `topics` field. In a linked worktree `add` and `close` are refused, and the refusal prints `codescout box --project <main> recon add …` with a literal ellipsis: the whole call repeats with `--project <main>` before the key. `close` prints its git line and commits nothing; under `--project` that line has no `-C <main>`, so from a worktree the skill commits with `git -C <main>` (friction filed in the `frictions` box).
- **Verified in a scratch repo with a linked worktree (2026-11-23):** `box new --project <main> worklog recon ...` from the worktree writes the readme in main and prints `git -C <main> add ...`; `add` from the worktree with `--project <main>` writes and commits in main; with every entry `done`, `box recon check` reports no findings and a new `add` still works; `end` refuses while one entry is open and names it. The stream stays open until someone runs `end`.
- **Open detail.** The worklog readme body says "The log of one work stream. It ends: when every entry is terminal, the stream is archived whole." The box owns its readme after creation, so the skill may edit it with `codescout box edit`, or the text stays slightly wrong. Not decided.

Unchanged: D-1 commit mode `new-entries`, D-2 drop the columns, D-3 and D-4 reconnaissance only. D-5 (opt in to the derived index) is dropped.

**Decided 2026-11-23.**

- **D-1: `new-entries`.** Each session log is a per-topic `worklog` stream box with `commit: new-entries`. The operator first chose `batched`, then changed it: a batched box keeps the worktree refusal on an opted-in checkout (`5c91e69a2`; the `codescout box help` card), and SDD sessions log from worktrees.
- **D-2: drop the columns.** `Severity`, `Category`, `Impact` and the Wins Index go. Entries use the worklog fields (`What happened`, `What I did`, `Worth keeping`). The same change updates the three scenario fixtures under `buddy/tests/reconnaissance-eval/` (`instrument/green-report-control`, `precision/no-decision-edit`, `seam-contact/gap-capture`) and `tracker-hygiene/SKILL.md:256`. `docs/evals/reconnaissance-output.md` and `reconnaissance-trigger.md` contain no `Severity` or `Category` text (grep).
- **D-3 and D-4: reconnaissance only.** tracker-hygiene (hygiene log, banner, D10), passovers, pika's U-N and H-N files, the sdd-init constitution and the R-N patterns ledger stay flat in this release. Each moves when a box template for it exists.
- **D-5: opt in first. Premise refuted; dropped, the operator confirmed 2026-11-24.** The operator chose it because a worktree session cannot log without it. A scratch run on 2026-11-23 shows it can: from a linked worktree, `codescout box demo-session-log add …` is refused (exit 2) with the remedy in the message, and `codescout box --project <main> demo-session-log add --kind friction --title … --text body -` exits 0, writes the entry in the main checkout and commits it there (`commit: new-entries` worklog box, no opt-in). The opt-in also costs a machine-wide stop of every codescout process (`cutover plan` itself refuses while another process holds the old catalog) and writes about 778 events and 289 links of 416 claude-plugins documents into committed files, and it helps only worktrees of that one repository, while reconnaissance runs in every repository.

Order of work: (1) the reconnaissance text names the `--project <main>` route for a linked worktree (verified, see D-5); (2) the reconnaissance change with its tests and the three fixtures, in one commit; (3) `migrating-trackers` row 28 after it; (4) the E6b session's rows. The decisions below are the question text as asked.


- **D-1.** Per-topic `worklog` stream with `commit: new-entries` (recommended), or `batched`? `new-entries` commits each entry and works in an opted-in worktree; `batched` cuts commits and refuses in every worktree.
- **D-2.** Drop `Severity`, `Category`, `Impact` and the Wins Index (recommended), or add a body line to the worklog entry template? The `reconnaissance-output` eval and `recon-patterns` evidence rows may read them; `docs/evals/reconnaissance-output.md` was not read.
- **D-3.** Hygiene redesign: the spec's sketch says detectors become `codescout box check` per box and the cadence moves into a hygiene box readme. `box check` today reports findings per box and box candidates at the root (`codescout box check` returned "no findings" here); it has no D1-D5 or D10 equivalent verified. Decide whether the skill is redesigned in this release or keeps the flat model until migration. The hot view caps at 8 collections: 13 flat session logs as 13 boxes would not all show.
- **D-4.** Passovers, the R-N ledger, pika's U-N and H-N files, the sdd-init constitution: each needs a box template of its own (`.codescout/templates/<name>.md`) or leaves `docs/trackers/` (spec D2). No template ships for a ledger of patterns.
- **D-5.** Opt `claude-plugins` in to the derived index so worktree sessions can log? Without it row 17's new text fails in a worktree.

## 5. Not verified

- **RESOLVED 2026-11-23 (scratch run, see D-5): a real `box add` on a `worklog` box.** A scratch repo under the scratchpad was refused (`NOT DONE — refusing to write an artifact rooted under the system temp dir`), and I may not write in either repo. The call shape rests on `tests/cli_box.rs:3444,3549` and `box help add`, not on a run. The scratch repo was deleted.
- **Which build holds `add` and R7.** `5c91e69a2` is an ancestor of `experiments`; whether the installed binary (self-bin `df0e72e5e42bba4c8b2b339836bb844e`, 0.15.0) was built after it is not checked.
- **RESOLVED 2026-11-23: `codescout box --project <main> <key> add` from a worktree** works for a `commit: new-entries` box. Not run: a `batched` box, and a worktree of a repository that has opted in.
- **Whether the plugin's worktree guard blocks the commit that `add` makes**, and whether `add` commits an entry while the box's `readme.md` is still uncommitted.
- **`docs/evals/reconnaissance-output.md`, `reconnaissance-trigger.md`** (codescout repo): not read; they may cite F-N shape and the Severity rubric.
- **`codescout-companion/skills/migrating-trackers/references/recovery.md` and `mapping.md`** were grepped, not read in full; `mapping.md:60,97` shows the lifecycle choice.
- **Other consumers of `docs/trackers/*-session-log.md` paths** outside git-tracked text (statusline, `.buddy/`, buddy scripts: `buddy/scripts/*.py`, `buddy/tests/*`) were counted by `git grep -c` but not read; buddy tests mention `append_entry` in 26 places (`test_narrative.py`) for an unrelated `append_entry` helper, not checked.
- **The E6b scouts' own claims** (catalog lines) were matched against current line numbers only; the code claims in them were not re-verified.
- **Hot view with more than 8 boxes**: read from `hot-view.mjs:11`, not run.

## 6. Tally

Counted by hand over the 35 rows of 1.1 (a script split on `|` failed on cells that quote a pipe), then summed to 35.

- Verdict: STALE 24 (rows 1-9, 16-24, 26, 28, 30-32, 34), TRUE 6 (10, 11, 25, 27, 29, 33), HISTORY 5 (12-15, 35).
- Owner: OURS 21 (rows 1-11, 16, 18, 20, 22, 23, 28, 30-33), E6B 3 (24, 25, 27), BOTH-DIFFERENT 5 (17, 19, 21, 26, 34), none 6 (12-15, 29, 35). Row 26 is BOTH-DIFFERENT for L412-438 and OURS for the rest.
- Of the 24 STALE rows, 9 (rows 1-9) are fixable with the texts in 1.2; 15 wait for D-1 to D-5.
