# Iron Laws — gates, exceptions, and edge cases

Per-law expansion of the six Iron Laws in the `server_instructions`
surface. The static slice is intentionally compact; this guide carries
the gate error text, exceptions, and edge cases that don't fit in the
slice itself.

## Iron Law 1: source reads → `symbols`

**Rule:** `symbols` is the default for source — `symbols(path=...)` for a
file overview, `symbols(name=..., include_body=true)` for one body,
`symbols(name="...")` to search across the project. But `symbols` is a
*definition projection*: it does NOT return imports / `use` / `package`,
module re-exports (`mod.rs`, barrel `index.ts`), macro-generated code,
annotations, or constructs the AST-extractor drops. For those, a **line-range `read_file` is the correct
tool, not a fallback** — and they are common, not rare.

**Gate is overlap-based, not absolute.** The gate fires when a `read_file`
range *overlaps a named symbol* and redirects you to that symbol's body. A
range that hits no symbol (e.g. the import block at the top of a file)
returns raw bytes. Error on overlap:

> source range overlaps named symbol(s): '<Symbol>'
> Use symbols(name='<Symbol>', include_body=true) to read the body
> directly. Pass force=true to read the raw line range anyway.

**`force=true`** returns raw bytes for any range, including symbol-overlapping
ones (e.g. macro-generated impls the extractor dropped, or exact
byte/whitespace layout before an `edit_file` match).

**The one anti-pattern:** a full, no-range `read_file` of a large indexed
source file — it just returns the `symbols` outline anyway. Call
`symbols(path)` directly for that.

**Why this matters:** `symbols` returns structured navigation (declaration
lines, doc comments, kind metadata) via LSP + tree-sitter, and caches;
`read_file` returns text. For *definitions*, prefer `symbols`. For *what the
AST does not model* — imports, glue, macro output, exact bytes — a line-range
`read_file` is the only tool that returns the answer.
## Iron Law 2: structural code edits → `edit_code`

**Rule:** never `edit_file` for changes that touch a symbol
definition. Use `edit_code(symbol="...", action="replace|insert|
remove|rename", body="...")`. `edit_file` is for imports, literals,
comments, config-only.

**Gate fires when** `edit_file` is called on a source file AND a
**multi-line** edit adds or removes a line containing a
symbol-definition keyword (`fn `, `struct`, `enum`, `impl `, `trait `,
`class`, `def `, `interface`, `function`, etc.). **Single-line literal edits are always allowed** —
including changing a modifier or keyword on the declaration line
(e.g. `class X` → `data class X`). Error message
includes:

> edit contains a symbol definition ("fn ") — use symbol tools for structural changes

**Exceptions:** `edit_file` is allowed for:
- `insert: "prepend"` / `insert: "append"` at file boundaries
- Imports, literals, comments — content the gate's keyword filter
  doesn't catch. `replace_all: true` is **not** an exception: the keyword
  gate runs before the replace, so a multi-line `replace_all` that adds or
  removes a definition line is refused like any other edit.
- Multi-line edits where a definition keyword sits only on an
  **unchanged context line** — e.g. inserting a blank line or comment
  before an existing `fn`, or changing a function body without
  touching its signature. The gate is diff-aware: only keywords on
  added / removed / changed lines trip it (renames and new symbols
  still block)

**Rename specifically:** use `edit_code(action="rename",
new_name="...")` — LSP-aware, updates all callers and references
in one operation. Doing a rename via `edit_file` + `replace_all`
will silently miss qualified callers (`module::name`) and aliased
imports.

## Iron Law 3: `run_command` output → buffer, not pipe

**Rule:** run an unbounded command bare and query the returned
`@cmd_*` buffer in a follow-up call. The one exception is a
**foreground** pipe that ends in a terminal filter — see below.

**A foreground pipe that ends in a terminal filter is allowed.** The
terminal filters are `grep`, `egrep`, `fgrep`, `rg`, `head`, `tail`,
`sed`, `awk`, `cut`, `wc`, `sort`, `uniq`, `tr`. When the last stage
is one of them and the first top-level pipe is followed by one plain
pipeline (nothing after it but `|` stages), the server runs
`A | ( ulimit -f N; exec tee <capture> ) | { REST; drain; }`. A
filter that reads to the end (`grep`, `sort`, `tail`) receives the
whole stream, and `A` runs until it ends or `timeout_secs` expires;
only an early-exit filter stops `A` near the capture limit (below).
The capture FILE is bounded for every filter: a little over 4 MiB in,
`tee` stops writing it and keeps feeding the filter. The response
carries the filtered result and:

