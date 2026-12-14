### Choosing a mode — anti-patterns
<!-- serves: doc.update -->

**Avoid this anti-pattern:** reading one section with `doc(action="get", heading=…)` and writing it back
as `patch={body: <that section>}`. The body becomes that one section. Write the section
instead:

```text
doc(action="update", id=X, patch={body_edits: [{heading: "Currently Shipped",
    action: "insert_after", at: "after-heading-line", content: "..."}]})
```

