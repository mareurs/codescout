## Buffer internals

**Reading a buffer never makes another buffer.** `read_file` on a `@cmd_*`, `@file_*` or
`@tool_*` ref answers with pages of that same ref. `next` names the ref and counts in the ref's own
lines. A `json_path` value that is larger than one page is paged on the same ref: add
`start_line` and `end_line`, for example `read_file("@tool_xyz", json_path="$.foo", start_line=N,
end_line=M)`. The line numbers are the value's own. A `json_path` or `toml_key` value of a real
file is paged on the file's path the same way, with no handle. `next` repeats the path and the
value's line numbers, and the key too unless it is very long. A real file keeps one `@file_*`
handle for every read of it (whole, range or markdown section) for as long as the pool holds it.
When the file changes, the handle follows it. The first `run_command` that reads the handle then
reports `↻ … refreshed from disk`. An evicted handle is refused as not found, so re-run the
command. A
larger output is kept as a prefix whose last line counts the kept and omitted lines: every
`read_file`, `grep` or `run_command` of its handle carries `buffer_truncated`, and `json_path`
cannot read a `@tool_*` kept that way.