- `unfiltered_output` — a `@cmd_*` handle to `A`'s own stdout
  (redacted, kept up to 4 MiB), queried like any buffer:
  `grep PATTERN @cmd_xxx`;
- `unfiltered_output_lines` — its line count: the whole stream's
  when the stream fit the capture, a lower bound of it whenever
  `unfiltered_truncated` is set;
- `unfiltered_truncated` and `unfiltered_buffered_lines` when the
  stream was cut;
- `producer_exit_code` — the exit status of `A`, when `A` is a plain
  command (a leading `cd x &&` list is fine). It is not recorded when
  `A` holds any `(` `)` `{` `}` (so `${VAR}` and `$( )` count), a
  backtick, a `#` or a `$'…'`; when `A` starts with `!`, `time` or
  `exec`; or when it is a compound `if`/`for`/`while`. Example:
  `cargo test` returned 101 even when `grep` returned 0. A producer
  stopped because the filter closed the pipe reports 141 (SIGPIPE):
  that is a stop, not a failure.
  The key is absent when the status is unknown, and after a timeout.
  Absent never means the producer passed.

An early-exit filter (`head`, `sed -n 1,5p`, `grep -m1`) leaves
part of the stream unread: it does not stop `A` at once, a drain
after the filter keeps it running and reads at most 4 MiB more, and
then the pipe closes and `A` stops. The `exit_code` of the
call is the filter's, as in any pipe without `pipefail`: read
`producer_exit_code` for the producer's.

On `timeout_secs` the server kills the process group and returns the
usual `timed_out` shape plus `capture_incomplete: true`, the
`unfiltered_*` keys and the filter's result on the partial capture
(`stdout`) when the filter is provably pure. A filter that is not is
never re-run: the response then carries `filter_not_run` with the
reason. A replayed filter that did not finish in time gives
`filter_grace_expired` instead, and one that finished and failed adds
`filter_exit_code` / `filter_stderr`.
A timed-out filtered call can take up to `timeout_secs` + 5 s.

**Gate fires when** `CODESCOUT_GUARDS=strict` is set and the command's left side is an unbounded producer
(`cargo`, `npm`, `pytest`, `git`, `rg`, `fd`, `grep -r`, bare
`find`) piped to a trimmer AND the capture cannot be spliced in. The default,
`permissive`, skips this gate: such a pipe then runs untouched, and what its trimmer
drops is lost.
That is the case when, for example, the last stage is not a terminal
filter; a `;`, `&&`, `||` or newline list, a comment, a heredoc, `$(`
or a backtick follows the first top-level pipe (`cmd | tail -20;
echo $?`, `cmd | grep X || true`); the first pipe is nested in
`( )` / `$( )` / `{ }` / backticks; the pipe is `|&`; the command
names a buffer (`@cmd_*`); or the spliced command does not parse in
the shell. A prefix list before the first pipe is fine
(`cd d && cmd | grep X`). **Every such pipe in a
`run_in_background` call is refused too**, whatever its last stage,
because a background run sends its stdout straight to a log and keeps
no unfiltered stream. Error message starts:

> IL3 violation — piped `<cmd>` to a log-trimmer …. BLOCKED.

The foreground message names the cases above and offers two ways
out: rewrite it as one plain pipeline ending in a filter, or run the
command bare and query the `@cmd_*` buffer. The background message
offers the bare run (`@bg_*` log) or the same pipe in the foreground.

**Bounded LHS is allowed.** `ls`, `cat`, `stat`, `du`, `diff`,
`awk`, `sed`, non-recursive `grep` — the output is naturally
bounded, so a downstream pipe is fine. So is single-line `git`
plumbing — `rev-parse`, `patch-id`, `merge-base`, `symbolic-ref`,
`describe`, `hash-object` — which emits O(1) lines by construction
and therefore carries no limiter flag for the `git` heuristic to
find.

**Three things on the RIGHT do not trim.** `wc` and a counting
`grep -c` emit only a summary. `cut` and `tr` are 1:1 on records
and cannot hide one. And a stage that COLLAPSES anywhere in the
chain — `wc`, `grep -c`, `sha256sum`, `git patch-id` — bounds the
whole pipeline, so a trimmer after it has nothing left to trim:
`git show X | git patch-id --stable | cut -d' ' -f1` is allowed.
`sed`, `awk` and `sort` still trim, because `sed -n 1,10p`,
`awk NR<10` and `sort -u` each drop records.

