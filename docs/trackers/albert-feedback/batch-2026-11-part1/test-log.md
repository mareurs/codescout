# Test log

| Scenario | Expected | Result | Finding |
|---|---|---|---|
| build | release build of afac1bb72 succeeds | pass: 4m17s, clean tree, `version` reports afac1bb72 not dirty | |
| connect | /mcp shows codescout connected, new binary | pass: `workspace(status)` reports afac1bb72; old server left running | A-003 |
| workspace | activate prewarms LSP, returns hints | | |
| symbols | overview and body lookup correct | | |
| read_file | markdown heading map, line ranges | | |
| grep | matches, limits honoured | | |
| edit_code | replace/insert/rename correct | | |
| call_graph | callers/callees, fresh after outside edit | | |
| references | complete, sensible warnings | | |
| semantic_search | relevant hits, index ready | | |
| doc find/get/create/link | catalog answers, sorted link lines | | |
| memory | list/read/recall/write | | |
| index | status, incremental build | running: catch-up build of 662 commits started, progress shows 0/0 | A-002 |
| run_command | buffers, background wake | | |
| onboarding | repo-name question bounded | | |
| cutover plan on a copy | read-only dry run on a catalog copy | | |
| B-1..B-13 re-check | each: still happens / gone / not testable | | |
