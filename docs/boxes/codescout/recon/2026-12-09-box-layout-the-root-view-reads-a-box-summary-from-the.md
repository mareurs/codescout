---
kind: entry
status: done
title: 'box-layout: the root view reads a box summary from the frontmatter key, not from the readme body'
closed: 2026-12-24
created: 2026-12-09
entry_kind: friction
log:
- '2026-12-09 open created codescout:97821387-518c-4fff-b9c7-a07bac4fa3ef'
- '2026-12-24 open -> done codescout:f89fb351-d513-4860-a36f-08913d1233cd'
status_since: 2026-12-24
---

**What happened:** the spec and plan of the default box layout (2026-12-09) said the root view "already prints" the lead line of a box readme as the box summary, and Task 1 wrote the filing rule into the body. The Opus task review found it: `box_list` (`src/cli/boxes/open.rs:1117-1121`) reads `box_readme(..).summary`, and `parse_box_readme` (`src/librarian/lifecycle/box_folder.rs:87-94`) takes it from the frontmatter key `summary` only. `box_group` prints it only for a box of several collections. A collection summary does come from the first sentence of its body (`open.rs:758-760`), so the two summaries differ.

**What I did:** ruled that the rule is written as `extra.summary` through the door (`create_lifecycle.rs:396-417`), corrected the spec and the plan (commit 0e4bebb38 on branch box-default-layout), and sent the implementer a fix round. My earlier survey had shown `summary: None` for every box in `codescout box --json`; I did not follow that up before writing the spec.

**Worth keeping:** before a design says "the view already prints X", read the function that prints it. A `None` in a JSON listing is a question to answer, not a detail.

## Closed

The work it describes has ended. Spec and plan of the default box layout were corrected. (commit 0e4bebb38)
