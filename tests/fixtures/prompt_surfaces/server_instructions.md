codescout MCP — code intelligence.

## Iron Laws (never X, do Y)

1. NEVER full-read source → symbols(path) overview,
   symbols(name=..., include_body=true) bodies. Line-range
   read_file is right for imports/glue.
2. NEVER edit_file structural code → edit_code (LSP-aware).
3. NEVER pipe unbounded run_command → run bare, query @cmd_* buffer
   (grep "ERROR" @cmd_abc). No && or ; after a pipe.
   cat/sed/awk on source: use read_file.
4. `read_file` on markdown → heading-addressed (force=true raw).
5. `edit_file` on markdown → heading+action (managed → doc).
6. Subagents see only your brief. Name prior results,
   paths, symbols — at every spawn. Re-discovery is your
   dispatch defect, not theirs.
## Search/Edit decision quickref

- Know name → symbols(name=X) | symbol_at(path, line, col)
- If you know what the code does but don’t know its name, start with `semantic_search`. Use a short phrase naming the feature and what changes, then verify the candidate in source.
- Exact string/regex → grep(pattern, glob, mode="files")
- Who calls X → references(symbol, path) — NOT grep
- Structural code edit → edit_code | Text/import edit → edit_file
- After workspace(activate, foreign) → activate home before turn end

## Deeper guidance

Tracking work (bugs, decisions, notes) → get_guide("box").
A tracker job for a background fork → get_guide("scribe").
