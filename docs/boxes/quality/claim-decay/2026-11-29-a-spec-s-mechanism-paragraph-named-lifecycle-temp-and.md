---
kind: entry
status: check-proposed
title: A spec mechanism paragraph named Lifecycle::Temp and Lifetime::Scratch after two commits removed them, and nothing re-checks a spec against the code
created: 2026-11-29
entry_kind: claim
log:
- '2026-11-29 open created codescout:8c541498-0714-4837-82e3-307dbc08b5d7'
- '2026-11-29 open -> check-proposed codescout:8c541498-0714-4837-82e3-307dbc08b5d7'
- '2026-11-29 edited:title codescout:8c541498-0714-4837-82e3-307dbc08b5d7'
status_since: 2026-11-29
---

**Site:** `docs/superpowers/specs/2026-11-21-box-lifetimes-templates-promotion-design.md`, D1 § How the binary sees it, as it stood before `b28c78d6a` (2026-11-29).

**Asserted:** a scratch box is a `Temp` collection at `docs/trackers/temp/scratch/` under the resident root, loaded with no loader change; the `scratch` template carries `exit_when` because `parse_schema` requires one for `Temp`. **Actual:** on 2026-11-24 commit `a9c76f40f` left `schema::Lifetime { Ledger, Stream }` and removed `templates::Lifetime::Scratch` as unused, and commit `221f46ca4` removed the enum `Lifecycle` with `Temp`; `take_lifetime` (`src/cli/boxes/templates.rs:168`) refuses `lifetime: scratch`, and a `docs/trackers/temp/` folder makes every box command refuse with `OLD_LAYOUT` (`src/librarian/lifecycle/layout.rs:24`). State: decayed (true when written on 2026-11-21).

**Repair trigger:** none. The author of `a9c76f40f` checked that no template declared `lifetime: scratch`, not that no spec rested on the variant; an amendment on 2026-11-29 (`5ae8c49ca`) rewrote D4 and did not re-read D1. The operator's prompt "check for temp" found it.

**Detectable by:** an anchor on the spec at `src/cli/boxes/templates.rs#Lifetime` and `src/librarian/lifecycle/layout.rs#Lifecycle`, judged at commit time; proposed in `docs/superpowers/specs/2026-11-29-anchored-specs-design.md` (S4, test 1 replays this commit).

**Narrated in:** `codescout/recon` [[2026-11-29-box-lifetimes-spec-d1-built-the-scratch-box-on-a-temp]].
