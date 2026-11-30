# Artifact CLI (`codescout doc`)

> **Status:** experimental — see [Experimental Features](../experimental/index.md).

For shell scripts, git hooks, and CI jobs that cannot speak MCP, the
`codescout` binary exposes the artifact catalog under `codescout doc`. Names mirror
the MCP tool names 1:1, so any MCP example translates trivially.

Each subcommand prints a **pretty table**; add `--json` for machine consumers.
The four common ones (`get`, `find`, `create`, `update`) print JSON on their own
when stdout is not a terminal. See [Output modes](#output-modes).

## Why a CLI surface

The MCP server is the primary interface, but two reader classes cannot use
it:

- **Pre-commit hooks** that need to inspect open trackers before allowing a
  commit have no MCP client at hand.
- **CI jobs and shell pipelines** that want to fail a build when an audit
  finds high-severity drift need a binary they can pipe through `jq`.

The CLI gives both groups direct catalog access without bootstrapping a
session, while keeping the MCP surface as the single source of truth for
behaviour — the CLI is a thin wrapper that calls the same code paths.

## Subcommands

### `codescout doc ...` — CRUD and queries

A key works wherever the table says `<id>`.

| Subcommand | Mirrors MCP action | Purpose |
|---|---|---|
| `find` | `doc(action="find")` | Filter + semantic search |
| `get <id>` | `doc(action="get")` | Body / headings / line slice / links |
| `create` | `doc(action="create")` | New artifact (`--kind`, `--title`, `--rel-path`) |
| `update <id>` | `doc(action="update")` | Patch fields |
| `move <id>` | `doc(action="move")` | Rename / relocate; rewrites the citations of the old key |
| `link` | `doc(action="link")` | Create typed edge between two artifacts |
| `graph <id>` | `doc(action="graph")` | BFS neighbourhood as ASCII tree |
| `state-at <id>` | `doc(action="state_at")` | Time-travel snapshot at commit or timestamp |

### `codescout doc event ...` — append-only event log

| Subcommand | Mirrors MCP action |
|---|---|
| `create` | `doc(action="event_create")` |
| `list` | `doc(action="event_list")` |

### `codescout doc augment <id>` — refused

Mirrors the `doc(action="augment")` MCP tool, which writes nothing: it is refused with the line
that names the sidecar file the document declares with `expects_augmentation:`. An augmentation is
that file; write it and commit it. `create` refuses `--augment-prompt` and `--augment-params` for the
same reason. Params ledgers live in boxes (`codescout trackers`, the `migrating-trackers` skill),
and new records are added with `codescout box <key> add`.

## Text in the document

`link` and `event create` write to the document and to nothing else, in a repository that
has opted in to the derived index; in one that has not they are refused, with the line to commit
to `.gitignore` ([Artifact Cutover](artifact-cutover.md#writing-through-the-derived-index) says
what a write does there). A failed text write is an error that records nothing.

A link adds one relation line to the source document, under a `## Relations`
heading at the end of the body:

```markdown
## Relations

**Depends on:** [[retrieval-rewrite]]
```

The label is the rel with `_`, `-` and spaces read as word breaks: lowercase,
first letter capitalised. `depends_on` gives `Depends on`. The same link run
twice leaves one line and one row. A link that has no text home is refused before any row or
file is written: a source that is a ledger, a collection index or a document whose frontmatter
does not parse (a link to a ledger is written), a rel that cannot make a valid label, and a
destination with no `[[key]]` form.

An event is written as text when the document is a home: any document but a ledger or a
collection index. A ledger declares `entry_prefix` or an augmentation
(`expects_augmentation`, as a flat tracker does), or is a `kind: tracker` document with two
or more entry headings of the shape `## F-3 — title`; a collection index has
`kind: collection`. A box entry, a bug file and a spec are homes, and the `single_writer`
flag is not read. A live `event create` refuses a document that code or
a harness reads by its content: a file under a dot directory (`.codescout/`, `.github/`), a
page of an mdBook, a root `CLAUDE.md` or `AGENTS.md`, a file that an `include_str!` of a
Rust file of the checkout names. The
kind must be `note`, `verdict`, `intent`, `reviewed` or `external_signal`; any other kind has
no text and is refused. A verdict's `resolves_intent_event_id` names an `intent` of the same
document. The default parent is the document's newest event.
Each event is one section under a `## Events` heading at the end of the body:

```markdown
## Events

### note — 2026-11-14T09:30:00Z — alice
<!-- event {"id":"…","kind":"note","created_at_ms":…,"author":"alice"} -->

> The first thought.
```

The heading reads `### <kind> — <UTC time> — <author>`; the author is
`unknown` when none is known. The comment line holds the event as JSON. A
`**Mutates:** [[key]]` line follows it when the event names a target. The body
is a blockquote for a `note` whose payload is only text, and a fenced
`event-payload` JSON block for every other event.

`link` reports a skipped line in `text_twin` as `skipped: <reason>`, and skips with
`already present`. A plain `link` prints `ok` when the line was written; `--json` shows
`{"status": "ok", "key": …, "rel_path": …}`. `event create` refuses, before any file is
written, an event with no text home, naming the document: a ledger, a collection index, a
document whose frontmatter does not parse (`not a single-writer document: <which>`), a document
that cannot be read, a document that code or a harness reads (`the document is read by code or a
harness, so no event section is written into it`), a kind with no text (`kind has no text
twin`), and an `also_mutates` target with no `[[key]]` form (`target not nameable: <why>`).

## Output modes

```bash
# Pretty table (on a terminal)
codescout doc find --kind tracker --status active

# Machine-readable JSON (forced with --json; the default for the four short verbs when piped)
codescout doc find --kind tracker --status active --json | jq '.items[] | .id'

# Body of one artifact
codescout doc get abc123 --full

# Just the "Findings" section
codescout doc get abc123 --heading "## Findings"
```

`get`, `find`, `create` and `update` print JSON when stdout is not a terminal,
so a pipe or a captured call needs no flag; `--json` forces JSON on a terminal
too. A script that read the table from a pipe now reads JSON. The table stays
the answer on a terminal. The usage guide, when the call carries one, is the
`_guide` key of the JSON; in table mode it prints after the table. The other
subcommands print the table unless `--json` is given.

### The short form of the door

`get`, `find`, `create` and `update` are the short form of `codescout call doc`.
They run through the same path: the call leaves a `call:doc` usage row, marked
`_door.via = "doc-verb"` so the measure counts it apart from the JSON form, and
the first call of a shape in a Claude Code session (`CLAUDE_CODE_SESSION_ID` set) adds the
guide for that shape; a script or CI job has no session id and gets no guide. The other
subcommands (`move`, `link`, `graph`, `state-at`, `event`, `refresh`, `augment`)
are unchanged, and the status of the whole surface stays experimental.

## Stdin support

For subcommands that take a body or augmentation params, pass `-` to read
from stdin:

```bash
echo "# New spec\n\nDraft body." | codescout doc create \
    --kind spec --title "Retrieval rewrite" \
    --rel-path docs/specs/retrieval-rewrite.md --body -
```

This lets you compose bodies from `cat` chains, heredocs, or upstream
pipeline stages without writing a temp file.

## Exit codes

| Code | Meaning |
|---|---|
| `0` | Success |
| `1` | Recoverable error (missing artifact, invalid filter, etc.) — message on stderr |
| `2` | Usage error (bad flag combination) |

Combine with `--json` for scriptable error handling — the JSON body
includes the same error message the human-readable mode prints to stderr.

## Relationship to the MCP tools

The CLI does not invent new behaviour. Anything you can do via the CLI you
can also do via the MCP tools, and vice versa. When in doubt about a
subcommand's semantics, the MCP tool description is authoritative —
the CLI inherits it.

## Further reading

- Design spec: `docs/superpowers/specs/2026-05-16-artifact-cli-design.md`
- Implementation plan: `docs/superpowers/plans/2026-05-16-artifact-cli.md`
- [Librarian Embedded](librarian-embedded.md) — the catalog the CLI reads
