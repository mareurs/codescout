---
kind: entry
status: taken
title: 'promote out of a typed collection advises promoted: terminal, which a typed readme refuses; root check stays silent on the broken readme'
claimed_by: claude:687561836673
created: 2026-12-13
entry_kind: bug
log:
- '2026-12-13 open created codescout:581c036b-ff07-4884-b1bc-581260ce2bc0'
- '2026-12-15 open -> taken codescout:83b5217b-1abc-4949-81c7-2d2c5fed9f4c'
- '2026-12-15 edited:claimed_by codescout:83b5217b-1abc-4949-81c7-2d2c5fed9f4c'
severity: med
status_since: 2026-12-15
---

**What happens:** codescout 0.15.0, a scratch repository. A collection made from the `issues` template (type `bug`) holds one entry.

```
$ codescout box quality/bugs promote 2026-12-13-a-bug --to runtime/runtime
NOT DONE — box `quality/bugs` does not declare the status `promoted`, so an entry cannot be promoted out of it
add the line `promoted: terminal` to the statuses of the readme of box `quality/bugs`
```

Following that advice (a `statuses:` block with `promoted: terminal` after `type: bug`):

```
$ codescout box quality/bugs promote 2026-12-13-a-bug --to runtime/runtime
NOT DONE — the collection cannot be loaded: docs/boxes/quality/bugs/readme.md: `statuses` belongs to the type, and the readme names bug, delete `statuses`; fix each problem named
$ codescout box check
check: runtime/runtime (docs/boxes/runtime/runtime) and the root box. ... no findings.
```

**Two defects:** the first refusal names a remedy that the type rule forbids, so an entry of a typed collection can never be promoted and the advice sends the agent into a second refusal; and the root `box check` reports nothing about a collection readme it cannot load.

**Fix:** either a core type gains a `promoted` terminal status (or the type system allows it), or the refusal of a typed source says that promotion out of a typed collection is not possible and names the alternative. The root check should report an unloadable collection readme.

**Seen by:** claude-plugins plan `docs/superpowers/plans/2026-12-13-box-layout-current-box-model.md`, Task 4 Step 1 measurement (branch `box-layout-current-box-model`).
