---
kind: entry
status: done
title: box prints key runtime-recon for a grouped collection, but codescout box runtime-recon answers NOT SHOWN
closed: 2026-11-25
created: 2026-11-25
entry_kind: friction
log:
- '2026-11-25 open created codescout:f0b4b448-c365-443f-94e2-6926690d6ead'
- '2026-11-25 open -> done codescout:f0b4b448-c365-443f-94e2-6926690d6ead'
status_since: 2026-11-25
---

**What happened:** In claude-plugins, commit 556da22 grouped the collections recon and residuals into the box runtime. `codescout box recon` then prints `in box runtime (key runtime-recon)`. `codescout box runtime-recon` and `codescout box runtime-residuals` both answer `NOT SHOWN — no collection "runtime-recon" has a readme under docs/boxes/<box>/`. Only the bare name (`recon`) and the address (`codescout/recon`) resolve. The root collection of that box has the key `runtime-runtime`. I did not try the citation form `[[codescout-recon]]`.

**What I did:** Nothing in the repository; I read the CLI output only.

**Worth keeping:** An agent copies the key the CLI prints, so the printed key must resolve as a name, or the CLI must print the address that works (`codescout/recon`). Check that `[[<key>]]` citations of a grouped collection resolve before a box is grouped. The key `<box>-<box>` for the root collection reads as a mistake.

## Closed

Fixed in b8ce9d0e1: a collection's readme key (<box>-<collection>) opens the collection. Verified on the rebuilt binary: `box runtime-recon list` opens codescout/recon; `box runtime-nope list` is still NOT SHOWN.
