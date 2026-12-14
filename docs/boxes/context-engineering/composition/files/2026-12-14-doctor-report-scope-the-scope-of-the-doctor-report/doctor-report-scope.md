### doctor — the report's scope
<!-- serves: librarian.doctor -->

The report is project-scoped; a foreign finding appears only when a local document
cites it. File checks read each scope checkout (`project` adds a worktree's main checkout, `repo`
every checkout, `umbrella` every member) from its own derived index; no other checkout is read.
`summary.served` names each checkout's source (`derived`,
`not_opted_in`, `pending`, `failed`); `pending` and `failed` are checked by nothing: no row of
their checkout is read. A `not_opted_in` checkout gets no check, and
`summary.not_opted_in_remedy` names the line to commit. Rows
name documents by `key`, relative `path` (+ `checkout`). The key checks `duplicate_key` (one row
per holder: `by_check` counts holders) and `invalid_key` judge a checkout's keys whole, not by
project; the augmentation checks `augmentation_declaration_unparseable`,
`augmentation_declared_but_absent` and `sidecar_unparseable` are project-scoped like the rest.
All five run per `derived` checkout and are `by_check` keys
once they ran on at least one checkout; `summary.not_run` lists the `pending` and `failed`
checkouts, not `not_opted_in`, under these checks.

