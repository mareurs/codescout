| Action | What it does |
|--------|-------------|
| `context` | A bundle around a `topic`, or the link-graph neighbourhood of `anchor_id`; call it before artifact work. An augmented artifact arrives under a `<!-- [LIVE] -->` header with its prompt as a blockquote: a standing instruction. |
| `reindex` | Embeds a checkout's derived index (`reembed=true`: every chunk again). |
| `link_scan` | Reports the citations that do not resolve (dangling, ambiguous, cross-repo), `malformed` and `legacy_forms`, with edge counts by kind. On a derived-index checkout every edge is derived from the files, so `write=true` is refused. |
| `tracker_design` | Archetypes for a new tracker; call it before you create one. |
| `workspace_state_at` | Every artifact as of a commit or timestamp. |
| `audit_doc_refs` | Lints markdown for stale code refs (paths, symbols, links, line refs); writes no tracker. |
| `legibility_scan` | Ranks refactor candidates from tool-call friction and the symbol index. `write=true` is refused. |
| `doctor` | Read-only checks over each checkout's derived index: keys, augmentation sidecars, statement validity, bug records. |

