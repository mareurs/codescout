# `doc(action="move")` — Rename a Document

Renames a document's file and rewrites the `[[old-key]]` citations of the other documents and of the moved file itself. It is a file operation: it reads and writes no catalog row, it changes no byte of the moved file except its own `[[old-key]]` and `[[old-key:TOKEN]]` citations, and its answer names no 16-hex id.

## Usage

```json
doc(action="move", id="my-tracker", new_rel_path="docs/archive/my-tracker.md")
```

### Parameters

| Parameter | Required | Description |
|-----------|----------|-------------|
| `id` | yes | The document's key (`my-tracker` or `[[my-tracker]]`), resolved over the derived index of the session's own checkout. A 16-hex id is refused. |
| `new_rel_path` | yes | Destination path relative to the repository root; it must not exist |

The checkout must have opted in to the derived index (`doc` writes are refused otherwise, before any change). A session in a linked worktree moves its worktree's file.

### Response

```json
{
  "old_key": "my-tracker",
  "new_key": "my-tracker",
  "key_changed": false,
  "key_citations_rewritten": [],
  "key_citations_failed": [],
  "key_rewrite_skipped": null,
  "outbound_links_rewritten": 0,
  "outbound_links_failed": null,
  "path_citations_rewritten": [],
  "path_citations_failed": [],
  "stage_also": [],
  "old_abs_path": "/repo/docs/trackers/my-tracker.md",
  "new_abs_path": "/repo/docs/archive/my-tracker.md",
  "stage_together": ["/repo/docs/trackers/my-tracker.md", "/repo/docs/archive/my-tracker.md"],
  "inbound_path_citations": [],
  "inbound_path_citation_count": 0,
  "inbound_citations_cleared": [],
  "inbound_citations_recorded": [],
  "citation_stem_preserved": true,
  "stage_hint": "…",
  "moved": true
}
```

## What it does

1. Resolves the document over the derived index and refuses a call that cannot move it, before any change: a destination that is spelled outside the repository, passes through a link out of it, or exists; a source below a link directory that leaves the repository; a file that cannot be read as text; a `fixed` or `mitigated` bug moved under `archive/` without its fix anchor; a destination that is one of codescout's protected config files.
2. Creates any missing parent directories, then renames the file without replacing: a file that appears at the destination after the check is refused, with the file still at the source.
3. When the move changes the folder, points the relative links of the moved file at the places their targets are, from where the file now sits (`outbound_links_rewritten`; a `#fragment` stays, a URL, an anchor and an absolute path are left alone, and a file the write door refuses is named in `outbound_links_failed`). The links of other files to the moved file are edited by step 5.
4. When the move changes the key, rewrites the `[[old-key]]` and `[[old-key:TOKEN]]` citations of the markdown documents of the checkout, the moved file included (`key_citations_rewritten`; a file the write door refuses is listed in `key_citations_failed`, and a rewrite that would be ambiguous is withheld with its reason in `key_rewrite_skipped`).
5. Points the path citations and the relative links of the other files at the new path (`path_citations_rewritten`, with a count per file; a `#fragment` stays). It edits a markdown file of the key space that the checkout lists and that is no record, and never a frontmatter: a file whose frontmatter names the old path, and a file the write door refuses, are named in `path_citations_failed`, for you to edit by hand. A file that is not markdown, such as source code, is not edited.
6. Lists the files that mention the old path (`inbound_path_citations`), edited or not. `inbound_citations_recorded` names the listed files that are records: an archived document, a dated snapshot, or a path that a rule of `.codescout/librarian.toml` marks `time_scope = "dated_snapshot"` (any file type, so an audit log or a preregistration can be declared). A record states what was true when it was written: its old path stays. A file that no rule matches is live.

Git sees a rename plus the edited citers: stage both halves of the move and every file in `stage_also` together (`stage_hint`).

## Error cases

- Destination already exists → recoverable refusal; the file stays at the source
- A key that names no document, or several → recoverable refusal naming the field
- A source that is a symbolic link (to a file or a directory), a directory, or not UTF-8 text → recoverable refusal; nothing moves
- A checkout that has not opted in → recoverable refusal naming the line to add to `.gitignore`

## When to use

Use `doc(action="move")` whenever you reorganize a tracker or archive it to a different directory: a bare `git mv` rewrites no citation.
