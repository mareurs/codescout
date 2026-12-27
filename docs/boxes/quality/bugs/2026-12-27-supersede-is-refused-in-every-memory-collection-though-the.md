---
kind: entry
status: fixed
title: supersede is refused in every memory collection, though the memory readme tells the agent to use it
anchors:
- src/memory/intent/decisions.rs#undeclared sha256:07e8e480c053e8012dd7fea55a9c8ca18eeae50591883f95b24e4147d3c49211
closed: 2026-12-27
created: 2026-12-27
entry_kind: bug
log:
- '2026-12-27 open created codescout:80327372-c300-4adc-aa9c-a146c530bfbf'
- '2026-12-27 open -> taken codescout:80327372-c300-4adc-aa9c-a146c530bfbf'
- '2026-12-27 taken -> landed codescout:80327372-c300-4adc-aa9c-a146c530bfbf'
- '2026-12-27 landed -> fixed codescout:80327372-c300-4adc-aa9c-a146c530bfbf'
severity: med
status_since: 2026-12-27
---

**Summary:** `codescout box memories/<category> supersede <old> --title T --text body -` is always refused, though the readme of every `memory` collection names it as the way to replace a memory.

**Reproduction (2026-12-27, installed binary b4a47b892, a new repository with `memories/infra/ci`):**

```
$ codescout box memories/infra/ci supersede ci-runner --title "CI runner 2" --text body -
NOT DONE — `supersede` cannot file a decision in box `memories/infra/ci`: box `memories/infra/ci` does not declare the entry kind `decision` (it declares: memory); add `decision` to `entry_kinds:` in docs/boxes/memories/infra/ci/readme.md
[exit 2]
```

**Cause:** `undeclared` and `box_supersede_tracked` (`src/memory/intent/decisions.rs`) accept only the kind `decision`. The core type `memory` (`src/librarian/lifecycle/types/memory.md`) declares `entry_kinds: [memory]` and `superseded: terminal`. The template readme (`src/cli/boxes/templates/memory/readme.md`, "How an entry lives") names the call; 375fd2353 corrected its syntax, not whether it runs.

**The hint is wrong too:** it tells the agent to add `decision` to the readme, against ADR [[2026-12-21-repo-memories-live-in-the-memories-box-with-agent-chosen]] (one type, `entry_kinds: [memory]`).

**Works today:** `add` the new entry, then `close <old> superseded`. That leaves no link between the two.

**Fix direction:** file the replacement in the collection's own judged kind when it declares `superseded: terminal`. A test runs each command that the template readme names.

## Fix provenance

- **SHA:** `9235609a918d8898a12314790a1ea7cc8417920d` (`experiments`)
- **patch-id:** `804b9fe89168816c3e1d13f59bc001daef0427f3`

## Closed

`supersede` takes the kind of the entry it replaces. Regression tests in `tests/cli_box.rs`, red on the old code and green on the new: `supersede_runs_in_every_box_whose_template_readme_names_it`, `a_supersede_that_is_split_names_every_file_it_wrote_on_the_commit_line`, `a_supersede_says_which_declared_field_of_the_old_entry_the_new_one_lacks`, `a_held_anchor_of_a_memory_or_a_law_offers_supersede_and_binds_it`.
