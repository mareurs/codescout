When the `hint` cannot guess the payload it holds the placeholder `$.field`, **not a key**; a wrong
path's error lists the real ones. `json_path` addresses `@tool_*` only; `@cmd_*` and `@file_*` are
raw text, so use `grep`, `jq` or line ranges.

