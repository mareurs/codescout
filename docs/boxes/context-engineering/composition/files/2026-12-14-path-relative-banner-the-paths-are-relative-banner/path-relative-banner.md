## Path-relative annotation

Paths in tool responses are project-relative. The response to each
`workspace(action="activate")` call carries a trailing `[codescout] paths are relative
to <root>` note naming the root they resolve against; every later response
in that activation window omits it, because the same fact lives in the
`Active project` line of `server_instructions`. The gate also fires on the
first eligible response after **server start**, not only after an explicit
`workspace(action="activate")` call — launching codescout with `--project <path>`
activates a project before any tool call, so that
first response carries the banner too.

