---
kind: entry
status: in-force
title: A fix for a race that the server's write guard already prevents
anchors:
- src/server.rs sha256:0f9156cc33f8d6d73bf42afdbf6ed6331688110bf41a9c3127181aae3c461a1a
created: 2026-12-24
entry_kind: reference
log:
- '2026-12-24 new created codescout:9bb52739-139c-415c-b94d-93334dcc2d2c'
- '2026-12-24 new -> in-force codescout:9bb52739-139c-415c-b94d-93334dcc2d2c'
- '2026-12-24 in-force confirmed codescout:9bb52739-139c-415c-b94d-93334dcc2d2c'
revisit_by: 2027-03-24
status_since: 2026-12-24
---

## F-7 — A fix for a race that the server's write guard already prevents

**Status:** open

**Valid:** dated 2026-11-17

**Observed:** Bug `e620f5f67712182b` said two parallel `doc(create)` calls in different collections can share a key. Two reviewers read it from the code. I then built a fix (a catalog-lock check, later a `KEY_GATE`), mutation-tested it, gated it green and had an Opus review it. The review found a real defect in my design, but not that the fix was needless. A peer session found it: every `doc` create runs under the server's write guard (`CodeScoutServer::acquire_write_guard_if_writing`, `src/server.rs`: an async mutex plus the `.codescout/write.lock` flock, held for the whole call), so two creates in one project root never overlap, across processes too. My tests called the inner `call(&ctx, args)`, below that guard, so the "reproduction" (two documents in round 0) showed a world the server never allows.

**Expected:** A race found by reading one module is checked against the layers above it before it is called a bug or fixed.

**Cost:** One design, a review, three gate runs (about 8 minutes each), a merge into the branch, and an unmerged branch. The false claim "two server processes can still overlap" reached a bug file, a commit message and a report to the operator.

**Root cause of the miss:** Every reviewer and I read `check_key` and `write_new`. No one asked what runs above `call`. A mutation test proves that the code under test matters at the level where the test calls it. It does not prove that production reaches that level concurrently.

**What worked:** The operator-side rule "always verify" caught it late: reading `acquire_write_guard_if_writing` and `is_write_call` settled it in two calls. The peer's uncommitted edit also stopped the fast-forward, because the main checkout refused to overwrite it.

**Rule:** Before fixing a concurrency bug in a tool body, read where the server dispatches that tool and what it holds (`is_write` and the write guard). A test that calls the tool body directly must say which guard it bypasses.

**Disposition:** The fix branch `feat/key-uniqueness-race-20261117` is not merged. The bug stays `wontfix` (peer's closure).

**Index row:** | F-7 | 2026-11-17 | med | process-gap | open | **A fix for a race that the server's write guard already prevents** — the reproduction called the tool body below the guard; three gate runs and a review did not ask what runs above `call` |

**Promoted from:** [[2026-11-17-a-fix-for-a-race-that-the-server-s-write-guard-already]]
