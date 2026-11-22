# Progressive Disclosure

How codescout handles results too big to inline, and how the model
should respond to them.

A result over the inline budget is stored server-side. The response is an envelope with an
`output_id` handle (`@tool_*`, `@cmd_*`, `@file_*`, `@bg_*`). Read it with
`read_file("@tool_xyz", json_path="$.foo")`, `grep PATTERN @cmd_abc` or a line range. Do not
re-run the tool.

## Output budgets
<!-- serves: run_command, grep, read_file, tree, semantic_search, symbols, references, call_graph -->

Tool output is capped to keep the model's context window healthy.
Results exceeding the inline budget are stored in a server-side
`@tool_*` buffer and a compact summary is returned in their place.

| Constant | Value | Notes |
|---|---|---|
| `MAX_INLINE_TOKENS` | 2,500 tokens (~10 KB) | base budget (~4 bytes/token) |
| `TOOL_OUTPUT_BUFFER_THRESHOLD` | 10,000 bytes | derived: `MAX_INLINE_TOKENS * 4` |
| `INLINE_BYTE_BUDGET` | 9,000 bytes | derived: 90% of threshold |
| `COMPACT_SUMMARY_MAX_BYTES` | 2,000 bytes | summary soft cap |
| `COMPACT_SUMMARY_HARD_MAX_BYTES` | 3,000 bytes | summary hard cap |
| `LINE_SOFT_CAP` | 150 lines | markdown read nudge |
| `HEADINGS_HARD_CAP` | 40 headings | markdown map-shape escalation |

Token estimate is `bytes / 4`. Above `MAX_INLINE_TOKENS`, the full
result is buffered and the response shrinks to `{output_id, summary,
hint, …}`.

## Reading a buffer
<!-- serves: run_command, grep, read_file, tree, semantic_search, symbols, references, call_graph -->

When a tool returns an overflow envelope (typical fields: `output_id`,
`summary`, `hint`, `complete`, `next`):

- `output_id` is a handle like `@cmd_abc` or `@tool_xyz` pointing to
  the server-side buffer holding the full result.
- `summary` is the compact form — capped at ~2 KB.
- `hint` shows the most useful follow-up call for that tool.

Query the buffer instead of re-running the tool:

```
grep PATTERN @cmd_abc                             # search the buffer
read_file("@tool_xyz", json_path="$.foo")         # one field
read_file("@tool_xyz", json_path="$.rows[*].id")  # that field from EVERY row
read_file("@tool_xyz", start_line=N, end_line=M)  # slice lines
```

**Buffered results are usually arrays of records, so `[*]` is the common form** — it projects the
rest of the path over every element and returns an array. Nesting is preserved, not flattened:
`$.groups[*].rows[*].v` gives `[[1,2],[3]]`. Every element must satisfy the path after `[*]`; a
missing key errors naming the element rather than silently dropping the row.

The addressing grammar is a deliberate subset: `.key`, `["key"]` (for keys containing `.`), `[N]`,
`[-N]`, `[-N:]` (last N), and `[*]`. Forward slices (`[1:3]`) and filters (`[?(...)]`) are **not**
supported — project with `[*]` and filter the returned array yourself.

The envelope's `hint` is the tool's guess at where the payload is: usually the largest array of
any element type (`$.key[*]`); `read_file` and `memory` name their `content` string, and a
librarian result names its long text field (`markdown`, `body`) when its only arrays are id lists.
With none of these it is the placeholder `$.field` — **not a key**; a wrong path's error lists the
real ones. Among buffers, `json_path` addresses `@tool_*` only; `@cmd_*` and `@file_*` are raw
text, so use `grep`, `jq` or line ranges. On a real JSON file, pass `json_path` with the file's
path. A line wider than the inline budget is shown clipped and marked, and
`sed -n` or plain `grep` cannot page inside it: print the part you need with
`grep -o 'PATTERN[^,]*'`.

## Buffer internals

