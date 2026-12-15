<!-- @seg iron-laws-detail-intro -->
# Iron Laws — gates, exceptions, and edge cases

Per-law expansion of the Iron Laws. Laws 1, 4 and 5 are not in the
`server_instructions` surface; their sections record what the tools do. Laws 2,
3 and 6 are in that surface, which is intentionally compact; this guide carries
the gate error text, exceptions, and edge cases that don't fit in the
slice itself.

<!-- @seg iron-law-full-read-rule -->
## Iron Law 1: source reads → `symbols`

**Rule:** `symbols` is the default for source — `symbols(path=...)` for a
file overview, `symbols(name=..., include_body=true)` for one body,
`symbols(name="...")` to search across the project. But `symbols` is a
*definition projection*: it does NOT return imports / `use` / `package`,
module re-exports (`mod.rs`, barrel `index.ts`), macro-generated code,
annotations, or constructs the AST-extractor drops. For those, a **line-range `read_file` is the correct
tool, not a fallback** — and they are common, not rare.

<!-- @seg iron-law-full-read-line-range -->
**A line range returns the lines you ask for**, whatever symbol they overlap.
For one definition's body, `symbols(name=..., include_body=true)` returns the
whole declaration with its doc comment, usually in fewer bytes than a range
that guesses its extent. `force=true` applies to markdown only (raw lines,
skip the heading route); on source it changes nothing.

<!-- @seg iron-law-full-read-anti-pattern -->
**The one anti-pattern:** a full, no-range `read_file` of a large indexed
source file — it just returns the `symbols` outline anyway. Call
`symbols(path)` directly for that.

<!-- @seg iron-law-full-read-why -->
**Why this matters:** `symbols` returns structured navigation (declaration
lines, doc comments, kind metadata) via LSP + tree-sitter, and caches;
`read_file` returns text. For *definitions*, prefer `symbols`. For *what the
AST does not model* — imports, glue, macro output, exact bytes — a line-range
`read_file` is the only tool that returns the answer.
<!-- @seg iron-law-structural-edit-rule -->
## Iron Law 2: structural code edits → `edit_code`

**Rule:** `edit_code(symbol="...", action="replace|insert|remove|rename", body="...")` places and
changes a symbol by name, through the language server. `edit_file` is for imports, literals,
comments and config.

<!-- @seg iron-law-structural-edit-gate -->
**A structural `edit_file` edit is applied.** A multi-line edit of a source file that adds or
removes a line with a definition keyword (`fn `, `struct`, `enum`, `impl `, `trait `, `class`,
`def `, `interface`, `function`, etc.) is applied like any other edit. Its write policy is
stricter: if the edit leaves a parse error that the file did not have, nothing is written, and
the answer says so:

> edit_file left the file syntactically invalid after a structural edit ("fn ") — nothing was written

Any other edit is written first, and a parse error it introduces comes back as a `warning`. The
check reads tree-sitter parse errors. It cannot tell whether the text landed in the right symbol:
for a new symbol, or a body beside similar ones, `edit_code` places it by name.

<!-- @seg iron-law-structural-edit-rename -->
**Rename specifically:** use `edit_code(action="rename",
new_name="...")` — LSP-aware, updates all callers and references
in one operation. Doing a rename via `edit_file` + `replace_all`
will silently miss qualified callers (`module::name`) and aliased
imports.

<!-- @seg iron-law-run-command-rule -->
## Iron Law 3: `run_command` output → buffer, not pipe

**Rule:** run an unbounded command bare and query the returned
`@cmd_*` buffer in a follow-up call. The one exception is a pipe
that ends in a terminal filter — see below.

<!-- @seg iron-law-run-command-terminal-filter -->
**A pipe that ends in a terminal filter is allowed.** The
terminal filters are `grep`, `egrep`, `fgrep`, `rg`, `head`, `tail`,
`sed`, `awk`, `cut`, `wc`, `sort`, `uniq`, `tr`. When the last stage
is one of them and the first top-level pipe is followed by one plain
pipeline (nothing after it but `|` stages), the server runs
`A | tee <capture> | REST` with bounded capture and cleanup after
the filter. A filter that reads to the end receives the whole stream.
An early-exit filter may cut the capture (below).
The capture FILE is bounded for every filter: a little over 4 MiB in,
`tee` stops writing it and keeps feeding the filter. The response
carries the filtered result and:

<!-- @seg run-command-unfiltered-output -->
- `unfiltered_output` — a `@cmd_*` handle to `A`'s own stdout
  (redacted, kept up to 4 MiB), queried like any buffer:
  `grep PATTERN @cmd_xxx`;
<!-- @seg run-command-unfiltered-output-lines -->
- `unfiltered_output_lines` — its line count: the whole stream's
  when the stream fit the capture, a lower bound of it whenever
  `unfiltered_truncated` is set;
