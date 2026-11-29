---
kind: spec
status: active
title: 'Box lifetimes, templates and promotion: a session scratch box, boxes made from templates, and one rule for how an entry ends: design'
tags:
- boxes
- trackers
- lifecycle
- cli
topic: box lifetimes, templates and promotion
anchors:
- src/librarian/lifecycle/schema.rs#Lifetime sha256:cf78fcb4c0432cbd1863312a450a434594bffef2c625664bfc487ffa9cb16966
- src/cli/boxes/templates.rs#take_lifetime sha256:eb9902a3d6711098fc7905b5410fb99b4586bb713376ba7a99bb21bbcefd11b9
- src/cli/boxes/core.rs#Session/from_env sha256:bda50d85225d3854ccb02e655136bdc7ad97b54ba47128c0475c9cc2b67a3d54
- src/librarian/lifecycle/layout.rs#place sha256:8ca4c387dca62cd0ad4e6eaa86b5d3f84d41873097dbb71c2d00086409720203
---

# Box lifetimes, templates and promotion

**Status:** approved by the operator on 2026-11-21 ("ok, go"), after the builder check. Written by session `150acfa9`.
**Source:** a conversation with the operator on 2026-11-21 (held in Romanian; the decisions are given in English below). It follows the box core design (`docs/superpowers/specs/2026-11-21-box-core-verbs-design.md`) and a measurement of the flat trackers made the same day.
**Rests on:** the box core, parts 1 and 2. Part 1 is in execution (session `9052a7f8`, branch `feat/box-core-part-1-20261121`). Part 2 (the write verbs) has no plan yet.
**Amended:** 2026-11-29, by operator decision 5 (a dead session's scratch box expires). See § Amendment (2026-11-29).

## Intent

The operator wants three things.

1. A box that is very easy to create, from a template with a name.
2. A tracker that belongs to one session and disappears with that session.
3. A way to distil what is worth keeping into knowledge, in a box that lasts.

Why: the repository has many session trackers. Nothing ends them, and nothing moves their lessons to a place where a later session finds them. The measurement below shows the size of that loss.

## Operator decisions (2026-11-21)

1. The templates replace the old systems (the archetypes of `tracker_design`, the copied `docs/templates/session-log.md`). They do not sit beside them.
2. The set of templates is measured from the trackers and the history of this repository, not designed from a list of ideas.
3. A session scratch box lives **outside git** and disappears. Only what was promoted enters git (option A of the conversation).
4. A work log lives **in git**, under `streams/`, and is archived at its end (option B).
5. (2026-11-29) A scratch box of a dead session expires. When no file in it has changed for 14 days, it is removed, open entries included, and the removal leaves a notice that names each dropped entry. This replaces the rule that a box with an open entry stays on disk until someone decides.

Earlier decisions that still hold: entry identity is the file name, with no `F-N` counters ("forget ids for now"); the design is for this machine and these sessions first.

## Amendment (2026-11-29)

**Source:** a session in claude-plugins measured the session-log trackers, the transcripts and the resident scratch root on 2026-11-29 (eight mining agents; the reports are in that session's scratchpad and are not committed). The operator accepted the expiry the same day ("14 days is ok"). Related: bug [[2026-11-29-resident-scratch-root-has-no-retention-cache-codescout]] and issue `db0811b084ccb409`.

What the measurement showed:

- **Open entries are common when a log stops.** 27 of 72 session logs in the tooling repositories (38%) stopped with at least one open index row. At least 15% of the friction rows of 134 logs in product repositories were open. A rule that keeps a box while one entry is open keeps most dead boxes for good, and D4's own revisit trigger (more than about 10 dead boxes with open entries) would fire within days.
- **What waited for a decision did not get one.** Archiving ran as a human sweep, with a median lag of 28 days (tooling) and about 40 days (product), and in only 4 of 14 product repositories. 22 of 33 logs with one writer were never touched by another session.
- **The resident root is not session scratch.** Of its 131 directories (99.9 GB), about 55% are cited from git, about 8% are fully regenerable, at least 37 hold seals or manifests of paid runs, and repository copies for eval arms are 70% of the bytes in the four shards measured by size. A scratch box under the same root must not share a retention rule with them.
- **Decisions sit in temporary places.** At least 16 resident directories hold the only copy of a ruling (an SDD `progress.md`), a review verdict or a prepayment report. Handoffs were rare: 0 to 2% of the sampled session-log writes.

What changes: operator decision 5, D1 § How the binary sees it (the `Temp` mechanism is gone from the code), D4 (the expiry and the caller with no session id), the Constraints line on removal, the kinds of the `scratch` template in D6, and tests 6, 9 and 10. Only the scratch box changes. Evidence (cited or sealed directories) and workspaces (repository copies, build trees) under the resident root are out of scope here; their retention is the bug above.

## Evidence (measured 2026-11-21 at `experiments` `5be8babde`)

Instrument: `codescout trackers inventory --json` over every file `docs/trackers/*.md` and `docs/trackers/archive/*.md` at `HEAD`, grouped by a script by file name and record shape. Git history per file from `git log --follow`. The scripts are in the session scratchpad and are not committed.

**The 82 flat trackers at the top level, by shape:**

| Shape | Live files | Records | Real lifetime |
|---|---:|---:|---|
| ledger with a prefix (`R`, `OB`, `T`, `CAP`, ...) | 23 | 627 | never ends |
| page of prose, no records | 18 | 0 | not clear |
| work log with `F-N` and `W-N` (named "session log") | 17, and 30 archived | 808, and 232 | one work stream |
| queue of remaining work (`resume-*`, residuals) | 12 | 168 | one work stream |
| dated note written once (handoff, audit) | 12 | 40 | one session |

**The 1040 `F-N` and `W-N` records of the 47 work logs:**

- About 5% carry a promotion status: 32 `promoted-to-bug-tracker`, about 17 promoted to permanent documents.
- 324 are `validated` wins that stayed in the log.
- 107 are `open`; 13 of those are in logs that were archived.
- 130 have no status.

**How the work logs end:**

- A "session log" is not of one session. `bug-fix-session-log.md` has 425 commits from at least 64 sessions.
- 11 of the 17 live logs have had no commit for 28 days or more.
- Most of the 30 archived logs have their last commit on 2026-08-24 or 2026-10-30: two clean-ups made by hand.

**The current target of distillation does not work as knowledge:** `reconnaissance-patterns.md` has 8849 lines and 140 entries, and 92 of them are `open`.

**A case from the same day:** the operator closed four idle sessions. The open questions of session `39db8aaf` were only in its conversation. Session `150acfa9` wrote them by hand into the `residuals` box (`f7d77ae4f21e`).

**Limits of these numbers.** Promotion was counted by the status word, so an entry that was promoted with no status change is not counted. The status sums take the 8 most frequent values of each file. The 82 files were grouped by name and record shape; they were not each read. The shape of research material (75 files in `.codescout/memories/research/`, 102 in `docs/research/`) was not measured.

## What exists (read 2026-11-21)

- **The folder is the lifecycle.** `Lifecycle::{Ledger, Stream, Temp}` and `TRACKERS_DIR = "docs/trackers"` (`src/librarian/lifecycle/layout.rs`). `Stream` and `Temp` require an exit condition (`requires_exit`). `temp/` is parked: the lifecycle spec waits for data (`docs/superpowers/specs/2026-11-11-tracker-lifecycle-design.md`, D2).
- **A box is loaded from a root and a key.** `load_collection(root, key)` looks for `docs/trackers/<lifecycle>/<key>/` with a readme under `root`; `load_collection_dir(root, dir)` loads one folder (`src/librarian/lifecycle/collection.rs`).
- **A stream ends by a move.** The whole folder goes to `streams/archive/`; no key changes (the same spec, D3). The check `stream_all_terminal` exists (`src/librarian/lifecycle/checks.rs`). No command does the move: `doctor` reports and never moves.
- **Promotion is two labelled lines, and no verb writes them.** `Promoted from` is a backward label (`BACKWARD_LABELS`, `src/librarian/lifecycle/relations.rs`). A test there names `Promoted to` as "declared-not-wired".
- **One promotion verb exists, inside one box.** `frictions/promote.py` moves an inbox entry to `open` in the same box.
- **An entry template exists.** The section `## Entry template` of a readme is the body of a new entry (`entry_template`, `src/librarian/lifecycle/write.rs`).
- **Session liveness exists in the binary.** `SessionRegistry::resolve(session_id, probe) -> ClaimLiveness` (`src/librarian/session_registry.rs`) reads `$HOME/.claude*/sessions/*.json` and checks the socket, the process and `procStart`. `CLAUDE_CODE_SESSION_ID` names the caller's session (`src/tools/session_key.rs`); a subagent shares it with its parent.
- **A place outside the repository exists, with its reason.** Scratch goes under `${CODESCOUT_RESIDENT_ROOT:-$XDG_CACHE_HOME/codescout-resident}/<repo>/`, where `<repo>` is the base name of the main checkout, so a linked worktree shares it (`scripts/resident-scratch.sh`, `docs/conventions/resident-scratch-location.md`). Scratch inside the repository broke rust-analyzer's watcher (bug `35bcf086deeb7cbe`).
- **The template idea is recorded.** Horizon entry `2026-11-18-a-box-template-is-a-readme-schema-and-a-list-of-verb-names`. It names three missing things: a place, a command, and verbs by name instead of by copy. The box core removes the third: the core verbs come from the binary, so a template copies no code.
- **The rule that joins creation and ending is recorded.** Horizon entry `2026-11-18-an-auto-created-box-is-a-stream-with-a-mechanical-end`: a mechanism may create a box only when the same mechanism can end it; ending is an archive move, never a delete.
- **Two older template systems exist.** `src/librarian/tools/tracker_design.rs` has 8 archetypes for flat trackers. `docs/templates/session-log.md` is copied by hand and by the `reconnaissance` skill.

## Goals, non-goals, anti-goals

**Goals**

- One command makes a box from a named template.
- Three lifetimes, each with a place and a mechanical end: session, work stream, permanent.
- One rule for how an entry of a session box or a stream ends. The rule makes the end of the box a condition on its entries.
- One verb moves an entry to a box that lasts and records the link in both places.
- A dead session's scratch stays readable for 14 days after its last change, and the root box lists its open entries during that time, so a live session can promote or drop them.

**Non-goals**

- Moving the 82 flat trackers. That is a later, operational step with `codescout trackers apply`.
- The templates `issues`, `research` and `lessons`. They come in a second wave, each after its own measurement.
- Maintenance that acts without a caller (project 3 of the box pattern spec).
- Entry counters such as `F-N`.

**Anti-goals** (the design has failed if one of these happens, even if every command works)

- A box is created faster than it is ended, so boxes pile up as the 90 trackers did.
- A scratch entry that nobody decided about is deleted silently: with no listing before, and no notice after that names it.
- A session scratch box makes commits, or writes a file inside a checkout.
- A second place to describe a box appears beside its readme (a registry, a catalog row that must agree).
- A template is added to the binary because it sounds useful, with no existing instances.

## Approaches

**A. Lifetime is a place; a template is one Markdown file; promotion is a core verb.** (chosen) The three lifetimes map to three places: outside git, `streams/`, `ledgers/`. A template is a readme with a small header. The core gets three verbs: `new`, `promote`, `end`. Cost: the box loader must read a box from a root outside the repository, and the write path of a scratch box must not need the catalog.

**B. Keep everything in git and delete scratch boxes with a commit at the end.** Rejected by the operator's decision 3. It also makes one commit for each note (26 commits named "note filed 1 entry" landed in one hour on 2026-11-21), and a delete breaks every citation of the box.

**C. No session box; a session writes to the work log, and a sweep distils later.** Rejected because it is what exists. 11 of 17 live logs are quiet for 28 days or more, and 324 validated wins were never moved. A sweep that depends on a person's care is the shape that failed.

**D. Use Claude Code's own memory or the conversation transcript as the session scratch.** Rejected: neither is readable by a peer session through the box verbs, and the personal instructions of this machine forbid durable facts in the per-profile memory. The four sessions closed on 2026-11-21 showed the cost of state that lives only in a conversation.

## Decisions

### D1 — Three lifetimes, each a place

**Decision:** a box has one of three lifetimes, and the place of its folder states it.

| Lifetime | Place | Ends when | Ending is |
|---|---|---|---|
| `scratch` (one session) | `<resident root>/<repo>/boxes/<session id>/`, outside every checkout | its session is not live and every entry is terminal, or the session runs `end` | removal of the folder |
| `stream` (one work stream) | `docs/trackers/streams/<key>/`, in git | every entry is terminal and a caller runs `end` | a move to `streams/archive/` |
| `ledger` (permanent) | `docs/trackers/ledgers/<key>/`, in git | never | entries close one at a time |

**Context:** the lifecycle spec has two working lifetimes and one parked (`temp/`). The measurement shows a third in practice: 12 dated notes and the state of every session.
**Alternatives considered:** `temp/` inside the repository as the session place (rejected: in git, so it makes commits, and files inside a checkout are walked by rust-analyzer's watcher); a lifetime key in the readme (rejected by the lifecycle spec, anti-goal 4: the folder and the key could disagree).
**Consequences:** now easier: a session has a place for a note that costs no commit and no clean-up. Now harder: the binary reads boxes from two roots, and a scratch box is not visible from another machine.
**Change scenarios absorbed:** a session is killed and its open items must survive on disk; the scratch root moves again (as it did after bug `35bcf086deeb7cbe`) and only one path rule changes.
**Revisit-when:** the resident cache is cleared and open scratch entries are lost; or work moves between machines within one session.
**Confidence:** medium. The place is settled by an existing convention. Whether the write path works outside a project root is not verified (see "Not verified").

**How the binary sees it** (rewritten 2026-11-29; the text of 2026-11-21 named a `Temp` collection at `docs/trackers/temp/scratch/`, which the code no longer has). Commit `a9c76f40f` (2026-11-24, `docs/superpowers/specs/2026-11-24-box-collections-design.md`) made `lifetime` a required readme key and left one enum, `schema::Lifetime { Ledger, Stream }`; that commit and `221f46ca4` removed `templates::Lifetime::Scratch` and `Lifecycle::Temp` (detail: claim-decay [[2026-11-29-a-spec-s-mechanism-paragraph-named-lifecycle-temp-and]]). That was a cleanup, not a decision against this box. Today:

- a readme or template with `lifetime: scratch` is refused (`take_lifetime`, `src/cli/boxes/templates.rs:168`: "must be stream or ledger");
- a folder `docs/trackers/temp/` under a root is the old layout, and every box command refuses with `OLD_LAYOUT` (`src/librarian/lifecycle/layout.rs:24`, `old_layout` at line 36), so the old inner path must not be used;
- `place()` (`layout.rs:126`) places collections under `docs/boxes/<box>/<collection>`.

The plan picks one of two shapes. (a) `Lifetime::Scratch` comes back as a third value, the readme says `lifetime: scratch`, and the expiry of D4 keys on it. (b) The box is a `stream`, and the second root alone makes it scratch. Shape (a) keeps the lifetime in the readme, where the collections design put it. Shape (b) adds no enum value but gives the root a meaning, which the collections design moved away from. The writer recommends (a), with medium confidence.

`temp/` is no longer a lifetime anywhere: a `docs/trackers/temp/` folder is the old layout.

### D2 — One rule for how an entry ends

**Decision:** in a scratch box and in a stream, an entry is terminal in exactly three ways (a box that holds decisions adds a fourth, `superseded`; see the timeline spec).

- `done`: the work is finished and nothing is worth keeping (a fixed friction, a completed step).
- `promoted`: the content went to a box that lasts, or to a file; the entry carries a `**Promoted to:**` line.
- `dropped`: nobody will act on it; the entry carries a reason of one line.

`validated` is not a status. A win that was confirmed is still `open` until someone promotes or drops it. An entry of kind `decision` may also end as `superseded`.

**Context:** 324 wins stopped at `validated`, which read as finished. 130 records have no status.
**Alternatives considered:** each template names its own terminal statuses (rejected: the end of a box would then need to know each template; today's logs have at least 14 status words); a `promoted` status without a required target (rejected: it is what `promoted-to-permanent-docs` is today, a word with no link).
**Consequences:** now easier: "can this box end" is one condition on the status classes of its entries, for every template (D4 states it). Now harder: a writer must decide about each win; the work log loses its fine status words (`mitigated`, `fixed-verified`).
**Change scenarios absorbed:** a new template is added and `end` needs no change; a status word is misread as terminal.
**Revisit-when:** writers put the lost distinction back into titles or tags (for example "mitigated:" in many titles).
**Confidence:** medium. The rule is simple; whether one `done` is enough for frictions is a guess to check on the first migrated logs.

**What the binary enforces, and what is a convention of the templates.** The binary judges by status class, as it does today (`class_of`): an entry is terminal when its status has the class `terminal` in the readme. The names `done`, `promoted` and `dropped` are what the two templates declare. The binary adds two rules by name: `promote` writes the status `promoted`, so the source readme must declare `promoted: terminal`, or `promote` refuses and names the line to add; and `check` reports an entry with the status `promoted` and no `**Promoted to:**` line.

**The boxes that exist keep their statuses.** `residuals` keeps `wontfix: terminal`, and no existing entry is rewritten. Build step 1 adds `promoted: terminal` to the three stream readmes (`residuals`, `work-streams`, `context-migration`), so `promote` works there.

A ledger keeps its own statuses. This rule does not apply to it. A ledger entry can be the source of `promote` only when the ledger's readme declares `promoted: terminal`.

### D3 — `promote` is a core verb, and it writes both ends

**Decision:** `codescout box <key> promote <entry> --to <box>` creates an entry in the target box through that box's own `add` path, so the target schema is checked. It then sets the source entry to `promoted`. It writes `**Promoted to:** [[<target entry>]]` in the source and `**Promoted from:** <source>` in the target. `--to-file <path>` records a file as the target without writing to it; the file must exist.

- The caller may pass `--kind`, `--title` and a new body. Without them, the title and body of the source are used.
- For a source in a scratch box, the target gets the full content, and `Promoted from` names the session id as text. A link to a path outside git would not resolve.
- The verb refuses, and writes nothing, when the target box does not exist, when the target schema refuses the entry, or when the source is already terminal.
- **Commit.** When the target readme says `commit: new-entries`, `promote` makes one commit by pathspec that holds the new target entry and the changed source entry together; half of a promotion is never committed alone. When the source is a scratch box, the commit holds the target entry only. Without `commit: new-entries`, `promote` prints the one `git commit … -- <paths>` line for both files, as `now`, `edit` and `close` do.
- **The name.** `promote` becomes a reserved core name. `.codescout/scripts/frictions/promote.py` does another thing (it moves an inbox entry to `open` in the same box and gives it the next `FR-N`), and the box core design named `promote` as a name a box may use. In build step 1 the frictions verb is renamed `admit`, with its test, the frictions readme and the line in `.codescout/system-prompt.md`; the box core design is corrected in the same commit.

**Context:** promotion exists as two labels in a spec and as status words in 49 records. No verb does it.
**Alternatives considered:** promotion as a status edit plus a manual `add` (rejected: it is two calls that can stop after the first, which leaves a `promoted` entry with no target); a `distill` verb that walks every open entry (rejected for now: it is a loop over `promote` and `close` that a caller can run; add it when the loop is shown to be the cost).
**Consequences:** now easier: one call per lesson, and the link is checked. Now harder: `promote` writes in two boxes, so a failure between the two writes must leave the source unchanged.
**Change scenarios absorbed:** `issues` becomes a box later, and `--to issues` replaces `--to-file docs/issues/...` with no change to the sources; a cross-box graph reads the two labels.
**Revisit-when:** most promotions need a rewritten body, which would mean the verb saves little.
**Confidence:** high for the shape. The order of the two writes is left to the builder, under the constraint above.

### D4 — `end` is a core verb; a mechanism ends only what is decided

**Decision:** `codescout box <key> end` ends a scratch box or a stream.

- It refuses while one entry is not terminal, and it prints those entries. That list is the work of distillation.
- For a stream it moves the folder to `streams/archive/` and commits the move.
- For a scratch box it removes the folder.
- For a ledger it refuses.

The root box (`codescout box` with no key) reports what can end and what is stuck:

- each stream whose entries are all terminal;
- each stream with no commit for its `stale_after` period and with open entries;
- each scratch box of a session that is not live, with its count of open entries.

A scratch box of a dead session with **no** open entry is removed by the root box when it reports, unless a file in it changed in the last hour (the registry can report a live session dead when its row has no socket path or no `procStart`). A scratch box of a dead session **with** open entries expires (operator decision 5):

- While a file in it changed less than 14 days ago, the root box lists it with its open entries and the date it expires. A live session reads it with `codescout box scratch --session <id>` and promotes or drops its entries.
- When no file in it has changed for 14 days and its session is not live, the root box removes it when it reports. Before the removal, it appends one line for each dropped entry (session id, entry key, kind, title, date) to `<resident root>/<repo>/boxes/expired.log`, and the report says that it removed the box and how many entries it dropped. The log is outside git.
- 14 days is the p90 of the gap between two sessions that touched the same session log (transcripts of 2026-08-25 to 2026-11-29).

**"Can end" is not the check `stream_all_terminal` as it is.** That check fires only when the box has at least one entry and none failed to parse. `end` and the removal use this condition instead: no entry is non-terminal, and no entry file failed to parse. An empty box can end.

**Liveness.** `SessionRegistry::resolve` gives `Live`, `Dead` or `UnresolvableHere` (no registry row has the id). For the report and for removal, `Dead` and `UnresolvableHere` both mean "not live": a session whose row is gone is the case this design exists for.

**A caller with no session id.** The scratch box takes its owner from `Session::from_env()` (`src/cli/boxes/core.rs`), which the box verbs already use: `CLAUDE_CODE_SESSION_ID`, or `CODEX_SESSION_ID` with a Codex child mapped to its root session. A Codex thread therefore gets a scratch box, and its children write into it. `tools::session_key::HARNESS_SESSION_VARS` (only `CLAUDE_CODE_SESSION_ID`) is not the source. A plain shell has neither id, so `codescout box scratch add` refuses there with one line that names `worklog` as the other place.

**Context:** the horizon rule allows a mechanism to create only what it can end. The four sessions closed on 2026-11-21 are the case of a session that cannot end its own box.
**Alternatives considered:** a hook at session end that runs `end` (rejected as the only route: a killed session runs no hook; it may be added later as a reminder); an age limit that removes old scratch boxes with no notice (rejected: the silent loss named in the anti-goals; the expiry above lists the box for 14 days first and logs each dropped entry); keeping every box that has an open entry for good (the rule before 2026-11-29; replaced by operator decision 5 on the measurement in § Amendment (2026-11-29)).
**Consequences:** now easier: the stale logs become a short list at every session start. Now harder: the root box does a removal, which is the first action of a report command; it is limited to folders whose every entry is terminal.
**Change scenarios absorbed:** sessions die without notice; a new lifetime needs a different ending.
**Revisit-when:** `expired.log` names a dropped entry that a later session needed (it is cited, or written again by hand); or most expired boxes drop open entries, which would show that the listing does not lead to distillation.
**Confidence:** medium. Removal by a report command is the part most likely to be changed in review.

### D5 — A template is one Markdown file, and a box owns its readme

**Decision:** a template is a Markdown file that is a readme plus a short header. `codescout box new <template> [<key>] --title <text>` makes a box from it.

- The header gives `lifetime` (`scratch`, `stream` or `ledger`) and `singleton` (true when the repository has one such box, and then the key is the template name).
- The rest is the readme of the new box: its schema keys, its prose, and its `## Entry template` section.
- The binary carries a default set. A repository adds or replaces templates in `.codescout/templates/<name>.md`.
- `codescout box new` with no argument lists the templates with one line each.
- The new readme records `template: <name>`. `template` is added to `SCHEMA_KEYS` (`src/librarian/lifecycle/schema.rs`, 12 keys today), because `collection_readme` refuses a key that is not in it. Nothing reads the key to change the box: a box owns its readme from its creation, and a later change of the template does not reach it.
- A stream needs a key and a title from the caller. The `worklog` template carries `exit_when: every entry is terminal`, because `parse_schema` requires an exit condition for a stream; `--exit-when <text>` replaces it. A scratch box needs nothing: the key is `scratch` and the session id comes from `CLAUDE_CODE_SESSION_ID`. The first `codescout box scratch add` creates it.

**Context:** the horizon entry on templates; `horizon` itself was made by hand with one `doc(create)` call and a copied verb.
**Alternatives considered:** a template as a folder with code (rejected: creation must write no new code, and the core verbs make code unnecessary); a registry of boxes and their templates (rejected: anti-goal, a second description beside the readme).
**Consequences:** now easier: a new box is one command and a title. Now harder: an improvement of a template does not reach existing boxes.
**Change scenarios absorbed:** a repository needs a template this one does not have; a template changes and old boxes must keep obeying the readme their entries were written under.
**Revisit-when:** the second and third box of one template each need a schema change at creation (the test the horizon entry names).
**Confidence:** high.

### D6 — The first templates are the two with measured instances

**Decision:** the binary ships two templates first.

| Template | Lifetime | Entry kinds | Instances that justify it |
|---|---|---|---|
| `scratch` | scratch | `note`, `todo`, `question`, `ruling` | 12 dated notes written once; the open items of every closed session; rulings held only in resident `progress.md` files (at least 16 directories, 2026-11-29) |
| `worklog` | stream | `friction`, `win`, `residual` | 47 work logs; 12 queues of remaining work; the `residuals` stream |

A template enters the binary only with two or more existing instances and the measurement that counted them. `issues` (one ledger; `docs/issues/` has 621 live files and a `_TEMPLATE.md`), `research` and `lessons` are candidates for the second wave. Their schemas are not fixed here.

**Context:** operator decision 2; the Snow Lion rule "no interface before two concretes".
**Alternatives considered:** ship five templates now, as the operator's examples suggest (rejected for now: the research shape was not measured, and `issues` needs a migration of 1807 files to be more than a name).
**Consequences:** now easier: both templates can be checked against real files on the day they ship. Now harder: `issues` and `research`, which the operator named, wait.
**Change scenarios absorbed:** a template turns out wrong and only two exist to correct.
**Revisit-when:** the measurement for the second wave is done.
**Confidence:** high for `worklog`; medium for the kinds of `scratch`, which come from 12 files and one day's case. On 2026-11-29 `handoff` left (0 to 2% of the sampled session-log writes) and `ruling` came in: a decision that is lost at expiry unless it is promoted.

### D7 — The old template systems leave when the new one covers their use

**Decision:** `worklog` replaces `docs/templates/session-log.md`. The `reconnaissance` skill then writes a friction or a win with `codescout box <key> add --kind friction`. The archetypes of `tracker_design` leave after a measurement of their calls in `usage.db`, under the rule of horizon entry `2026-11-21-project-2-step-6-...` (an action leaves when it had at most 3 calls in 14 days from root sessions that did not build the path).

**Context:** operator decision 1.
**Not decided here:** the order against frictions plan C of session `764cde1f` ("the `reconnaissance` skill"), which changes the same skill.

## How the parts connect

```
session            work stream                 permanent
scratch box   -->  worklog (streams/<key>)  --> ledger (frictions, horizon, ...)
 outside git        in git                      in git
    |                  |                           ^
    +---- promote -----+---------- promote --------+
    |                  |
   end: remove        end: move to streams/archive/
```

An entry moves to the right by `promote` only. A box on the left can end only when each of its entries is `done`, `promoted` or `dropped`.

## Constraints

- A scratch box writes no file inside any checkout and makes no commit.
- A scratch box does not use the catalog (`librarian.db`). Its truth is its folder. Its writes call the pure functions of `src/librarian/lifecycle/write.rs` (`new_entry`, `change_status`, `update_entry`, `render_entry`: "no file, catalog or clock access") and write the file themselves. They do not go through the `doc` door: `open_box`, `box_add` and the status changes in `src/memory/intent/boxes.rs` each need a catalog id or `resolve_base_dir(ctx)`. Box core part 2 stays as approved for boxes in git.
- The resident root rule exists only in `scripts/resident-scratch.sh`. The binary gets the same rule in Rust: `$CODESCOUT_RESIDENT_ROOT`, else `${XDG_CACHE_HOME:-$HOME/.cache}/codescout-resident`; `<repo>` is the base name of the main checkout; a root inside a checkout is refused. One test compares the two on the same checkout.
- `promote` leaves the source unchanged when the write to the target fails.
- No mechanism removes a folder that holds a non-terminal entry, except the expiry of D4: the scratch box of a session that is not live, with no file changed for 14 days, after each dropped entry is written to `expired.log`.
- Every refusal prints one line with the reason and the next step, as the box core does (`NOT DONE — <reason>`).
- The core card stays within its 800 bytes. `new`, `promote` and `end` are named in `codescout box help`, and the card gains at most one line for `scratch`.
- Agent-facing text states the current situation only, with no history (`src/prompts/README.md`).

## Tests that decide it

1. `codescout box new worklog <key> --title <t>` in a temporary repository creates `docs/trackers/streams/<key>/readme.md` that `load_collection` loads with no finding, and a second run with the same key refuses.
2. `codescout box scratch add` with `CLAUDE_CODE_SESSION_ID` set creates the box under a resident root given by `CODESCOUT_RESIDENT_ROOT`; `git status` of the checkout is unchanged, and no file of the checkout changed.
3. `promote` from a stream to a ledger writes both labelled lines, and the relations parser reads `Promoted from` in the target as a backward relation.
4. `promote` to a box whose schema refuses the entry leaves the source byte-identical.
5. `end` on a stream with one `open` entry refuses and prints that entry; with every entry terminal it moves the folder to `streams/archive/` and every key still resolves.
6. With a registry that reports a session dead: a scratch box with one open entry and a file changed 13 days ago is listed by the root box with its expiry date and stays on disk; a scratch box with only terminal entries is removed.
7. A subagent call (the same `CLAUDE_CODE_SESSION_ID`) writes into its parent's scratch box.
8. A scratch entry promoted to a ledger names the session id in `Promoted from` and holds the full content.
9. With a registry that reports a session dead: a scratch box with one open entry and no file changed for 14 days is removed by the root box report, `expired.log` gains one line that names the entry's key and title, and the report says it dropped 1 entry. A box whose session is live is never removed, whatever its age.
10. With `CODEX_SESSION_ID` set and `CLAUDE_CODE_SESSION_ID` unset, `codescout box scratch add` creates the box of that session, and a Codex child writes into its root session's box.

## Build order (proposal)

1. **`promote` and `end` on streams, with the three terminal statuses.** It needs the write verbs of box core part 2. It acts on the boxes that exist and needs no new place.
2. **Templates and `new`, with `worklog`.** Then `docs/templates/session-log.md` and the skill text change.
3. **The scratch box.** The second root, the session key, the report and removal in the root box.
4. **Migration of the 17 live work logs** with `codescout trackers apply`, one at a time. Operational, with the operator.
5. **Second-wave templates,** each after its measurement.

Each step ships working software on its own, so each gets its own plan.

## Left to the builder

- The order of the two writes of `promote`, under the constraint that a failure leaves the source unchanged.
- Whether the scratch box reuses `load_collection_dir` with the resident folder as root, or a small loader of its own.
- The names of flags beyond those written here, and the exact text of each refusal.
- Where the default templates live in the source tree (`include_str!` files or constants).
- How `end` commits the archive move under the shared-checkout rules (`docs/conventions/shared-checkout-commit-sequence.md`).

## Not verified

- A profile kept outside `$HOME/.claude` and `$HOME/.claude-*` is not seen by `default_profile_dirs`; whether one exists on this machine was not checked.
- How many calls the `tracker_design` archetypes had in the last 14 days.
- The shape of research material.
- Whether one `done` status is enough for frictions.
- (Answered 2026-11-29) No tool clears the resident root on this machine: 131 directories, 99.9 GB; see bug [[2026-11-29-resident-scratch-root-has-no-retention-cache-codescout]].
- Whether `SessionRegistry::resolve` reports the liveness of a Codex session. If it gives `UnresolvableHere` for a live Codex thread, the expiry treats that thread as dead after 14 days with no change in its box.

## Builder check (2026-11-21)

A fresh reader (Opus) read this design and the box core design as a builder who must plan without asking. It read the function bodies it cites. Its six questions and two contradictions are settled in the text above:

| Finding | Where it is settled |
|---|---|
| the core name `promote` collides with `frictions/promote.py` | D3, "The name" |
| the door cannot write a box outside the project root | Constraints: scratch writes use the pure write functions |
| the three statuses against the readmes that exist | D2, "What the binary enforces" and "The boxes that exist" |
| whether `promote` commits | D3, "Commit" |
| a caller with no session id; `UnresolvableHere` | D4 |
| which `Lifecycle` a scratch box is | D1, "How the binary sees it" |
| `stream_all_terminal` does not fire on an empty box | D4 |
| `template` is not a schema key; a stream needs `exit_when` | D5 |

I checked three of its claims myself: the module comment of `lifecycle/write.rs`, the `statuses` blocks of the four readmes, and line 91 of the box core design. The others rest on its report.

## Writer's calls (to check while reading)

- After the builder check: the frictions verb `promote` is renamed `admit`, and the core takes the name `promote`.
- After the builder check: a Codex thread or a plain shell gets no scratch box in this design.
- After the builder check: `promote` commits both files in one commit when the target box commits its new entries.
- After the builder check: existing boxes keep their statuses; only `promoted: terminal` is added to the three stream readmes.

- I chose removal of a fully decided scratch box by the root box, a report command. The alternative is a separate `codescout box sweep`.
- I dropped `validated`, `mitigated` and `fixed-verified` as statuses in new work logs.
- I put `issues` and `research`, which the operator named, in the second wave.
- I made `residual` a kind of `worklog` instead of a template of its own, so the `residuals` stream becomes an instance of `worklog`.
- I proposed the build order with `promote` and `end` first, before the scratch box.
