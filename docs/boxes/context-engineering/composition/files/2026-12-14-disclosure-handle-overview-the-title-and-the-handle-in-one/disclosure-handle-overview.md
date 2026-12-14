# Progressive Disclosure

Progressive disclosure, as in Anthropic's Agent Skills: a result too big to inline becomes a handle you query.

A result over the inline budget is stored server-side. The response is an envelope with an
`output_id` handle (`@tool_*`, `@cmd_*`, `@file_*`, `@bg_*`). Read it with
`read_file("@tool_xyz", json_path="$.foo")`, `grep PATTERN @cmd_abc` or a line range. Do not
re-run the tool.