**Reading a buffer never makes another buffer.** `read_file` on a `@cmd_*`, `@file_*` or
`@tool_*` ref answers with pages of that same ref. `next` names the ref and counts in the ref's own
lines. A `json_path` value that is larger than one page is paged on the same ref: add
`start_line` and `end_line`, for example `read_file("@tool_xyz", json_path="$.foo", start_line=N,
end_line=M)`. The line numbers are the value's own. A `json_path` or `toml_key` value of a real
file is paged on the file's path the same way, with no handle. `next` repeats the path and the
value's line numbers, and the key too unless it is very long. A real file keeps one `@file_*`
handle for every read of it (whole, range or markdown section) for as long as the pool holds it.
When the file changes, the handle follows it. The first `run_command` that reads the handle then
reports `↻ … refreshed from disk`. The pool holds at most 128 MiB, and one handle at most half of
it. Past that a `@file_*` handle drops its copy and re-reads the file on each use, before any
other handle is evicted; an evicted handle is refused as not found, so re-run the command. A
larger output is kept as a prefix whose last line counts the kept and omitted lines: every
`read_file`, `grep` or `run_command` of its handle carries `buffer_truncated`, and `json_path`
cannot read a `@tool_*` kept that way.

A `run_command` result keeps its `@cmd_*` handle: a long stream in its summary is cut to
`N of M bytes shown` (stderr: `.err`), and an oversized envelope is clipped to fit. An
envelope that cannot be clipped to fit (bulk nested, spread over many small fields, or in strings
the clip stops cutting at 1,000 raw bytes each) is still wrapped in a `@tool_*`. Other tools
produce `@tool_*`. All are addressable by any tool that accepts a path.
`@file_*` and `@ack_*` are sibling handle kinds — same mechanics. `@ack_*`
covers dangerous commands, out-of-scope writes and writes refused by a read-only
activation: re-invoke the tool with the handle to acknowledge and proceed
(a read-only refusal replays with `ack="@ack_…"` on the refused call, sending nothing else).

### Reading the stderr of a buffered command: the `.err` suffix

A `@cmd_*` handle holds **both streams**, and the bare handle answers from
**stdout only**. Append `.err` to read the stderr instead:

```
grep "error" @cmd_abc.err                  # search the stderr
read_file("@cmd_abc.err")                  # read it
run_command("tail -20 @cmd_abc.err")       # slice it
```

**A bare-handle search that finds nothing has not shown the command did not
print it** — it may have gone to stderr. That distinction matters most for a
wrapper script, which writes its own verdict to stderr while the program it
wraps writes to stdout.

Line numbers are per-stream: `@cmd_abc` numbers stdout, `@cmd_abc.err` numbers
stderr, so a slice of one is never an offset into the other.

`.err` is rejected on `@bg_*` handles, which capture both streams into one log
file — use the bare handle there. On `@file_*` and `@tool_*` it resolves but
finds nothing, because those kinds carry no stderr.



## Background jobs: start, end the turn, read after the wake

`run_command(..., run_in_background=true)` returns at once with `output_id` (`@bg_N`), a `record`
path and a `hint`. The job's outcome is not in that response. Do not poll with sleeps or repeated
status calls.

1. **Start the job.** Note the `output_id`.
2. **Do other work, or end the turn.** With the codescout-companion plugin (1.20.22 or later) a hook
   watches the job's `record` and wakes the idle session when the job ends. The wake text reads
   `codescout background job @bg_N ended: exited 0 after 20s. Read it with run_command("tail -50 @bg_N").`
   `exited` carries the exit code; `terminated by signal` means the job was killed; `failed` means
   it could not be started or tracked. After 30 minutes a still-running job wakes you once with
   `is still running`, and that wake ends the watcher. Then run one `run_command` that names the
   handle (for example `run_command("tail -1 @bg_N")`) and end the turn: that read starts a new
   30-minute watcher. Without it no wake arrives when the job ends. Repeat after each
   `is still running`. The plugin also reports a job that ended unannounced at your next prompt.
3. **After the wake, read the job:** `run_command("tail -50 @bg_N")`. That response carries the
   job's state and its output. The exit code in the wake is the last command's. For `cargo test | tail`
   that is `tail`'s `0`, even when cargo failed, so start the job without the pipe and search its
   buffer with `grep`.

## Background jobs: when no wake arrives, and waiting on another process
<!-- serves: run_command -->

**No wake arrives** when the plugin or its hook is absent, when another harness runs the session,
or when a subagent started the job. The record file is still written. Use your harness's timer
and read the job when it fires, or read the `record` JSON: `state` is `running`, `exited` or
`failed`, and `exit_code` is `null` for a signal death. The file is
`$TMPDIR/codescout-bg/<server pid>-<token>-<handle>.json`.

