### Repeating rows live in a box
<!-- serves: doc.append_entry -->

A tracker with repeating rows keeps its records in a box, not in augmentation params:
codescout does not write params. Record a row with `codescout box <box> add`. A ledger
that still holds params is moved into a box with `codescout trackers` (the
`migrating-trackers` skill). `append_entry` with `entry_collection`, `update_entry`,
`doc(action="augment")`, and `doc(action="update")` or `doc(action="create")` carrying `params` or
`entry_collection` are refused before any write.

