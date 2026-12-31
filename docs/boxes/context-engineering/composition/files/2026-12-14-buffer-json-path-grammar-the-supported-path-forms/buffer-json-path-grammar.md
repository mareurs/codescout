The addressing grammar is a deliberate subset: `.key`, `["key"]` (for keys containing `.`), `[N]`,
`[-N]`, `[-N:]` (last N), `[a:b]`, and `[*]`. Filters (`[?(...)]`) are **not** supported — project
with `[*]` and filter the returned array yourself.

