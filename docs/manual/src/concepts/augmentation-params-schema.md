# Augmentation: `params_schema`

An optional field on augmented artifacts that keeps live state (params)
well-formed.

## `params_schema`

A JSON Schema (draft-07+) in the augmentation sidecar file the document declares with
`expects_augmentation:`. Codescout writes no augmentation params and `doc(action="augment")`
is refused, so it validates no write.

### When to use

- **Early life:** omit or use `additionalProperties: true`. Let the shape settle
  over 2-3 refreshes.
- **Mature:** add `required`, `enum`, `pattern` constraints to lock drift out.

### Example

```json
{
  "params_schema": {
    "type": "object",
    "required": ["failures"],
    "properties": {
      "failures": {
        "type": "array",
        "items": {
          "type": "object",
          "required": ["id", "status"],
          "properties": {
            "id":     { "type": "string", "pattern": "^F-\\d+$" },
            "status": { "type": "string", "enum": ["fail","pass","flaky","wontfix"] }
          }
        }
      }
    }
  }
}
```

## Known limitations

- Schema validation uses draft-07 semantics; newer keywords are ignored.
