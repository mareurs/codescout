---
kind: entry
status: open
title: 'Transcript search: backend fix 5cec737ab shipped; three checks and one gap left open'
created: 2026-12-02
entry_kind: note
log:
- '2026-12-02 open created codescout:3586c86b-d57b-4771-824c-66e53a18c832'
status_since: 2026-12-02
topics:
- transcripts
---

Fixed 2026-12-02 in 5cec737ab: `transcripts sync|search` now always use the directory sqlite-vec store (RetrievalClient::from_env_on, index_project_on). Before, a server-stack build resolved Qdrant and `search` answered `0 of 3 hits in the nearest 0 chunks` on a 215,739-chunk index.

Open:
1. The gate was not re-run after the test was limited to cfg(feature=remote-embed) (lean lane `--no-default-features` red before that cfg). Re-run ./scripts/gate.sh once peers commit their work.
2. The gate was red on two peer tests (prompts::tests::claude_md_and_system_prompt_budgets_have_no_slack, server::tests::a_refusal_that_does_not_name_doc_adds_no_door_note_when_doc_is_not_an_mcp_tool); the peer notice names 7e00a9210 (ProjectStatus.doc_over_mcp). Not mine, not checked after their commit.
3. Quality was only sampled by hand (operator-speaker query, day filter, profile filter, bad --since and --speaker); the 22 gold questions were not re-run on this build.
4. Gap: a result with 0 chunks examined carries only the scope note; it does not say the store may be empty or the wrong backend. Same silent zero as the bug above if the cause returns by another path.
