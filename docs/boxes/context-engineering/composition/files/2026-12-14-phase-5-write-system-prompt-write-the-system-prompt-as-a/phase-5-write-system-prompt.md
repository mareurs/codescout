Then generate the **system prompt** per the `workspace-scope: system-prompt`
section and write it **directly** to `.codescout/system-prompt.md` with
`create_file` — NOT `memory(action: "write", topic: "system-prompt")`. The
system prompt is the always-on root file injected into every session, not a
memory topic.