**Two gates, same words — read both before concluding.** Everything
above is the PIPE gate. `cat`, `awk` and `sed` are bounded LHS here
and, under `CODESCOUT_GUARDS=strict`, still refused on a *source file* by the read-mode gate below.
`grep` is exempt from the read-mode gate entirely (it has its own MCP
tool, unlike `cat`/`sed`/`awk`), so a non-recursive `grep` on a source
file only has this PIPE gate's rules to satisfy. A sentence about one
gate says nothing about the other.

**Windows note:** prefer codescout-native discovery
(`tree(glob=...)`, `grep(pattern=...)`) over shell `find`. On
Windows `find` is ambiguous — cmd.exe ships its own `find` (a
string filter) that shadows the Unix `find`, and `find "x"` with
no file argument reads stdin and hangs the command.

**Read-mode for source code is blocked under `CODESCOUT_GUARDS=strict` — content readers, not every
command.** The default, `permissive`, lets the shell read source. Two predicates must BOTH hold within one compound segment:
its *first token* is a content-reading command — `cat`, `head`,
`tail`, `sed`, `awk`, `less`, `more` — **and** the segment names a
source-file extension. So `cat src/foo.rs` refuses with
`shell access to source files is blocked`, while
`git commit -m "fix tail-50 in output_buffer.rs"` passes: `git` is not
a content reader, even though the message contains both `tail` and
`.rs`. Route through the codescout `symbols` / `read_file` tools, or
pass `acknowledge_risk: true` for genuine raw shell access. The `CODESCOUT_GUARDS`
mode does not touch the commit-message backtick gate, the door shell-expansion
gate or the `pgrep -f` gate: they apply in both modes.

**`grep` is exempt from this gate, command-wide.** `grep` has a first-class
MCP equivalent (`grep(pattern, path)`) doing the identical job, so shell
`grep` on a source file is not refused here; it is still subject to the PIPE
gate above like any other command.

**Metadata commands are NOT blocked.** `wc`, `ls`, `stat`, `du` and
`file` return a measurement *of* the content rather than the content
itself, and codescout ships no tool that returns a line count. The line
this list draws is content vs a measurement of content, **not** read-only vs
mutating: `head` and `tail` are read-only and blocked, because
they return the file's bytes.

**Why this matters:** every `@cmd_*` buffer is queryable for the
rest of the session via `grep PATTERN @cmd_xxx`, `tail -N @cmd_xxx`,
`read_file(@cmd_xxx, start_line=N, end_line=M)`. A pipe the capture
cannot serve throws away the full output before it lands in a buffer;
a pipe it serves keeps it as `unfiltered_output`.

## Iron Law 4: markdown reads → `read_file` (heading-addressed)

**Rule:** `read_file` on a `.md` path is heading-addressed by default — no
separate tool. Call `read_file(path)` for the heading map (a file that fits in
9,000 bytes and has at most 40 headings comes back whole instead),
`read_file(path, heading="## Section")` for a single section,
`read_file(path, headings=[...])` for multiple, `read_file(path,
start_line=N, end_line=M)` for a line slice, or `read_file(path,
force=true, start_line=N, end_line=M)` for a raw line range that
bypasses heading routing entirely.

**Refused, not silently ignored:** `heading`/`headings` on a non-markdown
path, and `json_path`/`toml_key` on a markdown path — each is an error
naming the format mismatch, not a param dropped on the floor.

**Why this matters:** markdown files are usually large and
heading-structured. The heading map answers most queries with no body
read needed, built directly into `read_file` rather than requiring a
second tool call to discover which one applies.
## Iron Law 5: markdown section edits → `edit_file`'s heading grammar

**Rule:** for whole-section or heading-scoped markdown edits, pass
`heading`/`action`/`body` to `edit_file` — do not try to fake
section addressing with `old_string`/`new_string` line hunting. Use
`edit_file(path, action="replace|insert_before|insert_after|remove|
edit", heading="...", body="...")`. (`body`, not `content`: the tool
also takes `frontmatter`, and a text parameter is `body` wherever the
tool has a contrasting sibling like that. Inside `edits[]` the item key
stays `content` — an item has no such sibling.)

**Gate fires when** `heading`, `action`, `frontmatter`, or a
heading-addressed `edits[]` item is passed on a non-`.md`/`.markdown`
path — this grammar is markdown-only, so `edit_file` refuses it
elsewhere rather than silently ignoring it. On a `.md`/`.markdown`
path, passing any of those routes the call into the heading grammar
automatically; there is no separate tool to call.

