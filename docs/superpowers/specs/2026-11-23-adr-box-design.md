---
id: '9374133a8f8e9edc'
kind: spec
status: draft
title: 'ADR box: a repository template for a self-healing ledger of decisions, and the migration of docs/adrs: design'
anchors:
- docs/boxes/knowledge/adr/scripts/check.py#findings sha256:12df1a8038ceb3f32ea304f16ab036775f012306e9f3ab4b109b63cfea8f22da
- docs/boxes/knowledge/adr/scripts/check.py#_anchor_findings sha256:c885f3a8945cf4425f489c9439f1cfa6dc1118035de4e851ea83d1b4d73c9c17
- docs/boxes/knowledge/adr/scripts/heal.py sha256:b75c3c9416b3fedb37051e1b0f7b23480b78239b8ea9fd452bf1022ced705d3a
- src/librarian/lifecycle/schema.rs#StatusClass/needs_revisit sha256:8627593aa80d3d67709fbcb8f6db08820f0be4926a429559515a370b315b541d
---

# ADR box: design

> Note (2026-12-09): a bare name in `codescout box new <template> <name>` now makes the collection in the template's default box, and `box new` takes `<box>/<collection>`; see `2026-12-09-box-default-layout-design.md`. The text below records the earlier rule.

## Intent

Architecture decisions go into a box, `adr`, one entry per decision. The box manages the life of each decision: from proposal to accepted, then amended, superseded or dropped. It finds its own defects, and it repairs a defect only when the repair has exactly one correct reading. The box comes from a repository template, `.codescout/templates/adr.md`, so that the template can move to the built-in set later.

Why: `docs/adrs/` holds 22 ADRs with no lifecycle and no anchors. A classification on 2026-11-23 against the code found:

- six frontmatter statuses that the code contradicts (four "proposed" or "draft" that are built, one "proposed" that is half built and half declined, one "proposed" that was executed);
- two ADRs of 2026-09-14 that contradict each other on where the dead-id control runs;
- three ADRs that are working laws, not decisions about code;
- two ADRs that hold for a narrower scope than their title says;
- five ADRs with amendments in free prose.

Nothing reported any of this. The box makes each of these visible to `check`.

## Operator decisions (2026-11-23)

- Approach A: a ledger template with its own verbs, `check.py` and `heal.py`.
- A repository template now. It moves to `src/cli/boxes/templates/` later.
- Self-healing means: the box finds every defect itself, repairs a defect only when the repair has exactly one correct reading, and reports each repair. Everything else it reports and leaves to a person. This is the rule of the 2026-07-10 repair-and-continue ADR applied to the box.
- The box design as played back, with the five gaps of the ADR test closed (symbol anchors, amendments, scope, premises as `Rests on`, no citation rewrite in `heal`).
- Migrate the ADRs that should be migrated, remove the rest, and so clean up `docs/adrs/`.
- The old ADRs are rewritten into the entry skeleton, not carried verbatim.

## Goals

1. A template `.codescout/templates/adr.md` that makes a ledger box of decisions with `codescout box new adr adr --title "Architecture decisions"`.
2. The core verbs `decisions`, `timeline`, `supersede` and `reaffirm` work on it with no change to the core.
3. `codescout box adr check` reports every defect in the list below.
4. `codescout box adr heal` applies the repairs in the list below and prints each one.
5. `docs/adrs/` is empty and removed. Each ADR is an entry, a convention, or deleted, as the migration table says.
6. Every live citation of a `docs/adrs/` path points at its new home.

## Non-goals

- No change to the behaviour of the Rust core (the box verbs, the door, the lifecycle reader). If a goal needs one, the plan stops and asks (see Constraints). Rust comments, test messages and test path lists that cite `docs/adrs/` are citations, and the migration repoints them: about 45 Rust files, among them `tests/feature_lanes.rs:714`, `tests/inline_gates.rs`, `tests/issue_clusters.rs` and `crates/codescout-embed/src/remote.rs`. `src/prompts/mod.rs::reader_docs_contain_no_retired_call_forms` lists `"docs/adrs"` in `ROOTS` and asserts that each root holds a `.md` file: the migration replaces that root with `docs/trackers/ledgers/adr`, unless a root already covers it, so the scan still reads the decisions (builder's call, the design's intent).
- No built-in template now.
- The librarian `adr` kind stays. Other repositories may use it.
- Recorded evidence is not changed (see Citations).

