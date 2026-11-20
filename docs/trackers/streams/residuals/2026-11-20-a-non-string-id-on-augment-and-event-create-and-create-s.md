---
kind: entry
status: open
title: A non-string id on augment and event_create, and create's collection-mode hint, are still refused under the old lead
created: 2026-11-20
direction: code-mode
entry_kind: residual
log:
- '2026-11-20 open created codescout:65d9443f-3f79-48a6-b3a9-0aaf1d44c2d2'
source: docs/issues/2026-11-20-a-wrongly-typed-doc-parameter-is-refused-under-a-message-that-says-the-action-requires-id.md
status_since: 2026-11-20
---

The fix for bug 05500cbbe1cf030a (landed `a517969d4` and `31f141181`) routes every action that parses its `Args` through `deser_error`, which tells a wrong type from a missing field. Two paths stay outside it. Both were read in the code; neither was run.

**1. A non-string `id` on `augment` and `event_create`.** `flatten_event_args` and `flatten_augment_args` (`src/librarian/tools/artifact.rs`, lines 11 and 36) read `args["id"].as_str()` and answer `requires 'id'` when that is `None`. `id = 5` is `None`, so the call carries an `id` and is told it requires one. It is the same defect class as the bug, on a path that never reaches serde.

**2. `create` in collection mode.** The serde path of `create` (`parse_args`, `src/librarian/tools/create.rs`) passes `CREATE_HINT`, the plain-create example (`rel_path`, `kind`, `title`, `body`), for every serde error. A wrongly typed `collection` is a collection-mode call, and its hint shows the wrong example.

**What closes it:** (1) tell a missing `id` from a non-string one in the two flatten functions and name the type, with a table row for each in `a_wrongly_typed_argument_is_not_refused_as_a_missing_one`; (2) choose the hint for a `create` serde error by whether `collection` is present in the arguments, with a test that asserts the hint of a wrongly typed `collection`.

**Instrument limit:** the review that found both read the code and ran nothing; the runtime texts above are not measured.