<!-- @seg run-command-unfiltered-truncated -->
- `unfiltered_truncated` and `unfiltered_buffered_lines` when the
  stream was cut;
<!-- @seg run-command-producer-exit-code -->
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

<!-- @seg iron-law-run-command-early-exit-filter -->
An early-exit filter (`head`, `sed -n 1,5p`, `grep -m1`) leaves
part of the stream unread. A foreground drain reads up to 4 MiB more
to capture the rest of a finite producer. For a Linux producer such
as `tail -f log`, or a background pipeline, the filter closes the
capture when it exits. A cut capture reports `unfiltered_truncated`.
The call's `exit_code` is the filter's. Read `producer_exit_code` for
the producer's status when recorded.

<!-- @seg iron-law-run-command-timeout -->
On `timeout_secs` the server kills the process group and returns the
usual `timed_out` shape plus `capture_incomplete: true`, the
`unfiltered_*` keys and the filter's result on the partial capture
(`stdout`) when the filter is provably pure. A filter that is not is
never re-run: the response then carries `filter_not_run` with the
reason. A replayed filter that did not finish in time gives
`filter_grace_expired` instead, and one that finished and failed adds
`filter_exit_code` / `filter_stderr`.
A timed-out filtered call can take up to `timeout_secs` + 5 s.

<!-- @seg iron-law-run-command-pipe-gate -->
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
(`cd d && cmd | grep X`). A `run_in_background` call follows the same
rule and gets the same capture: its log holds the filter's output, and
the job's `jobs` entry and record name `unfiltered_output` once it ends.
When the filter stops early (`grep -m1`, `head`), that capture is a
prefix and ends in the truncation marker.
Error message starts:

> IL3 violation — piped `<cmd>` to a log-trimmer …. BLOCKED.

<!-- @seg iron-law-run-command-gate-messages -->
The message names the cases above and offers two ways out: rewrite
it as one plain pipeline ending in a filter, or run the command bare
and query the `@cmd_*` buffer.

<!-- @seg iron-law-run-command-bounded-lhs -->
**Bounded LHS is allowed.** `ls`, `cat`, `stat`, `du`, `diff`,
`awk`, `sed`, non-recursive `grep` — the output is naturally
bounded, so a downstream pipe is fine. So is single-line `git`
plumbing — `rev-parse`, `patch-id`, `merge-base`, `symbolic-ref`,
`describe`, `hash-object` — which emits O(1) lines by construction
and therefore carries no limiter flag for the `git` heuristic to
find.

<!-- @seg iron-law-run-command-right-side-trims -->
**Three things on the RIGHT do not trim.** `wc` and a counting
`grep -c` emit only a summary. `cut` and `tr` are 1:1 on records
and cannot hide one. And a stage that COLLAPSES anywhere in the
chain — `wc`, `grep -c`, `sha256sum`, `git patch-id` — bounds the
whole pipeline, so a trimmer after it has nothing left to trim:
`git show X | git patch-id --stable | cut -d' ' -f1` is allowed.
`sed`, `awk` and `sort` still trim, because `sed -n 1,10p`,
`awk NR<10` and `sort -u` each drop records.

<!-- @seg iron-law-run-command-two-gates -->
**Two gates, same words — read both before concluding.** Everything
above is the PIPE gate. `cat`, `awk` and `sed` are bounded LHS here
and, under `CODESCOUT_GUARDS=strict`, still refused on a *source file* by the read-mode gate below.
`grep` is exempt from the read-mode gate entirely (it has its own MCP
tool, unlike `cat`/`sed`/`awk`), so a non-recursive `grep` on a source
file only has this PIPE gate's rules to satisfy. A sentence about one
gate says nothing about the other.

<!-- @seg iron-law-run-command-windows-find -->
**Windows note:** prefer codescout-native discovery
(`tree(glob=...)`, `grep(pattern=...)`) over shell `find`. On
Windows `find` is ambiguous — cmd.exe ships its own `find` (a
string filter) that shadows the Unix `find`, and `find "x"` with
no file argument reads stdin and hangs the command.

<!-- @seg iron-law-run-command-read-mode -->
**Read-mode for source code is blocked under `CODESCOUT_GUARDS=strict` — content readers, not every
command.** The default, `permissive`, lets the shell read source, and such a read gets the box entries and documents that rest on the file, as a `read_file` of it does. Two predicates must BOTH hold within one compound segment:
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

<!-- @seg iron-law-run-command-grep-exempt -->
**`grep` is exempt from this gate, command-wide.** `grep` has a first-class
MCP equivalent (`grep(pattern, path)`) doing the identical job, so shell
`grep` on a source file is not refused here; it is still subject to the PIPE
gate above like any other command.