## Anti-goals

- A `heal` that rewrites a judgment: it never closes, reaffirms, supersedes or rewrites the text of a decision.
- An anchor scheme that makes decisions `suspect` so often that people reaffirm without reading.
- Statuses that the core reads differently from the readme.

## Constraints (verified 2026-11-23)

- The core counts a decision as in force for every status except `superseded` and `dropped` (`src/librarian/lifecycle/timeline/mod.rs:39`, `in_force`). The core reads only entries with `entry_kind: decision`.
- `decisions` is a core verb name, and every core verb name is a reserved box key. The box key is `adr`; no tracked file has that key today.
- `codescout box new` puts a ledger in `docs/trackers/ledgers/<key>/`.
- `add --anchor` takes `path`, `path#symbol` or `doc.md#heading` (`src/cli/boxes/core.rs:34`, `src/cli/boxes/write.rs:214`). The anchors are a frontmatter list of `<target> sha256:<hash>`.
- The core reads `**Rests on:** [[key]]` and reports a decision `suspect` when the target ends or is suspect (`Reason::RestsOnEnded`, `src/cli/boxes/timeline.rs:358`).
- The Python helper `codescout.box` has `add`, `now`, `edit` and `close`, and no `reaffirm` or `supersede` (`src/cli/py/codescout.py:569-649`). `codescout.run(*argv)` runs any `codescout` command and is allowed by `tests/test_box_verbs_write_only_through_the_door.py`, which bans `subprocess`, `shutil` and file writes.
- A verb writes only through the door. A verb needs a test file `tests/test_box_adr_<verb>.py` (`tests/test_box_verbs_have_tests.py`).
- `.codescout/templates` is already excluded in `key-space.toml`.
- A template holds the readme only. The verbs live in `.codescout/scripts/adr/` and do not move with the template. When the template becomes built-in, the verbs stay repository verbs until the horizon idea "a box template is a readme schema and a list of verb names" is built.
- `bugs/import.py` gives an entry a key dated today and a new id. So a plain `add` gives a migrated ADR today's date as `created`.
- File sizes that drive the anchor rule: `src/tools/core/types.rs` 2,466 lines with 10 commits from 2026-10-23 to 2026-11-23; `src/server.rs` 19,933 lines; `src/librarian/catalog/augmentation.rs` 7,943 lines. Four ADRs rest on `types.rs`.

## Approaches

- **A, chosen:** the template plus two verbs. Detection and one-reading repair, at the cost of two Python verbs with tests.
- **B, rejected:** the template only. The core gives `fresh` and `suspect` with no new code, but nothing repairs and the defects of the list below are not found.
- **C, rejected:** keep `docs/adrs/` and add anchors to the librarian `adr` kind. It keeps the folder that the operator wants cleaned up.

## The template

Frontmatter (the builder settles the exact YAML against `src/cli/boxes/templates.rs::parse`):

- `lifetime: ledger`, `singleton: false`, a one-line `summary`.
- `entry_kinds: [decision, proposal]`.
- `statuses`: `proposed: deferred`, `accepted: open`, `adopted: terminal`, `superseded: terminal`, `dropped: terminal`. `initial_status: accepted`. A proposal is filed with `--status proposed`.
- `fields`: `confidence` (enum `high`, `medium`, `low`), `source` (scalar). `revisit_by` is a reserved entry key (`src/librarian/lifecycle/entry.rs::RESERVED`), so the template does not declare it; entries use the built-in key.
- `commit: new-entries`, `key_style: dated`, a `hot_cap`.
- Template frontmatter refuses unknown keys, so the line limit of finding 3 lives in the readme body (a line such as `Anchor line limit: 500.`) and `check.py` reads it there.

Readme body, repository-neutral (it ships to other repositories later). `check` flags a readme body over 2,000 bytes (`README_BODY_BUDGET`, `src/cli/boxes/check.rs`), so the readme holds the rules and the skeleton only. The full lists of findings and repairs live in the docstrings of `check.py` and `heal.py`, which `codescout box adr` prints, and the readme names the two verbs in one line.

