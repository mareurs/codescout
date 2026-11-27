# Tool error responses

For a failure the caller can recover from, return `RecoverableError` with guidance that
names the next action. Its JSON body has `"ok": false`, an `error` message and any
`hint`, `warning`, `must_follow` or structured data the producer provides.
The MCP server marks that response `isError: false` so sibling calls can continue.

## Transport behavior

- The MCP server also returns `isError: false` for transient LSP cancellation and content
  modification errors. Those replies carry an `error` and a retry `hint`.
- MCP fatal errors use `isError: true`. A write refused because the active project is read-only
  also uses `isError: true` and includes the exact `ack="@ack_…"` call to replay that write.
- `codescout call` exits 1 for errors and returns `"ok": false`. Recoverable errors use the same
  body renderer as MCP, including any guidance fields.

## Tool authors

Use `RecoverableError::with_hint`, `with_warning` or `with_must_follow` for corrective
guidance and `.with_extra(key, value)` for structured fields. Return `anyhow::bail!`
for internal faults and hard security-boundary refusals.
