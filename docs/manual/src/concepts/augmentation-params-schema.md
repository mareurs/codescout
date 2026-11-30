# Augmentation: `params_schema`

> Codescout writes no augmentation params: `doc(action="augment")` is refused, so no write is
> validated against this schema. The description below is read-only.

An optional field on augmented artifacts that keeps live state (params)
well-formed.

## `params_schema`

A JSON Schema (draft-07+) validating `params` on every write:
`doc(action="augment")`, both on the initial seed (`merge=false`) and on every
`merge=true` patch.
Violations return a recoverable error — params are **not** written.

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
