## Body Editing Surfaces

Write a tracker's body with `patch={body_edits: […]}`, the default for tracker maintenance, or
with `patch={body: "…"}` for a first body or a deliberate rewrite. `edit_file` refuses a ledger
(a document that declares an `entry_prefix`) on every path (heading grammar, `edits[]`,
`insert`, `old_string`/`new_string`, `replace_all`) and points back at `doc(action="update")`;
any other document is edited directly.

