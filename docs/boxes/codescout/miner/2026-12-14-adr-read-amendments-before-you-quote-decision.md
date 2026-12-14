---
kind: entry
status: open
title: 'ADR: read Amendments before you quote Decision'
created: 2026-12-14
entry_kind: lesson
log:
- '2026-12-14 open created codescout:a5e0a5d8-272a-495c-b0fb-f7cdc17533f8'
status_since: 2026-12-14
---

**Rule:** Before you quote the Decision or Consequences of an ADR, read its Amendments section; an amendment replaces the text above it where the two disagree.
**Applies when:** an ADR file has an "Amendments" heading and you cite it for a number, a default or a scope.
**Because:** [[2026-11-23-repo-memories-live-in-boxes-only-with-an-entry-cap-a]] says "default 8 KB" in Decision, but its Amendment 3 says "No default cap", and the code follows the amendment.
