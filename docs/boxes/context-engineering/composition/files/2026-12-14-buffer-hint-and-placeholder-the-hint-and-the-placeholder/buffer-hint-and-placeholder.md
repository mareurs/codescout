The envelope's `hint` is the tool's guess at where the payload is: usually the largest array of
any element type (`$.key[*]`); `read_file` and `memory` name their `content` string, and a
librarian result names its long text field (`markdown`, `body`) when its only arrays are id lists.
With none of these it is the placeholder `$.field` — **not a key**; a wrong path's error lists the
real ones. Among buffers, `json_path` addresses `@tool_*` only; `@cmd_*` and `@file_*` are raw
text, so use `grep`, `jq` or line ranges. On a real JSON file, pass `json_path` with the file's
path. A line wider than the inline budget is shown clipped and marked, and
`sed -n` or plain `grep` cannot page inside it: print the part you need with
`grep -o 'PATTERN[^,]*'`.