<!-- @seg iron-law-run-command-metadata-allowed -->
**Metadata commands are NOT blocked.** `wc`, `ls`, `stat`, `du` and
`file` return a measurement *of* the content rather than the content
itself, and codescout ships no tool that returns a line count. The line
this list draws is content vs a measurement of content, **not** read-only vs
mutating: `head` and `tail` are read-only and blocked, because
they return the file's bytes.

<!-- @seg iron-law-markdown-read-rule -->
## Iron Law 4: markdown reads → `read_file` (heading-addressed)

**Rule:** `read_file` on a `.md` path is heading-addressed by default — no
separate tool. Call `read_file(path)` for the heading map (a file that fits in
9,000 bytes and has at most 40 headings comes back whole instead),
`read_file(path, heading="## Section")` for a single section,
`read_file(path, headings=[...])` for multiple, `read_file(path,
start_line=N, end_line=M)` for a line slice, or `read_file(path,
force=true, start_line=N, end_line=M)` for a raw line range that
bypasses heading routing entirely.

<!-- @seg iron-law-markdown-read-refused -->
**Refused, not silently ignored:** `heading`/`headings` on a non-markdown
path, and `json_path`/`toml_key` on a markdown path — each is an error
naming the format mismatch, not a param dropped on the floor.
<!-- @seg iron-law-markdown-edit-rule -->
## Iron Law 5: markdown section edits → `edit_file`'s heading grammar

**Rule:** for whole-section or heading-scoped markdown edits, pass
`heading`/`action`/`body` to `edit_file` — do not try to fake
section addressing with `old_string`/`new_string` line hunting. Use
`edit_file(path, action="replace|insert_before|insert_after|remove|
edit", heading="...", body="...")`. (`body`, not `content`; inside `edits[]` the
item key stays `content`.)

<!-- @seg iron-law-markdown-edit-gate -->
**Gate fires when** `heading`, `action`, or a
heading-addressed `edits[]` item is passed on a non-`.md`/`.markdown`
path — this grammar is markdown-only, so `edit_file` refuses it
elsewhere rather than silently ignoring it. On a `.md`/`.markdown`
path, passing any of those routes the call into the heading grammar
automatically; there is no separate tool to call.

<!-- @seg iron-law-markdown-edit-plain-text -->
**Plain text edits on `.md` files need no special handling:**
`old_string`/`new_string`, `insert: "prepend"`/`"append"`, batch
`edits[]` of plain items, and `replace_all: true` all go through
`edit_file`'s ordinary text-edit path on markdown files exactly as on
any other file. A batch call may not mix the two `edits[]` grammars —
heading-addressed items (`heading`+`action`) and plain items
(`old_string`+`new_string`) — in the same call.

<!-- @seg iron-law-markdown-edit-ledger -->
**A ledger is refused regardless of which grammar or write
path is used** — a document whose frontmatter declares an `entry_prefix`.
A file with only an `id:` or an augmentation marker is not
refused; the path alone decides nothing. *Every*
`edit_file` write path refuses
those: a direct write bypasses `doc(update)`, so the body-shrink guard
never runs and `updated_at` goes stale. Use `doc(action="update", id=…, patch={body_edits: […]})`
— its entries mirror `edit_file`'s heading-addressed batch shape.

<!-- @seg iron-law-markdown-edit-batch -->
**Batch mode:** `edit_file`'s `edits: [...]` array is applied
atomically for either grammar. Use for multi-section edits in one
call.

<!-- @seg iron-law-markdown-edit-frontmatter -->
**Frontmatter:** `edit_file` has no frontmatter parameter. A box entry:
`codescout box <box> edit <entry> '{"fields":{...}}'`. A file with a
librarian `id:`: `doc(action="update", id=…, patch={…})`. Any other `.md`:
`old_string`/`new_string` on the frontmatter line.

<!-- @seg iron-law-subagent-brief-rule -->
## Iron Law 6: subagent dispatch — parent briefs

Subagents see only their brief and the responses to their own calls. At every
spawn, pass the relevant guidance, prior tool results, paths, symbols and task
constraints. Name public topics (`box` or `scribe`) when the task needs them.

<!-- @seg iron-law-subagent-brief-guide-ledger -->
With the companion stamp, each subagent has its own guide ledger. Without it,
a subagent shares the parent's ledger and a guide that the parent triggered may
be skipped. Include the rules your subagent needs in the brief, even if you
received those rules automatically.

<!-- @seg iron-law-subagent-brief-checklist -->
The instrument for a good brief is the information the subagent can act on:
- Name concrete paths, symbols and earlier results that bear on the task.
- State the expected outcome and constraints, including any read-only scope.
- Include only guidance relevant to this task.
- Repeat this at each spawn boundary; intermediate agents relay it explicitly.

<!-- @seg iron-laws-detail-related -->
## Related

- [[workspace-state|Workspace state]] explains workspace pins and guide ledgers.
- [Progressive disclosure](progressive-disclosure.md) explains `@tool_*` and `@cmd_*` buffers.
