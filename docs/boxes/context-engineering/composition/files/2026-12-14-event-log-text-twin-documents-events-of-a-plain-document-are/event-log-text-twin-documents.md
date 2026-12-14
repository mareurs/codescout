A document that is not a ledger or a collection index keeps its `note`, `verdict`, `intent`,
`reviewed` and `external_signal` events as text: one `### <kind> — <UTC time> — <author>` section
each under a closing `## Events` heading. The event is that section: no row is written,
`text_twin` is `written`, and the default parent is the document's newest event. A ledger (it
declares `entry_prefix` or an augmentation, or it is a `kind: tracker` document with two or more
`## F-3 — …` entry headings), a collection index (`kind: collection`) and a document whose
frontmatter does not parse are refused: no event is recorded, and the refusal says where to record
it instead. So is a document that code or a harness reads by content (a file under a dot
directory, a page of an mdBook, a root `CLAUDE.md` or `AGENTS.md`, a file named by `include_str!`
in a Git-tracked Rust source), a ledger under a dot directory included, and so is a kind with no
text: `status_change` and `field_patch` (use `doc(action="update")`) and `superseded_by` (use
`doc(action="link", rel="supersedes", src_id=<newer doc>, dst_id=<this doc>)`; a lifecycle entry takes no
superseding link: set its status with `doc(action="update")` and cite the successor in its body). Any other
document takes the text, whether or not it carries `single_writer`. A verdict's
`resolves_intent_event_id` names an `intent` of the same document, resolved once.
`event_create` resolves the `id` and each `also_mutates` item over the checkout's own derived
index and writes its own files: from a linked worktree a document the
worktree has no file for is refused, by its key or by the main checkout's id,
and a worktree copy that is a ledger refuses a note although the main checkout's file is plain.

