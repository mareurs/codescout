## Common Mistakes

| Mistake | Fix |
|---------|-----|
| `librarian(action="find")` | `doc(action="find")`: `doc` acts on documents, `librarian` on the whole workspace |
| `doc(...)` without `action` | Every `doc` call names its `action` |
| `filter={"eq":{"field":"kind","value":"tracker"}}` | `filter={"kind":{"eq":"tracker"}}`: a leaf is `{field:{op:value}}` |
| `read_file` or `git mv` on a tracker | `doc(action="get")`, `doc(action="move")` |
