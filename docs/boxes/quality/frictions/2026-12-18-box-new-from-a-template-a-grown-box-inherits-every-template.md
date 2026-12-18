---
kind: entry
status: inbox
title: 'box new from a template: a grown box inherits every template section it lacks, so its readme can send writers to the template''s source box'
created: 2026-12-18
entry_kind: friction
friction_kind: other
log:
- '2026-12-18 inbox created codescout:ed4fc7b4-ee55-4681-b51b-c8fc01684e32'
session: ed4fc7b4-ee55-4681-b51b-c8fc01684e32
severity: low
status_since: 2026-12-18
tool: box
---

**What happened:** a box was grown from a root-ledger topic with `codescout box new harness-lessons <box>/<collection>` and given its own intro and `**Grown from:**` line. `compose` (src/cli/boxes/readme.rs) then added every `## ` section of the template the new readme lacked: Kinds, When to write one, How, Statuses. Those sections named the template's original collection (`codescout box <template's box> add ...`) and called it "the one lesson inbox", so the open view of the new box told a writer to file somewhere else.

**What I did:** wrote the four sections into the new readme by hand, so `compose` inherits none.

**Suggested fix:** the box-layout skill's `new:` step for a box candidate says to check the composed view (`codescout box <address>`) for inherited sections that name another box, or `box new` warns when the template body names a collection address other than the new one.

## Now

Fixed in 56acc0d49: box new prints a note naming each section of the template that names another <box>/<collection>; checked with the released binary on 2026-12-18 (context-map template into other/map). fixed-verified waits on scripts/friction-probe.py.
