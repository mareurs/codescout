The addressing grammar is a deliberate subset: `.key`, `["key"]` (for keys containing `.`), `[N]`,
`[-N]`, `[-N:]` (last N), and `[*]`. Forward slices (`[1:3]`) and filters (`[?(...)]`) are **not**
supported — project with `[*]` and filter the returned array yourself.

