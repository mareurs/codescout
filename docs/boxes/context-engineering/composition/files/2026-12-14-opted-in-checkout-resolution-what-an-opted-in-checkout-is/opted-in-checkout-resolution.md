## Opted-in checkout

A checkout opts in with the line `/.codescout/derived.db*` in its root `.gitignore`; the first
box made there adds it. Commit it. There
`update` and `delete` resolve `id` as a key over the derived index and edit the file in the
session's own checkout; from a linked worktree that is the worktree's file.
`update` and `delete` write the file only. `augment` resolves `id`
the same way and is refused with the line that names the sidecar file, in a linked worktree too.
`append_entry` resolves `id` the same way and allocates from the ledger's file, so two
worktrees can issue one id: the merge of their branches shows it, as a conflict at one anchor
or as `entry_defined_twice` at two. `create`, `update`, `move`, `delete`, `augment`,
`append_entry`, `event_create`, `link` and `rekey_prefix` in a checkout that has not opted in
are refused, with the line to add;
so is a 16-hex id in any field (an `id`, a link end, an event target, a cite): name the
document by its key (a cite by its key, `<key>:<TOKEN>` or path); a file the key space keeps out
has no key. A `create` writes the session's own
checkout.
`update` checks an entry-prefix claim against the documents of the checkout, in a worktree too.