- **What goes here:** a decision about the system, with its alternatives and what it costs. Not here: a working law for agents or reviewers (it goes to the repository's conventions), a bug, an idea not decided.
- **Kinds and statuses:** a `decision` is `accepted`, then `superseded` (another decision replaces it, through `supersede`) or `dropped` (withdrawn with no successor, the body says why). A `proposal` is `proposed`, then `adopted` (a decision was filed; the proposal names it with `**Adopted as:** [[key]]`) or `dropped`. A proposal needs `revisit_by`.
- **Anchors:** every `accepted` decision that the code implements has anchors. In a file above the line limit (see Check), anchor the symbol, `path#symbol`, not the file. An `accepted` decision with no anchors reads as "decided, not built".
- **Premises:** a premise that is itself an entry of a box is a `**Rests on:** [[key]]` line, so the core sees it end.
- **Amendments:** a change that keeps the decision in force is a dated paragraph under `## Amendments`, with the reason. The author adds the heading with `edit` when the first amendment comes, then re-sets the anchors with `reaffirm --anchor`. (`reaffirm --text` writes to `## Reaffirmed`, which is a different record: a check that the decision still holds.) A change that replaces the decision is a `supersede`.
- **Not built on purpose:** a decision not to build something, or a decision that no code implements, has the line `**Unanchored:** <why>`. Finding 2 skips it.
- **Self-healing:** one line that names `check` and `heal` and says that their docstrings list what they find and repair.

Entry skeleton. The core cuts the readme's `## Entry template` section at the next `## ` heading, so the skeleton has no `##` headings; `## Amendments` is added when needed, and the core adds `## Relations`.

```
**Decision:** one sentence.

**Scope:** what the decision covers, and what it does not.

**Context:** the constraints and drivers, dated.

**Alternatives considered:** each with why it lost.

**Consequences:** now easier; now harder.

**Change scenarios absorbed:** the named future changes this protects against.

**Revisit-when:** the trigger. A premise that is an entry is a Rests on line instead.

**Evidence:** the path:line or symbol that implements it, as of the date.
```

`confidence` and `revisit_by` are fields, not body lines. The basis of the confidence (what was measured, what was inferred, what would falsify it) may follow as a `**Confidence basis:**` paragraph.

A `proposal` adds two lines after `**Decision:**`, because a proposal waits for evidence:

```
**Experiments:** each experiment that decides it, with its instrument.

**Decides when:** the pass rule, fixed before the run (for example "the first build after a lessee change takes 60 s or less").
```

When the experiment has run, the proposal closes as `adopted` with a new `decision` entry, or as `dropped` with the result.

## Check (`.codescout/scripts/adr/check.py`)

It runs after the core `check`. Each finding names the entry and the remedy. Exit 1 on findings.

1. A `decision` with status `proposed` or `adopted`, or a `proposal` with status `accepted` or `superseded`.
2. An `accepted` decision with no anchors and no `**Unanchored:** <why>` line. (Report as "decided, not built": a finding, so that the list shrinks to the truly unbuilt. A decision not to build something carries the line and is skipped, so a clean box exits 0.)
3. A whole-file anchor on a file above the line limit. Default 500 lines; the readme may set another value.
4. A `proposal` with no `revisit_by`, or with a `revisit_by` in the past. An `accepted` decision with a `revisit_by` in the past.
5. A decision with no `**Scope:**` line.
6. A whole-file anchor whose path does not exist and whose recorded hash matches exactly one tracked file at another path (`heal` can repair it), or matches none (a person must re-anchor). Symbol and heading anchors are out of scope for this finding: their hash comes from the Rust tree-sitter cut (`src/librarian/lifecycle/anchor.rs::symbol_text`), which Python cannot reproduce, and the core already reports a symbol that is gone as `suspect` (`anchor_gone`). A symbol that moved to another file is a `suspect` decision for a person to re-anchor.
7. A `superseded` decision with no `**Superseded by:**` link, where the timeline names exactly one successor (`heal` can repair it), or names none.
8. A tracked file outside recorded evidence that cites a `superseded` or `dropped` decision by path or key. Report only.
9. A tracked file outside recorded evidence that cites one of the exact paths that `docs/adrs/` held (the files of the migration table, a fixed list in the verb). Report only. Code that names the folder itself is not a citation and is not reported: the `**/docs/adrs/*.md` globs of `src/librarian/classify.rs` and `src/librarian/mod.rs`, which the librarian `adr` kind keeps, test fixtures in `src/librarian/derived/build.rs` and `src/librarian/tools/audit_doc_refs/resolver.rs`, and the needle list in `src/prompts/mod.rs`. (This finding is how the migration is checked, and it stays as a guard.)
10. Two decisions in force that share an anchor target. A note for review, not a defect: it does not set exit 1.

"Recorded evidence" is raw captured data, and it is one list of path prefixes and suffixes in the verb: `docs/evals/data/` files other than Markdown, `docs/research/evidence/`, `docs/trackers/ecc-integration/evidence/`, `.codescout/audit/`, any `*.jsonl`, and `CHANGELOG.md`. Archives, closed bugs, done plans and session logs are not evidence: the repository repoints a path citation in them, as commit `7a8154891` did for the 60 bugs that moved into the bugs box (it changed archived bugs, done plans and one eval brief, and no `.jsonl`).

## Heal (`.codescout/scripts/adr/heal.py`)

It applies only these repairs, prints one line per repair (`healed <entry>: <what>`), and prints `nothing to heal` when there are none:

1. **A moved anchor (finding 6, one match, whole-file anchors only):** replace the path of the anchor with the one tracked file whose hash equals the recorded hash. The hash stays the same. No `confirmed` event goes into the log, because no person judged the decision. Because large files take symbol anchors, this repair fires mostly for small files; that is expected.
2. **A missing successor link (finding 7, one successor):** write the `**Superseded by:** [[key]]` line that the timeline already implies.

Everything else is report-only. `heal --dry-run` prints what it would do and writes nothing.

`heal` writes through the door. The builder verifies how to rewrite the `anchors` frontmatter list through `codescout.doc.update` without a `confirmed` log item. If the door cannot do that, `heal` does repair 2 only, repair 1 becomes report-only, and the plan records the missing door capability as a horizon idea. The plan does not add a Rust change for it without asking the operator.

## Migration of `docs/adrs/`

Every rewritten entry follows the skeleton. Its status and scope come from the code as of 2026-11-23, not from the old frontmatter. Its body starts the `**Context:**` with the original date ("Decided 2026-07-10."). It keeps the original reasoning that still holds, the amendments as dated paragraphs under `## Amendments`, and the parts that no longer hold as one paragraph that says what changed and when. The classification evidence (paths and lines, per ADR) is the appendix of this design. It is the starting point for `**Evidence:**` and for the anchors. A subagent made it on 2026-11-23, and five of its claims were re-checked at the bytes (the default features at `Cargo.toml:209`, `EmbedderHttp` at `src/retrieval/embedder.rs:151`, no `faketime` in code, the tracker-state ADR still `draft`, the event-time-guard ADR line 82). The rest is unverified, so the builder re-verifies each claim when it writes the entry. The 2026-11-23 build-cache ADR is not in it; the builder reads that one directly.

| Old ADR (2026-…) | Fate | Notes |
|---|---|---|
| 05-13 semantic-anchors-qdrant-payload | entry | Scope: the memory record, for each `SemanticMemoryStore` backend; the title no longer names Qdrant. |
| 06-11 kotlin-lsp-upgrade-decoupled-from-sharing | delete | Executed; the launcher is outside the repository. |
| 06-11 mux-single-owner-invariant | entry | Accepted and built (S1-S3). |
| 06-13 drop-name-collision-defect | entry | |
| 07-10 repair-and-continue-input-handling | entry | The 2026-09-10 amendment goes under `## Amendments`. |
| 07-20 artifact-vec-shared-catalog-boundary | entry | Scope: the sqlite-vec backend only. The `_v2` amendment. |
| 07-25 embedding-transport-boundary | entry, narrowed | Accepted: the query-prefix contracts in codescout-embed. The declined half (drop of `EmbedderHttp`, reqwest, rustls from the root crate; T9/T16 declined 2026-09-06) is the paragraph of what changed. |
| 08-27 negative-results-name-their-scope | entry | The most cited ADR. |
| 08-30 a-plausible-value-is-not-a-verification | convention | Into `docs/conventions/what-green-is-evidence-for.md` or `testing-discipline.md`; the builder checks what they already say. |
| 08-31 write-responses-name-the-path-they-wrote | entry | Three amendments. |
| 09-02 isolate-what-is-cheap-own-what-is-shared | entry, narrowed | Layers 1-3 hold. The rule "do not adopt per-session worktrees" no longer holds and goes in the paragraph of what changed. |
| 09-14 an-event-time-guard-cannot-own-a-state-invariant | merged entry | One entry with the id-keyed ADR. The control is `scripts/pre-commit-dead-artifact-ids.sh`, not CI. |
| 09-14 an-id-keyed-on-an-absolute-path-… | merged entry | Rests on the artifact-identity work: a `**Rests on:**` line if its spec or plan is an entry of a box, else `revisit_by` and `Revisit-when` naming the cutover. |
| 09-14 a-subagent-is-a-principal | entry | The 2026-11-04 amendment. |
| 09-14 state-the-property-not-the-snapshot | convention + small entry | The property rule goes to `docs/conventions/observer-blindness-long-form.md`. The ruling "do not build a claim-checker" is a small decision entry, unanchored. |
| 09-21 tracker-state-splits-by-recoverability-not-by-shape | delete | Never adopted; overtaken by the artifact-identity redesign and the lifecycle boxes. |
| 10-05 a-result-keeps-the-one-handle-its-tool-gave-it | entry | |
| 10-07 one-measure-of-the-delivered-response | entry | |
| 10-08 a-read-keeps-the-handle-it-reads-… | entry | |
| 10-16 a-rule-lives-where-the-agent-already-acts | convention | Into `docs/conventions/changing-an-enforcement-gate.md`, which already calls it "the principle". |
| 10-16 the-reasoning-for-a-class-member-… | entry | Scope: legacy `kind: bug` files only. A bug is filed: bugs-box entries are `kind: entry`, so the class-fit requirement never applies to them. |
| 11-08 local-embed-is-opt-in | entry | Fix the drift: `default` no longer lists `librarian`. |
| 11-23 the-gate-build-cache-is-limited-by-the-checkout | proposal | Added 2026-11-23 (`ac8e55de3`), after the classification. `proposed`; decided by experiment E5 with the pass rule "60 s or less on the default lane" (E4 took 140.7 s). Its `## Experiments` (E5-E7) and the rule fill `**Experiments:**` and `**Decides when:**`. `revisit_by` is set; the other revisit triggers (`trim-paths` stable, lessee-change share below 25%, crate split) go in `**Revisit-when:**`. It cites entries of the box `debug`. |

Result: 17 decision entries (15 plus the merged pair as one plus the claim-checker ruling), 1 proposal, 3 conventions, 2 deletions.

The ADRs are still being written. The migration lists `docs/adrs/` again when it starts and again before the commit that removes the folder, and every file found there takes a row of this table. After the folder is gone, `check` finding 9 reports any new `docs/adrs/` citation, and the readme of the box is where a new ADR goes.

`created` dates: the builder checks whether the door can set `created` to the original date. If it can, it does, so that `decisions --at` before 2026-11-23 sees them. If it cannot, the entries carry today's date and the original date stays in `**Context:**`; `decisions --at` is then blind before 2026-11-23, and the readme says so.

## Citations

- Live citations of a migrated ADR are repointed to the entry path, in every tracked file outside recorded evidence (the definition of Check): code comments and test messages, `CLAUDE.md` (§ Design Principles cites `2026-11-23-a-negative-result-names-the-scope-it-examined-and-stays`), `docs/conventions/`, `.codescout/memories/`, `.buddy/memory/`, specs and plans of any status, bugs open or closed, archives and trackers. About 165 tracked files outside `archive/` cite `docs/adrs/` today. Tools: `codescout box repoint` for catalog documents, `scripts/repoint_files.py` for other tracked files, dry run first.
- Citations of a promoted ADR point at the convention. A citation of a deleted ADR becomes the path with the note `(deleted; git log --all -- <path> finds it)`. It names no SHA, because `experiments` is rebased routinely and a SHA alone dies. Check finding 9 accepts that form.
- Recorded evidence is not changed. Its paths point at files that git history keeps.
- After the migration, `check` finding 9 is empty.
- `CLAUDE.md` has a byte budget (`claude_md_stays_within_its_byte_budget`); a repointed link must not exceed it.

## Testing

- `tests/test_box_adr_check.py` and `tests/test_box_adr_heal.py`. Each finding and each repair has a test that plants the defect and sees it reported or repaired, and a test that a clean box gives nothing. `heal` tests include: a hash that matches two files (no repair), and an anchor whose content changed (no repair, it is `suspect`).
- The template parses through `codescout box new` in a temporary repository.
- The gate (`./scripts/gate.sh`) before completion.

## Left to the builder

- The exact YAML of the template, the `hot_cap` value and the readme wording, within the rules above.
- How `check.py` reads entries (`codescout.doc.find_iter` or `codescout.hot_view`) and finds citations (`codescout.run("call", "grep"…)` or another read path allowed by the door test).
- The order of work. A sensible order: template and box, then `check.py`, then the migration (so finding 9 measures it), then `heal.py`.
- The text of the class-fit bug.
- Peer coordination before the commits that delete `docs/adrs/` (other sessions cite those paths): `session-bridge:coordinating-sessions`.

## As built (2026-11-23)

The build differs from the text above at these points.

**`proposed` is class `deferred`.** § The template says so already. The core requires `revisit_by` only on a status of class `blocked` or `deferred` (`StatusClass::needs_revisit`, `src/librarian/lifecycle/schema.rs:37`; the requirement at `src/librarian/lifecycle/entry.rs:362`), and `add` refuses it on any other class (`RevisitNotNeeded`, `src/librarian/lifecycle/write.rs:646`). As `open`, a proposal could not carry the date at all. So check F4 reports only a proposal with no `revisit_by`, and a passed date is left to the core's `revisit_due`. The core refuses `revisit_by` on an `accepted` decision, so the second sentence of Check item 4 is not checked.

**F9 is a pattern, not a fixed list.** `OLD_ADR` in `check.py` matches any path that ends in `adrs/<date>-<slug>.md`, relative links such as `../adrs/...` included, so it also finds a citation of an ADR that the migration table does not list. The folder globs `**/docs/adrs/*.md` do not match it. A path followed by `(deleted; git log --all -- <path> finds it)`, naming the same path, is accepted. `NOT_CITATIONS` lists the files that name such a path as data: the test fixture in `src/librarian/tools/audit_doc_refs/resolver.rs`, this spec, its plan, the tests of the check, recorded tool output in two archived bugs and one research note, three eval review runs, and the two eval documents whose `source:` fields `scripts/measure/judge.py` reads at a pinned SHA (`docs/evals/rule-tell-controls.md`, `docs/evals/rule-tell-detection.md`). Recorded evidence is never scanned, by the rule of § Check.

**The amendment rule keeps its reason.** The template and the readme say "a dated paragraph under `## Amendments`, with the reason", as § The template does. A byte trim had dropped the clause; the final fix wave restored it.

**Appendix item 21 miscounts.** It says 2 bugs-box entries carry `cluster/` tags. The true count is 0: no entry has a `tags:` key, and the 2 hits of `cluster/` are body text in `2026-11-22-edit-file-s-heading-grammar-was-reported-writing-to-the-main` and `2026-11-22-read-file-reportedly-returned-file-not-found-on-a-real`. The class-fit bug, `2026-11-23-the-class-fit-requirement-never-applies-to-bugs-box-entries`, records the 0. The appendix stays as written.

**`created` is the migration date.** The door cannot set `created`, so the 18 migrated entries carry 2026-11-23 as `created`; each entry's own date opens its `**Context:**` ("Decided 2026-07-10."). `decisions --at` before 2026-11-23 lists none of them (`codescout box adr decisions --at 2026-11-22`: 0 in force). The box readme said this until the final fix wave; the sentence moved here, so that the readme body is the template body with its title again.

**The build-cache ADR is a proposal.** Task 6 filed it (`34cda8a10`) from its text at commit `4cd546156`, its last change before `docs/adrs/` was removed: E8 measured (455 s against 660 s), E9 pending. Its key is `2026-11-23-the-gate-builds-at-one-constant-path-in-nested-namespaces-so`, and its `revisit_by` is 2026-12-07.

## Appendix: classification evidence of 2026-11-23

A subagent wrote this read-only classification of the 22 ADRs of `docs/adrs/`. That count leaves out the build-cache ADR of 2026-11-23. The five claims named under Migration were re-checked. Every other claim is unverified, and the builder re-checks it. Inbound counts are files that cite the ADR's stem, found with `git grep -l`: A is code (src, tests, crates, scripts); B is live guidance (CLAUDE.md, docs/conventions, prompts, memories); C is recorded material (eval data, archives, evidence, CHANGELOG); O is everything else.

1. **semantic-anchors.** The decision: anchors are a field on the memory record, not a separate table.
   - Evidence: `SemanticMemory.anchors` at `src/retrieval/memory_payload.rs:27,38`; `find_semantic_anchors` at `src/tools/memory/mod.rs:470`.
   - Drift: the store is now a trait (`SemanticMemoryStore`, `src/memory/semantic_store.rs:51`) with Qdrant and SQLite implementations.
   - Inbound 0/0/8/1.
2. **kotlin-lsp-upgrade.** Executed. `docs/issues/archive/2026-06-19-kotlin-lsp-uncapped-jvm-heap.md:404` records version 262.7569.0, and today `kotlin-lsp --version` reports 271.2085.0-EAP. No code uses faketime. Inbound 0/0/3/2.
3. **mux-single-owner.** Built.
   - S1: `reap_orphan_index_holder`, `src/lsp/manager.rs:377`, called at :1307.
   - S2: `process_group(0)` and `killpg`, `src/lsp/mux/process.rs:143,328`.
   - S3: the refusal at `manager.rs:1055-1075`, which cites the ADR.
   - Anchors: `src/lsp/manager.rs`, `src/lsp/mux/process.rs`, `src/lsp/mux/mod.rs`. Inbound 1/0/9/4.
4. **drop-name-collision.** `src/legibility/mod.rs:11,231`; the test `index_lane_does_not_flag_name_collisions` at :495. Inbound 1/0/14/6.
5. **repair-and-continue.**
   - Evidence: `PATH_PARAM_ALIASES` at `src/fs/mod.rs:460`; `repair_inverted_leaves` at `src/librarian/filter.rs:379`; the `corrections` field at `find.rs:1394`.
   - The 2026-09-10 amendment moved alias repair to `call_content` (`src/tools/core/types.rs:1829`).
   - The flexible-doors spec of 2026-11-20 extends the decision.
   - Inbound 6/2/14/10.
6. **artifact-vec.**
   - Amended to `artifact_vec_v2`: `rebuild_artifact_vec_v2_at_dim` and `LIBRARIAN_ARTIFACT_VEC_MIGRATE`, `src/librarian/indexer.rs:1366,1514`.
   - A follow-up is still open: the warning at `indexer.rs:1511` still says "every project sharing this catalog".
   - The default backend is Qdrant, one collection per project (`ArtifactBackend`, `src/librarian/artifact_store.rs:24`; commit 6f032dbd0, 2026-09-03), so the decision holds only for sqlite-vec.
   - Inbound 1/0/9/1.
7. **embedding-transport.**
   - Shipped: the query-prefix contracts (`crates/codescout-embed/src/remote.rs:116`).
   - Not done: `EmbedderHttp` with its own `reqwest::Client` is still at `src/retrieval/embedder.rs:151`, and reqwest and rustls are still at root `Cargo.toml:90,93`.
   - T9 and T16 were declined on 2026-09-06 (`docs/trackers/archive/resume-embedding-transport-stages-1-3.md:739`).
   - Inbound 2/0/14/6.
8. **negative-results.**
   - Evidence: `completeness_warning` (`src/tools/grep.rs:1687`, `symbols.rs:682`); `unsatisfiable_absolute_glob` (`grep.rs:1254`).
   - 11 code files cite it, and so does CLAUDE.md § Design Principles. Inbound 11/2/43/53.
9. **plausible-value.** A working law. No code and no live guidance cites it. The nearest homes are `docs/conventions/what-green-is-evidence-for.md` and `testing-discipline.md`; the overlap with them is unverified. Inbound 0/0/9/8.
10. **write-responses.** Shipped: `annotate_write_path` (`src/tools/core/types.rs:675,2046`) and `name_the_target` (`src/librarian/tools/artifact.rs:231`). Amendments of 10-16, 10-17 and 10-24. Inbound 2/0/7/2.
11. **isolate-what-is-cheap.** Three layers are built:
    - layer 1: the issue-clusters split (`scripts/pre-commit-ledger-counts.py:93`, `tests/issue_clusters.rs:136`);
    - layer 2: `scripts/post-index-change-stage-log.sh`;
    - layer 3: target slots (`scripts/with-slot.sh`, `slot-pool.sh`).

    The rule "do not adopt per-session worktrees" no longer matches practice. Inbound 2/0/7/1.
12. **event-time-guard.**
    - The state check, `audit_doc_refs` at High, is the control. `doc(move)`'s `inbound_id_citations` (`mv.rs:967`) is not.
    - The ADR says the cost "lands on whoever runs CI". Its sibling ADR says that CI cannot check ids.
    - The real control is `scripts/pre-commit-dead-artifact-ids.sh`, wired at `scripts/pre-commit-run.sh:212`.
    - Inbound 0/0/3/1.
13. **id-keyed.**
    - The dead-id guard runs only on a developer machine: `live_ids_or_disabled` (`audit_doc_refs/mod.rs:553`), `src/cli/audit_doc_refs.rs:71`, `ci.yml:220,1110`.
    - An amendment fixed its drift bug, `2026-10-16-artifact-id-adr-promises-full-fidelity`.
    - `artifact_id_from_abs` is at `src/librarian/ids.rs:17`. The artifact-identity cutover retires this premise; memory `artifact-identity-state` holds the progress.
    - Inbound 2/0/5/6.
14. **subagent-is-a-principal.** `PRINCIPAL_ARG_KEY` (`src/tools/session_key.rs:177`), stripped at `src/server.rs:1860-1866`. The rule that a fork counts as its parent was amended on 2026-11-04 as "not built this way". Inbound 4/1/16/11.
15. **state-the-property.** No claim-checker exists. Position 3 of `docs/conventions/observer-blindness-long-form.md` (about line 38) already holds the first half. Inbound 0/0/8/3.
16. **tracker-state-splits.** Not built. `src/librarian/augmentation_sidecar.rs:10-13` still leaves out params. The artifact-identity redesign and the lifecycle boxes overtook it. Inbound 0/0/8/4.
17. **result-keeps-handle.** `clip_prebuffered_envelope` (`src/tools/core/types.rs:194`), `CUT_FIELDS_KEY` (:121), `PREBUFFERED_FIELD_FLOOR` (:92), `elide_middle_bytes` (`src/util/text.rs:841`). Inbound 0/0/2/1.
18. **one-measure.** `src/tools/core/response_fit.rs` (`response_fits`, `response_room`, `body_alone_overflows`) and `delivered_len` (`types.rs:161`); the guarding test is `tests/inline_gates.rs`. Inbound 3/0/2/1.
19. **read-keeps-handle.** `OutputBuffer::store_file_read` (`src/tools/output_buffer.rs:1449`, doc comment at :1478-1500). Inbound 0/0/5/2.
20. **rule-lives-where.** Built, although its Status says "No mechanism is built": `src/librarian/requirements.rs:3` and `.codescout/requirements.toml` cite it. `docs/conventions/changing-an-enforcement-gate.md` calls it "the principle". Inbound 1/1/1/1.
21. **class-fit.**
    - Evidence: `.codescout/requirements.toml:16-26` (`kind = "bug"`), `CLASS_FIT_TITLE` (`pre-commit-ledger-counts.py:1086`), and the tests at `requirements.rs:729,845`.
    - Bugs-box entries are `kind: entry`, so the rule skips them. None of the 76 box entries has the section, and 2 of them carry `cluster/` tags.
    - Inbound 2/0/1/3.
22. **local-embed-opt-in.** `Cargo.toml:209`, the test `the_onnx_backends_are_opt_in_not_default` (`tests/feature_lanes.rs:688`), `default_embed_model` (`src/config/project.rs:774`). Drift: the ADR still lists `"librarian"` in `default`, and f383136a7 removed that feature. Inbound 2/0/7/2.

Six frontmatter statuses contradict the code: mux, rule-lives, write-responses, isolate, embedding-transport and kotlin.
