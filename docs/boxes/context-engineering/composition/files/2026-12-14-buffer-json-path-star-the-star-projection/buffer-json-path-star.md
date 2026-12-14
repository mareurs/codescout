**Buffered results are usually arrays of records, so `[*]` is the common form**: it projects the
rest of the path over every element and keeps nesting (`$.groups[*].rows[*].v` gives `[[1,2],[3]]`).
A missing key is an error that names the element.

