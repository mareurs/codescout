---
kind: entry
status: fixed
title: box new memory with a nested category makes a box outside memories
anchors:
- src/cli/boxes/new.rs#resolve_target sha256:386a139c73e6700690dad13ad36b8c83d54a92dad740dcb2f5d84ba61e8bab35
closed: 2026-12-27
created: 2026-12-27
entry_kind: bug
log:
- '2026-12-27 open created codescout:80327372-c300-4adc-aa9c-a146c530bfbf'
- '2026-12-27 open -> taken codescout:80327372-c300-4adc-aa9c-a146c530bfbf'
- '2026-12-27 taken -> landed codescout:80327372-c300-4adc-aa9c-a146c530bfbf'
- '2026-12-27 landed -> fixed codescout:80327372-c300-4adc-aa9c-a146c530bfbf'
severity: low
status_since: 2026-12-27
---

**Summary:** `codescout box new memory infra/ci` makes the box `infra` with the collection `ci`, not `memories/infra/ci`. The memory is then outside the memories box.

**Reproduction (2026-12-27, installed binary b4a47b892, a new repository):**

```
$ codescout box new memory infra/ci --title "CI facts"
created docs/boxes/infra/ci/readme.md from template memory
made the box infra (title "Infra"); change its title in docs/boxes/infra/readme.md
$ codescout box memories list
NOT SHOWN — no collection "memories" has a readme under docs/boxes/<box>/
```

`codescout box new memory research` goes to `memories/research`, and `codescout box new memory memories/infra/ci` to `memories/infra/ci`.

**Why an agent makes this call:** the template readme says "Make a new category (including nested paths) with `codescout box new memory <category>`", so `infra/ci` is a nested category.

**Effect:** `codescout box memories list` does not show it, and `MapSources::has_memories_box` (`src/map/mod.rs`) looks for the prefix `memories/`, so in a repository with no other category the map and onboarding still see no memories box.

**Cause:** `resolve_target` (`src/cli/boxes/new.rs`) reads any key with a `/` as a full address ("An address always wins").

**Fix direction:** the smallest is the readme text: name the full address `memories/<group>/<category>` for a nested category. The other is to put a template's default box before an address whose first part is no existing box; that changes the rule for every template with a default box.

## Fix provenance

- **SHA:** `9235609a918d8898a12314790a1ea7cc8417920d` (`experiments`)
- **patch-id:** `804b9fe89168816c3e1d13f59bc001daef0427f3`

## Closed

The memory readme gives the full address `memories/<group>/<category>`. The resolver is unchanged: its rule holds for every template with a default box. Regression test: `the_memory_readme_names_an_address_that_keeps_a_nested_category_in_memories` (`tests/cli_box.rs`).
