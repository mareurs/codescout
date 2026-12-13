# `get_guide`

Fetch box workflow guidance. Omit `topic` to list the available topics and
their summaries.

| Topic | Covers |
| --- | --- |
| `box` | The live `codescout box help` card and the citation grammar |
| `scribe` | How to hand tracker work to a background fork |
| `context-miner` | How the context-miner agent searches the project and writes its cited brief |

For example, call `get_guide("box")`. The result includes `topic`, the full
`body` inline, and a `note` about prior delivery. A repeat fetch still includes
the body. Unknown names return a recoverable error listing the public topics.

## Automatic guidance

Some tool responses include guidance for the action you just took. On MCP, the
`_guide_hint` describes any guidance in separate content blocks. Read the
delivered text for that action. See [Progressive disclosure](../concepts/progressive-disclosure.md)
for buffer handles and the [Librarian resource](../concepts/librarian-guide-resource.md)
for the full artifact reference.
