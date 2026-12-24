---
kind: entry
status: open
title: 'prompt tests: run one pilot of the arm that should fail before you register the rule'
created: 2026-12-24
entry_kind: lesson
log:
- '2026-12-24 open created codescout:f89fb351-d513-4860-a36f-08913d1233cd'
status_since: 2026-12-24
---

**Rule:** Pilot the arm without the text first. When it does not fail, register `NO MEASURED DIFFERENCE` with its limit (model, profile, hooks) as an allowed outcome, and do not hunt for a stimulus on which it fails. A change to text that codescout serves needs no merge: build two release binaries from one commit, one with the old text, and start each through `setup.mcp_config` of the scenario. Worked examples: A-70 (two binaries) and A-72 (a `CLAUDE.md` line) in `codescout box prompt-hamsa`.

**Applies when:** you test a line of `CLAUDE.md`, a guide, a tool description or `server_instructions`.

**Because:** [[2026-12-15-claude-md-tests-pilot-the-no-text-arm-of-a-claude-md-line]] [[2026-12-15-prompt-tests-test-an-unmerged-prompt-change-with-two]] [[2026-12-15-claude-md-tests-pilot-the-no-text-arm-before-the-pre]] [[2026-12-15-prompt-tests-two-binaries-built-off-one-tree-test-an]]
