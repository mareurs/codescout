# Test log

Build `afac1bb72`. "Measured" = run by the agent that filed it. Subagent-only observations are not
filed (see `deliverables/smoke-test-report-2026-11-17.md` § Not sent).

| Scenario | Expected | Result | Finding |
|---|---|---|---|
| build | release build of afac1bb72 succeeds | pass: 4m17s, clean tree, `version` reports afac1bb72 not dirty | |
| connect | /mcp shows codescout connected, new binary | pass: `workspace(status)` reports afac1bb72; old server left running | A-003 |
| workspace | activate prewarms LSP, returns hints | activate and status work; status is ~5 KB + a 4 KB guide; activating a fixture with `languages: []` removed three tools for all callers; the home-root pin is ignored while another project is default | A-010, A-011, A-017 |
| symbols | overview and body lookup correct | overview/body correct; invalid `kind` ignored, `limit=0` read literally | A-015 |
| read_file | markdown heading map, line ranges | heading map and ranges correct; a negative `start_line` names the wrong parameter | A-015 |
| grep | matches, limits honoured | matches and floors correct; multi-line pattern gives a bare zero; invalid regex falls back to literal without a reason | A-015 |
| tree | listing | missing path, file path, `max_depth=0`, `limit=0` all answer "(empty directory)" | A-005 |
| edit_code | replace/insert/rename correct | replace guard good (syntax, empty body); `remove` ignores callers; `rename` accepts invalid names, under-reports leftovers; `replace` flattens CRLF | A-006, A-007, A-008, A-009 |
| create_file | new file, gate for outside paths | trailing slash makes a file; symlink to an unapproved directory writes without ack | A-012, A-013 |
| call_graph | callers/callees, fresh after outside edit | first calls time out at 30 s (cold server), `0 edges` under a warning; "fresh after outside edit" not tested | A-016 |
| references | complete, sensible warnings | works after warm-up; summary shows shown-subset per-file counts | A-016, A-017 |
| semantic_search | relevant hits, index ready | index 662 commits behind (on purpose); `limit` edge cases and no score | A-014 |
| doc find/get/create/link | catalog answers, sorted link lines | find/get/create work; bad-id message thin; collection create re-injects flat-tracker guide; `link` not tested | A-017 |
| memory | list/read/recall/write | list/read/write work; recall scores flat, heading-only content, mixed timestamps | A-017 |
| index | status, incremental build | catch-up build progress shows 0/0 (A-002); after a cancel and restart the next build resumed (chunks 131,538 -> 139,730, no reset); cancel cannot stop a build running elsewhere (A-004); root cause read from code (see report) | A-002, A-004 |
| run_command | buffers, background wake | buffers, head/tail summaries, background job and wake all pass; `cat` on source blocked with a clear hint | |
| onboarding | repo-name question bounded | not re-run in this pass | |
| cutover plan on a copy | read-only dry run on a catalog copy | not run | |
| B-1..B-13 re-check | each: still happens / gone / not testable | not run: the list was not found in the repository or in this folder | |
| subagent flow | skill reaches subagents; shell works in a subagent | reporting skill loads in subagents (written for a main session); tools are deferred so each subagent needs a ToolSearch; shell works (A-105 holds) | report § 4 |
