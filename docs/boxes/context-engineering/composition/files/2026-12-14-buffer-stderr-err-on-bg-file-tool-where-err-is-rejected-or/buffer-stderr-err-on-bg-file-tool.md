`.err` is rejected on `@bg_*` handles, which capture both streams into one log
file — use the bare handle there. On `@file_*` and `@tool_*` it resolves but
finds nothing, because those kinds carry no stderr.



