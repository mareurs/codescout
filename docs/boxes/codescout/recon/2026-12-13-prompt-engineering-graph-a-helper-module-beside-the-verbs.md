---
kind: entry
status: done
title: 'prompt-engineering-graph: a helper module beside the verbs would be a verb and cannot be imported'
closed: 2026-12-24
created: 2026-12-13
entry_kind: friction
log:
- '2026-12-13 open created codescout:475155e2-5664-42bc-ae5e-c201e7800a13'
- '2026-12-24 open -> done codescout:f89fb351-d513-4860-a36f-08913d1233cd'
status_since: 2026-12-24
---

**What happened:** the spec (`docs/superpowers/specs/2026-12-13-prompt-engineering-graph-design.md`, § The verbs) puts the shared code "in one module of the `scripts/` folder", beside the verb files. The code says no: `verb_stem` (`src/cli/boxes/templates.rs:418`) makes every `scripts/<name>.py` a verb, `check_verbs_and_tests` (`:499`) then refuses a template verb without `scripts/tests/test_<name>.py`, and a test there without a verb. `codescout py` runs Python 3.13 with `-P`, so a verb's own folder is not on `sys.path` and a sibling import fails. A subfolder is neither a verb nor an indexed script (`src/cli/boxes/script_index.rs:22`), and `box new` copies it with the rest of `scripts/`.

**What I did:** the plan puts the helper in `scripts/lib/promptgraph.py`; each verb puts `scripts/lib` first on `sys.path`; the helper's tests live in the test files of the verbs that use it.

**Worth keeping:** a box verb's helper module goes in a subfolder of `scripts/`, never beside the verbs.

## Closed

Learned: the rule or the fact is written where the evidence points. Bundle rule: other files under scripts/ are data; a helper in scripts/lib is the live precedent.

Evidence: src/cli/boxes/templates.rs:441; docs/boxes/context-engineering/composition/scripts/lib/promptgraph.py
