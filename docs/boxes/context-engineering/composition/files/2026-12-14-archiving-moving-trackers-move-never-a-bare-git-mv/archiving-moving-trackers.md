## Archiving / Moving Trackers
<!-- serves: doc.move, doc.delete -->

Relocate or archive with `doc(action="move", id=<key>, new_rel_path=…)`, never a bare `git mv`.
`move` renames the file, changes no byte of it except its own `[[old-key]]` and
`[[old-key:TOKEN]]` citations. A move that changes the key rewrites the
`[[old-key]]` and `[[old-key:TOKEN]]` citations of the checkout's documents, the moved file
included (`key_citations_rewritten`).
A bare `git mv` rewrites no citation. `move` needs a checkout that has opted in, and
refuses an existing destination.

