---
kind: entry
status: open
title: '`edit_code action=insert` takes the ANCHOR in `symbol`, while an `anchor` param also exists'
created: 2026-08-06
entry_kind: friction
status_since: 2026-11-02
---

### U-34 — `edit_code action=insert` takes the ANCHOR in `symbol`, while an `anchor` param also exists

**When:** 2026-08-06. Inserting a new function after an existing one.

**Tried:** `edit_code(action="insert", path=…, anchor="is_module_path", position="after", body=…)`
→ `missing 'symbol' parameter`. Then
`edit_code(action="insert", symbol="is_path_segment", anchor="is_module_path", position="after", …)`
— reading `symbol` as "the symbol I am creating" — → `symbol not found: is_path_segment`.
Third attempt, `symbol="is_module_path", position="after"` with no `anchor`, succeeded.

**Got:** two failed calls to learn that for `insert`, `symbol` names the **existing
anchor**, and `anchor` is either an alias or inert. The error messages are individually
correct and jointly misleading: the first says a required param is missing without
saying what it should contain, and the second confirms `symbol` is looked up as an
existing symbol — which only makes sense once you already know the answer.

**Cost:** 2 round-trips, one of them re-transmitting a ~16-line body.

**Fix idea:** either drop `anchor` from the schema, or make `insert`'s `symbol`
description read "the EXISTING symbol to insert relative to". A one-line hint on the
`missing 'symbol'` error ("for action=insert, `symbol` is the anchor") would have cost
zero round-trips. Kin [[codescout-usage-frictions-2026-q2:U-26]] (action grammar learned via sequential errors).

**Status:** open, mostly fixed (checked 2026-11-02: schema and refusal read, tool not called). `anchor` is gone from the `edit_code` input schema, and the `missing 'symbol'` refusal now carries a hint with an example. Still open: the `symbol` description says only "Symbol name-path" and never says that for `insert` it is the EXISTING anchor, so the misread is still possible.

---
