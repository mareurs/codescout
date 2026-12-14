- **Kind filter on a name search:** `symbols(name="X", path="src/models/", kind="struct")`.
  `kind` filters name searches only: a file or directory overview ignores it. `kind` is one of
  `function`, `class`, `struct`, `interface`, `type`, `enum`, `module`, `constant`; which one your
  language's symbols carry varies (see table below).
  Run `symbols(path)` once on a representative file to see which kinds your LSP emits.
