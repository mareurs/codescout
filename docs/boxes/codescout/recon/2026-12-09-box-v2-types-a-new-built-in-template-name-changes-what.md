---
kind: entry
status: done
title: 'box-v2-types: a new built-in template name changes what existing untyped boxes that name it serve'
closed: 2026-12-24
created: 2026-12-09
entry_kind: friction
log:
- '2026-12-09 open created codescout:97821387-518c-4fff-b9c7-a07bac4fa3ef'
- '2026-12-24 open -> done codescout:f89fb351-d513-4860-a36f-08913d1233cd'
status_since: 2026-12-24
---

**What happened:** Task 6 added the built-in templates `adr`, `laws` and `residuals`. The pre-flight scan checked the plan's own readmes and found no conflict. It did not check the boxes that already name `template: adr` and have no repository template. `served` (`src/cli/boxes/readme.rs`) adds the body sections of the template a box names, so such a box began to serve the new preset text. The text taught natural verbs (`adopt`, `accept`) that an untyped box refuses, and `box check` gained a "readme over budget" finding (3348 of 3000 bytes) on a clone of claude-plugins `patterns/patterns`. The controller first ruled to accept it (R22). The Task 6 reviewer reproduced the refusals; the ruling was reversed (R23: inherit a typed template only when the box holds its type, with the built-in `issues` as the exception).

**What I did:** Before a ruling on a plan that adds or renames a template, list every readme on the machine that names the template (`grep -rlE '^template:' docs/boxes` in each repository the binary serves) and ask what each serves after the change. A repository template with the same name hides the problem in one repository and not in another.

**Worth keeping:** A built-in name is a public name. Adding one changes every box that already names it, even when no file of that box changes.

## Closed

Learned: the rule or the fact is written where the evidence points. Doc comment states which boxes inherit a named template and why. (src/cli/boxes/readme.rs:50-54 fn inherits)
