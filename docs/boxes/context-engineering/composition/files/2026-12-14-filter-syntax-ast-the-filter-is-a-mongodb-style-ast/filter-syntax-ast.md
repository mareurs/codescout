## Filter Syntax
<!-- serves: doc.find -->

`filter` is the schema's MongoDB-style AST, e.g.
`{"and": [{"kind": {"eq": "tracker"}}, {"rel_path": {"prefix": "docs/trackers"}}]}`. Where
codescout differs:

