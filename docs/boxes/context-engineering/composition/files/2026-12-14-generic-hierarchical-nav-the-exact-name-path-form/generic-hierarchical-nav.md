## Generic patterns (any language)

- **Hierarchical nav** — a method on a class/struct/object, all languages:
  `symbols(name="Container/member", include_body=true)`. The `/` is what
  makes it an exact name-path lookup; a bare name is a substring search,
  and `exact=true` forces an exact lookup on one.