**Plain text edits on `.md` files need no special handling:**
`old_string`/`new_string`, `insert: "prepend"`/`"append"`, batch
`edits[]` of plain items, and `replace_all: true` all go through
`edit_file`'s ordinary text-edit path on markdown files exactly as on
any other file. A batch call may not mix the two `edits[]` grammars —
heading-addressed items (`heading`+`action`) and plain items
(`old_string`+`new_string`) — in the same call.

**A managed artifact is refused regardless of which grammar or write
path is used** — an augmented artifact (its `params` live in the catalog),
or a declared ledger (frontmatter `entry_prefix`). A file whose frontmatter
only carries an `id:` is refused for frontmatter writes, not body writes; the
path alone decides nothing. *Every*
`edit_file` write path refuses
those: a direct write bypasses `doc(update)`, so the body-shrink guard
never runs, `updated_at` goes stale, and on a checkout that has not opted in no
`field_patch` event is recorded. Use `doc(action="update", id=…, patch={body_edits: […]})`
— its entries mirror `edit_file`'s heading-addressed batch shape.

**Batch mode:** `edit_file`'s `edits: [...]` array is applied
atomically for either grammar. Use for multi-section edits in one
call.

**Frontmatter:** `edit_file` accepts a top-level `frontmatter: {set,
delete}` for YAML frontmatter mutations, combinable atomically with
body edits (`edits` or `heading`+`action`) in the same call.

## Iron Law 6: subagent dispatch — parent briefs

**Rule:** subagents see only what you brief them with. Pass: which
`get_guide(topic)` to call (or the content itself), prior tool
results, file paths, symbol names, **topics already triggered this
session**. Applies at every spawn boundary. A subagent re-discovering
what you knew is a dispatch defect — yours, not theirs.

**No tool gate enforces this.** Iron Law 6 is behavioral, not
substrate-gated. The discipline is observable post-hoc: a subagent
re-deriving what you already held — the paths you had open, a prior
tool result, a symbol name you knew — indicates the parent
underbriefed. A subagent calling `get_guide(topic)` is **not** that
symptom; it is the prescribed behaviour (see the last two bullets
below), because the auto-inject cannot reach it.

**Why a brief is needed:** without the companion stamp, the `guide_hints_emitted`
ledger is shared across the parent and its subagents. Once the parent triggers a
topic hint, no subagent receives that hint independently. With the stamp, each
subagent has its own ledger and its own auto-injects. A brief cannot know which
case applies, so Iron Law 6 is the only channel that always delivers parent-known
context to subagents. The ledger itself is in `get_guide("workspace-state")`.

**Recursion:** applies at every spawn boundary. Grandparent →
parent → child each pass context downward; intermediate agents do
not relay automatically.

**What "brief" means concretely:**
- Name the relevant `get_guide(topic)` the subagent should call
  before its first task, OR paste the relevant guide content into
  the spawn prompt.
- Cite prior tool results pertinent to the task (file paths, line
  numbers, symbol names — concrete, verifiable nouns).
- State the constraints: read-only? specific output shape?
  time/cost budget?
- Avoid context dumps. "Everything I know" wastes the subagent's
  budget; "what the subagent needs to act on this task" is the bar.
- **State which get_guide topics you've already triggered — and tell the
  subagent to fetch them itself.** Your context is not its context: it holds
  none of those bodies. Whether their auto-inject reaches it is not yours to
  rely on — each subagent gets its own guide ledger only when the companion
  hook stamps its calls; otherwise the `guide_hints_emitted` ledger is shared
  parent↔subagent and a topic you triggered will NOT auto-inject for it. The
  brief is therefore "I've triggered [librarian, tracker-conventions] — call
  `get_guide` on the ones your task needs." **Never tell it the guides are
  already loaded, and never tell it to skip a fetch as redundant** — nothing
  is redundant in a context window that never received it.
- **An explicit `get_guide(topic)` always returns the full body**, ledger
  state notwithstanding — the server never withholds it. So the
  fetch above costs one call and cannot come back empty. What the ledger
  changes is only the accompanying *note*, which is phrased for a re-fetching
  parent; a subagent reading it should trust the body it just received.

## Related

- `get_guide("workspace-state")` — what shared state subagents
  inherit, including `guide_hints_emitted`
- `get_guide("progressive-disclosure")` — `@tool_*` / `@cmd_*`
  buffer queries (referenced from Iron Law 3)
- `get_guide("error-handling")` — `RecoverableError` vs
  `anyhow::bail` (the routing rule behind gate errors)
