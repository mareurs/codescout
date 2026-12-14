---
anchors:
- src/tools/edit_file/mod.rs#perform_edit sha256:6830eb20121ac394e53891554d9d45ba83403127ac3f14e39044f96765a0d6a2
- src/tools/core/types.rs#annotate_write_path sha256:87536e19f207567945e5683f932fd0061b814b28aba771ad27243174be320981
- src/tools/symbol/edit_code.rs#EditCode/do_replace sha256:9ba0d4b4e41c418ce22f9ebb90d5c8b45e519db753b32f0e0f05f2814cf4dc3a
- src/tools/markdown/edit_markdown.rs#edit sha256:1ec29653c0a78bf9eaf7b7df6b9bb6130ca9656743d91821e8d19d56151e79d3
---

# A write answer names the lines it wrote and the checks that passed (CAP-18)

Date: 2026-12-13. Status: approved by the operator, 2026-12-13 (approach 2, the field shape, and
this document). Implements
[[capability-proposals:CAP-18]], in the form the operator chose after the measurement below.

## Intent

An agent re-reads a file right after it writes it. A write answer that names the lines it wrote,
in the file as it is after the write, and the checks that ran and passed, gives the agent the
fact it re-reads for. The agent saves the call and its bytes; the answer states only what the
tool verified, so the repository's ALWAYS VERIFY law holds.

## What was measured (2026-12-13)

`.codescout/usage.db`, client `claude-code`, 30 days. A re-read is the next call of the same
session, `read_file` or `symbols` on the path just written.

| write | writes | re-reads | % | then written again |
|---|---:|---:|---:|---:|
| `edit_code` | 5469 | 553 | 10.1 | 315 |
| `edit_file` | 16376 | 696 | 4.3 | 455 |
| `create_file` | 3175 | 29 | 0.9 | 0 |

1278 re-reads, about 2.9 MB of output. 770 of them (60%) are followed by another write to the
same file, and nearly all read a targeted range: the agent prepares its next edit. A sample
shows the shape: after `inserted_at_line: 560` the agent reads lines 546-590. So the line range
attacks the measured cause; the `checked` field alone would reach at most the other 40%.

## Findings the design rests on

- `edit_code replace` answers `replaced_lines` with the symbol's OLD range, `start+1..end`
  (`src/tools/symbol/edit_code.rs:1898`); the new body sits at `start+1..start+n`. When the body
  grows or shrinks, a re-read of the answered range shows the wrong window. This is a defect,
  fixed here.
- `edit_code` checks syntax and the symbol set and rolls back on failure; it reports
  `corruption_check: "skipped"` when it could not check (`:452`, `:1511`).
- `edit_file` text checks for a parse error the edit introduced (`finalize_edit_content`,
  `edit_broke_syntax`): it refuses a structural edit, warns on others. Only the
  whitespace-normalized path answers a range (`lines`).
- `create_file` checks neither syntax nor symbols. It answers `"ok"`.
- `edit_file` markdown (`edit_markdown`) answers `"ok"` or `{"status":"ok","hint":…}`.
- The ADR [[2026-11-23-a-write-response-names-the-path-it-wrote]] keeps the no-echo
  convention: a write never echoes its content. Line numbers and check names are not content.

## Goals

- Every answer of `create_file`, `edit_file` (text and markdown, single and `edits[]`) and
  `edit_code` (`replace`, `insert`, `remove`) carries `lines` and `checked`.
- `lines` names ranges in the file AFTER the write, 1-based and inclusive: `"313-372"`, or a
  list of ranges for `replace_all` and `edits[]`.
- `checked` lists the checks that ran and passed. An empty list means nothing was checked beyond
  the write itself. Vocabulary: `syntax` (the edit introduced no parse error), `symbols` (the
  symbol set was kept). A check that ran and failed with a warning is not listed.
- One guide line: a re-read after a write is not needed to see where the change landed or
  whether a listed check passed.

## Non-goals

- No echo of the written text or of a snippet around it (that would revisit no-echo, an ADR of
  its own).
- `memory` and `box` writes, `edit_code rename` (many files, LSP-driven), `register_library`,
  `onboarding`, the `doc` writes: their answers keep their shape.

## Anti-goals

- A `checked` value that a tool did not verify. A field that says checked when nothing was
  checked teaches agents to skip a needed read: worse than no field.

## Approaches

1. **Fields written by each tool, nothing shared.** Smallest; names drift and a new tool can
   forget them.
2. **One shared helper, facts from the tool (chosen).** One type, e.g.
   `WriteReport { lines, checked }`, serializes the fields the same way everywhere. Each tool
   fills it where its edit and its checks run, so the field cannot claim more than ran. A test
   over the in-scope tools asserts the fields are present.
3. **A central diff in `call_content`.** No per-tool code for `lines`, but two extra reads on
   every write, and the wrapper cannot know what the tool checked, so `checked` stays per tool.

The operator chose 2: a check's verdict must come from the place where the check ran.

## Decided

- `lines` and `checked` on the answers in scope; the bare `"ok"` becomes an object there.
- `edit_code replace` answers the new range in `lines`. `replaced_lines` keeps its meaning, the OLD
  range of the replaced symbol: no reader of it changes (the builder checked `claude-plugins` and
  `scripts/measure`; only fixtures quote it). `checked` lists `syntax` only when the language has
  a tree-sitter grammar and the file parses after the write, and `symbols` only when the AST of
  the file existed before and after (final review, 2026-12-14).
- The guide line ships with the fields.

## Left to the builder

- The helper's name, module and serialization (`"313-372"` string vs `[313, 372]`), with one
  form for every tool.
- The range a `remove` answers (the seam line where the following text now starts, or no
  `lines` and `removed_lines` kept).
- Which guide or prompt surface carries the guide line, under `src/prompts/README.md`.
- How `edit_file` maps byte offsets of each match to post-write lines, for `replace_all` and
  `edits[]`.

## What would show it wrong

The same re-read query, run 30 days after release, shows no fall in the share of re-reads that
read the answered range. Or a later read finds a file that differs from a write whose `checked`
listed a check.
