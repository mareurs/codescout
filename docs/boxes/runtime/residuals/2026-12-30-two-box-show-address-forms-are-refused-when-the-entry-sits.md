---
kind: entry
status: done
title: Two box show address forms are refused when the entry sits in another collection
claimed_by: 9bb52739
closed: 2026-12-30
created: 2026-12-30
entry_kind: residual
log:
- '2026-12-30 open created codescout:9bb52739-139c-415c-b94d-93334dcc2d2c'
- '2026-12-30 edited:claimed_by codescout:9bb52739-139c-415c-b94d-93334dcc2d2c'
- '2026-12-30 open -> done codescout:9bb52739-139c-415c-b94d-93334dcc2d2c'
status_since: 2026-12-30
---

Identified after `box-measures-show-and-wave7-residuals` (`b6eb48ca7`): two read-only `show` calls are still refused although the entry exists in another collection: `codescout box show two/halves` (when an entry title contains `/`, pre-existing) and `codescout box q/one show q/<entry of q/two>`.

**Next step:** Handle both forms in `src/cli/boxes/root.rs` and `src/cli/boxes/on_box.rs` with unit tests.

## Closed

Fixed in 32538116b, bd21b262f, and 6694d98a7 (merged into experiments): box show two/halves (and box two/halves show) resolves entries whose title holds / when the address holds no such entry, and box q/one show q/<entry of q/two> answers from q/two with ran in q/two while write verbs and other boxes refuse with the target collection command.
