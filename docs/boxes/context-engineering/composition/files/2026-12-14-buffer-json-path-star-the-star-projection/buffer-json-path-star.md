**Buffered results are usually arrays of records, so `[*]` is the common form** — it projects the
rest of the path over every element and returns an array. Nesting is preserved, not flattened:
`$.groups[*].rows[*].v` gives `[[1,2],[3]]`. Every element must satisfy the path after `[*]`; a
missing key errors naming the element rather than silently dropping the row.

