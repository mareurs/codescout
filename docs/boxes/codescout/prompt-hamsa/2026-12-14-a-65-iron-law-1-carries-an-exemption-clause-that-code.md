---
kind: entry
status: open
title: 'A-65: Iron Law 1 carries an exemption clause that code already made true; restate it as a routing line'
created: 2026-12-14
entry_kind: audit
log:
- '2026-12-14 open created codescout:5096a360-12a5-4ffd-b225-3ed00704000f'
status_since: 2026-12-14
---

**Artifact:** `docs/boxes/context-engineering/composition/files/2026-12-13-iron-law-full-read-the-iron-laws-heading-and-law-1-no-full/iron-law-full-read.md:3-5`, served as Iron Law 1: `Line-range read_file is right for imports/glue (never cat/sed/awk).`

**Symptom:** none observed on the new text. A-25 (arm A, 10/10 planned the refused range read) predates `f4d04ddac` (2026-11-26, "a source range read returns the range; IL-1 no longer refuses"), after which the server serves any source range. The exemption now understates the tool, and "(never cat/sed/awk)" is a prohibition nested inside an exemption (PP-2: https://github.com/obra/superpowers/blob/522986dabe61efd8bee711a6ffe30df679cf6195/skills/writing-skills/SKILL.md, "Exemption clauses don't scope"). Source: changelog-reader handover 2026-12-14 (`codescout.md` D4, which numbered it A-59; that id is taken).

**Gap:** a form mismatch, not a missing fact. A-25 showed that an informational clause did not bind.

**Move:** state it as a routing line on its own line after the NEVER clause: `Imports, glue, any line range → read_file(path, start_line, end_line) in place of cat/sed/awk.` (+30 characters). The guard `il1_does_not_carry_the_refuted_overlap_clause` (`src/prompts/mod.rs:5835`) bans "overlaps a symbol" and "force=true"; the rewrite uses neither. Edit the composition fragment, then `reaffirm` it.

**Prediction:** no change in symbols-first adoption versus the current text. This is a no-regression row; a gain is not claimed. The il1 checker scores the refused shape, which no longer exists, so a test needs a new predicate (`cat`, `sed` or `awk` through `run_command`, or a `read_file` of source with no range).

**Eval status:** absent. No arm has run. The no-guidance control comes first; if the control does not fail on the new predicate, stop and keep the text.

**Confidence:** medium-low.

**Scout 2026-12-14, field data before any arm** (`.codescout/usage.db`, `run_command` since 2026-11-27, the day after `f4d04ddac`; Claude Code main sessions, which get the served law; the session that filed this entry said it has started nothing and handed it over).

- **The failure exists under the current text.** 60 of 197 main sessions ran `sed -n N,Mp <source>` (1,939 calls; plus 126 `cat <source>`), next to 7,122 `read_file` calls on source. One session holds 914; the next nine hold 141 to 30. Subagents, which do not get the served law, add 806 in 150 sessions.
- **Most of it is batching, which `read_file` cannot do.** Of the 1,025 `sed` range calls outside the top session: 163 (16%) are one range alone, which `read_file(path, start_line, end_line)` serves as well; 51 hold several ranges; the rest add other commands to the same call (`grep -n` then `sed`, `echo ....` separators, a `cd .worktrees/...`). One `read_file` call reads one range of one file.
- **What this does to the plan.** A single-range stimulus measures only the 16% share. On the batched share the rewrite asks for more calls (IRON LAW 5, few turns) to replace a bounded, buffered shell read that agents know (IRON LAW 3, known patterns). Whether a `sed` range read costs anything that a `read_file` range does not is NOT verified (line numbers, read tracking, redaction): check before choosing between a text change, a tool change (several ranges in one `read_file`) or dropping `(never cat/sed/awk)`.
- Counting script: a scratch file, not kept; regex `\bsed -n '?\d+,\d+p'? <path>.(rs|py|ts|tsx|js|go|kt|java)`.

**What a `sed` range read loses against a `read_file` range read (checked in code and by one call each, 2026-12-14).**

- **Text:** the same. `read_file("src/tools/output_buffer.rs", 259, 264)` and `run_command("sed -n 259,264p src/tools/output_buffer.rs")` return the same six lines, neither with line numbers.
- **Read tracking:** none to lose. No tool keeps a record of reads that an edit requires.
- **Redaction:** in `run_command` only (`src/tools/run_command/output.rs`, `inner.rs`); `read_file` does not redact. The shell read is not the weaker one here.
- **Anchored context: the one loss.** The `anchored-entries` engine (`emit_anchored_entries`, `src/engines/emitters.rs:224`) delivers the box entries and the specs that rest on a file only for a call whose input has `path` (`named_path`, `src/tools/core/types.rs:1743`). A `sed` read names the file inside `command`, so it never gets the "documents that rest on <file> ... amend it in the same commit" block. An `edit_code` or `edit_file` of the same file has `path` and gets the block at edit time, once per agent, so the loss is at read time.
- Not measured: the token cost of the JSON-escaped `stdout` against `read_file`'s plain text.

**Next move, 2026-12-14:** the design `docs/superpowers/specs/2026-12-14-shell-source-reads-deliver-anchored-context-design.md` (draft) replaces this entry's text-only move: `run_command` delivers the anchored context of the source it reads, and law 1 drops `(never cat/sed/awk)`. No arm runs for this entry; after the design ships, the field count above is the measurement.
