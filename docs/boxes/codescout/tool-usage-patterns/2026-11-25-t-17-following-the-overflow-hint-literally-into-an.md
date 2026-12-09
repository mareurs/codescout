---
kind: entry
status: recorded
title: 'T-17: Following the overflow hint literally, into an unsupported grammar'
closed: 2026-11-25
created: 2026-11-25
entry_kind: observation
log:
- '2026-11-25 recorded created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-11-25
---

**Old id:** T-17
**Tool:** read_file
**Verdict:** legitimate
**Summary:** artifact(find) overflowed and returned buffer @tool_f99fdcd8 with the hint read_file(buffer, json_path='$.field'); applying that hint to an array payload as json_path='$.artifacts[*].title' was rejected with `unsupported json_path segment '[*]'`. The tool choice was right — read_file on the buffer is the documented recovery — but the grammar is a proper subset of JSONPath (parse_bracket, src/tools/file_summary/file_summary.rs:570-626, accepts .key, ['key'], [N], [-N], [-N:] and nothing else); the working recovery left the tool surface for the shell. Not idiosyncratic: across 13 merged usage.db corpora [*] is 22 of 30 rejected segments (73%), and two more used multi-field selection, so agents want projection rather than merely a wildcard. Tracing six instances showed every recovery the sequence view scored as successful was a degraded workaround — 393 raw lines read to obtain one field, $.entries[4].id one element per call, or abandoning the buffer to re-run the upstream query. The compounding matters more than the count: the highest-overflow tools (librarian 40.3%, semantic_search 20.9%, artifact 7.7%) are precisely the list-of-records ones, so the highest-overflow tools feed the weakest recovery path. NOTE: no **Verdict:** line in the section.
**Prompt gap:** get_guide('progressive-disclosure') documents the handle families (@cmd_*, @tool_*, @file_*, @ack_*) and never the grammar for addressing into them, so the supported json_path subset is discoverable only by rejection; separately the overflow envelope's hint models recovery as a scalar extraction while the payloads that overflow are lists. Candidates: (a) state the supported forms in the guide; (b) emit a list-shaped example when the buffered payload's top level is an array; (c) support [*] in the parser, which alone covers 73% of observed rejections. Evidence: docs/issues/archive/2026-08-15-jsonpath-subset-defeats-the-overflow-recovery-hint.md.

### T-17 — Following the overflow hint literally, into an unsupported grammar

`artifact(find)` overflowed and returned `@tool_f99fdcd8` with the hint *"read_file("@tool_f99fdcd8",
json_path="$.field") to extract a specific field"*. Applying that hint to an array payload —
`json_path="$.artifacts[*].title"` — was rejected as `unsupported json_path segment '[*]'`.

The tool choice was **right**: `read_file` on the buffer is the documented recovery. The grammar is
a proper subset of JSONPath (`parse_bracket`, `src/tools/file_summary/file_summary.rs:570-626`,
accepts `.key`, `["key"]`, `[N]`, `[-N]`, `[-N:]` and nothing else). The working recovery was
`run_command("grep -o '\"title\": \"[^\"]*\"' @tool_f99fdcd8")` — leaving the tool surface for the
shell.

Not idiosyncratic. Across 13 merged `usage.db` corpora, `[*]` is **22 of 30** rejected segments
(73%), and two more used multi-field selection (`['id','title','rel_path']`) — so agents want
*projection*, not merely a wildcard. Tracing six instances showed **every** recovery the sequence
view scored as successful was a degraded workaround: 393 raw lines read to obtain one field;
`$.entries[4].id` one element per call; abandoning the buffer to re-run the upstream query.

The compounding matters more than the count: the tools with the **highest overflow rates**
(`librarian` 40.3%, `semantic_search` 20.9%, `artifact` 7.7%) are precisely the ones whose payload
is a list of records. The highest-overflow tools feed the weakest recovery path.
