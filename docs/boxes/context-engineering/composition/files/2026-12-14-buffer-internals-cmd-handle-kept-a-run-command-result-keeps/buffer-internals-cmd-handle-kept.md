A `run_command` result keeps its `@cmd_*` handle: a long stream in its summary is cut to
`N of M bytes shown` (stderr: `.err`), and an oversized envelope is clipped to fit. An
envelope that cannot be clipped to fit (bulk nested, spread over many small fields, or in strings
the clip stops cutting at 1,000 raw bytes each) is still wrapped in a `@tool_*`. Other tools
produce `@tool_*`. All are addressable by any tool that accepts a path.
`@file_*` and `@ack_*` are sibling handle kinds — same mechanics. `@ack_*`
covers dangerous commands, out-of-scope writes and writes refused by a read-only
activation: re-invoke the tool with the handle to acknowledge and proceed
(a read-only refusal replays with `ack="@ack_…"` on the refused call, sending nothing else).