**If the wake says the server has ended, do not read `@bg_N`.** Handle numbers restart at
`@bg_00000001` in every server, so the handle may now name a different job. The old job's record
stays `running` for good, because only its server could finalise it. The job itself may still run:
the wake gives its pid. Check that pid, not the handle.

**A process that `run_command` did not start has no record and no wake.** An example is an
evaluation that you or another tool started earlier. Do not wait on it with a `while pgrep -f …`
loop. `pgrep -f` and `pkill -f` match the whole command line, and that includes the shell that
carries the pattern. So the loop finds itself and never ends, and `pkill -f` kills your own shell,
which returns `exit_code: -1`. Wait on the pid instead:
`run_command("tail --pid=<pid> -f /dev/null", run_in_background=true)`. It ends when that process
ends, and as a `@bg_N` job it gets a record and a wake. The 30-minute rule above applies to it
too. Its exit code is `0` whatever the waited
process did, so read that process's own output or result file after the wake. To find the pid by
name, write one character of the pattern as a bracket class, for example `pgrep -f "[e]val_run"`.
The class does not match its own text in the command line.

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

Relativization is **field-aware and allowlist-driven**: only keys in a
fixed list of path-valued JSON fields (`PATH_KEYS`) are relativized — a
key outside that allowlist keeps its absolute path by design (verbose,
never corrupt; do not assume every path-looking field in a response is
relative). It never touches file content, shell output, prose, or error
text — all byte-faithful. Root-valued fields (`ROOT_KEYS`: `cwd`,
`git_root`, `new_root`, `old_root`, `project_root`, `repo_root`, `root`)
stay absolute — they are the anchor the rest resolve against. The catalog
itself always stores absolute paths; this is a display-time transform,
not a change to what's on disk.

To check a path against catalog state, read the value straight from the
response — an allowlisted path field is relative, a root field absolute,
and content is verbatim. **Relativization never rewrites `run_command`
output**, so a path literal in shell output survives byte for byte.

That is a claim about relativization, not a property of the channel. One
other mechanism does write there: when a workspace notice is live,
`inject_notice` prepends it into `stdout`, so the warning sits in the
field that is actually read. `stdout` is therefore the command's own
bytes, optionally preceded by a `⚠ …` advisory and a blank line — so do
not hash, diff, or positionally parse it without allowing for that.

## Anti-patterns

- **Re-running a tool because the result was "too long".** Query the
  buffer instead. The full result is sitting on the server; pulling
  one slice costs no extra tool latency and no extra LLM tokens.
- **Asking the user to paste content from a buffered result.** The
  buffer is server-side — you can read it directly with the `@ref`.
- **Treating `output_id` as a filename.** It's an opaque handle;
  `read_file("@tool_xyz")` works, filesystem paths derived from it
  do not.
- **Passing the handle to a non-codescout reader** (the harness's own
  file-read tool, `cat`, `bash Read`). `@cmd_*`/`@tool_*`/`@file_*`/`@ack_*`
  buffers live only in codescout's server process — they resolve exclusively
  through codescout's own `read_file`, `run_command`, or `grep`. Any other
  tool reports the handle as a missing file, because it is not one.
- **Piping an unbounded `run_command` into a trimmer when the pipe cannot keep a capture.** A
  foreground pipe whose last stage is a terminal filter (`cargo test 2>&1 | grep FAILED`) is run
  through a capture: you get the filtered result and an `unfiltered_output` handle to the first
  command's stdout. Query it with `grep FAILED @cmd_id`. Under `CODESCOUT_GUARDS=strict`, a pipe the
  capture cannot serve is refused (`IL3 violation`), and so is every pipe under `run_in_background`.
  Run the command bare, then
  `grep FAILED @cmd_id` against the buffer. The terminal filters, the capture's limits, the refused
  forms and the response keys are in `get_guide("iron-laws-detail")`.
- **Treating the summary as authoritative.** It's a preview, not the
  whole result. Pull from the buffer before drawing conclusions.
- **Trying to round-trip oversized data back into a tool argument.** A
  result ≳9 KB (e.g. a big `doc(action="augment")` params array) can't be read
  back inline to re-emit as an argument — every read buffers. Write it to
  a file server-side and use a file-reading param instead: `doc(action="augment")`'s
  `params_path`, or the `codescout` CLI's `--params @<file>` / `--params -`.

## Related

- Error routing for inputs that overflow: `get_guide("error-handling")`
