## Artifact Model
<!-- serves: doc.get, doc.create -->
<!-- requires: docs/trackers/ — Backing Store, Not a Docs Folder -->

Every artifact is a markdown file with YAML frontmatter: `id`, `kind` (`spec`, `plan`,
`adr`, `tracker` or any custom value), `status`, `title`, `owners`, `tags`, `topic`. The file
is the source of truth and the derived index is rebuilt from it; a link or an event is a line or
a section of the file.

