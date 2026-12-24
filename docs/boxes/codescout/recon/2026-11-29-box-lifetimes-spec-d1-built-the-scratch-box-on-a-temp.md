---
kind: entry
status: done
title: 'box-lifetimes spec: D1 built the scratch box on Lifecycle::Temp and Lifetime::Scratch, which two commits removed three days later'
closed: 2026-12-24
created: 2026-11-29
entry_kind: friction
log:
- '2026-11-29 open created codescout:8c541498-0714-4837-82e3-307dbc08b5d7'
- '2026-11-29 edited:title codescout:8c541498-0714-4837-82e3-307dbc08b5d7'
- '2026-12-24 open -> done codescout:f89fb351-d513-4860-a36f-08913d1233cd'
status_since: 2026-12-24
---

**What happened:** the 2026-11-21 spec said a scratch box is a `Temp` collection at `docs/trackers/temp/scratch/` under the resident root, loaded with no loader change. On 2026-11-24 commit `a9c76f40f` (box collections design) made `lifetime` a readme key with `Lifetime { Ledger, Stream }`, and removed `Lifecycle::Temp` and `templates::Lifetime::Scratch` as unused. `take_lifetime` (`src/cli/boxes/templates.rs:168`) now refuses `lifetime: scratch`, and a `docs/trackers/temp/` folder makes every box command refuse with `OLD_LAYOUT` (`src/librarian/lifecycle/layout.rs:24`). The spec was amended on 2026-11-29 (`5ae8c49ca`) without this, and the passover first framed it as an unverified layout question; the operator's prompt "check for temp" caught it.

**What I did:** rewrote D1 § How the binary sees it with the current facts and two shapes, (a) `Lifetime::Scratch` back as a third value (recommended) or (b) a stream that the second root makes scratch, and named the choice in step 2 of [[2026-11-29-session-scratch-box-build-step-3-of-the-box-lifetimes-spec]] (commit `b28c78d6a`).

**Worth keeping:** when you amend a spec that is more than a few days old, read the mechanism paragraph against the code, not only the paragraphs you change; a later design may have removed the substrate it names.

## Closed

The work it describes has ended. Spec was amended; the site is recorded in claim-decay.

Evidence: docs/boxes/quality/claim-decay/2026-11-29-a-spec-s-mechanism-paragraph-named-lifecycle-temp-and.md
