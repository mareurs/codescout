<!-- @seg disclosure-handle-overview -->
# Progressive Disclosure

Progressive disclosure, as in Anthropic's Agent Skills: a result too big to inline becomes a handle you query.

A result over the inline budget is stored server-side. The response is an envelope with an
`output_id` handle (`@tool_*`, `@cmd_*`, `@file_*`, `@bg_*`). Read it with
`read_file("@tool_xyz", json_path="$.foo")`, `grep PATTERN @cmd_abc` or a line range. Do not
re-run the tool.

<!-- @seg buffer-budget-inline-limit -->
## Output budgets
<!-- serves: run_command, grep, read_file, tree, search_by_description, symbols, references, call_graph -->

Results over the inline budget (about 9 KB; tokens are estimated as bytes / 4) are stored in a
server-side `@tool_*` buffer, and the response shrinks to `{output_id, summary, hint, …}`
with a summary of about 2 KB.

<!-- @seg buffer-read-envelope-fields -->
## Reading a buffer
<!-- serves: run_command, grep, read_file, tree, search_by_description, symbols, references, call_graph -->

When a tool returns an overflow envelope (typical fields: `output_id`,
`summary`, `hint`, `complete`, `next`):

- `output_id` is a handle like `@cmd_abc` or `@tool_xyz` pointing to
  the server-side buffer holding the full result.
- `summary` is the compact form — capped at ~2 KB.
- `hint` shows the most useful follow-up call for that tool.

<!-- @seg buffer-query-example -->
Query the buffer instead of re-running the tool:

```
grep PATTERN @cmd_abc                             # search the buffer
read_file("@tool_xyz", json_path="$.foo")         # one field
read_file("@tool_xyz", json_path="$.rows[*].id")  # that field from EVERY row
read_file("@tool_xyz", start_line=N, end_line=M)  # slice lines
```

<!-- @seg buffer-json-path-star -->
**Buffered results are usually arrays of records, so `[*]` is the common form** — it projects the
rest of the path over every element and returns an array. Nesting is preserved, not flattened:
`$.groups[*].rows[*].v` gives `[[1,2],[3]]`. Every element must satisfy the path after `[*]`; a
missing key errors naming the element rather than silently dropping the row.

<!-- @seg buffer-json-path-grammar -->
The addressing grammar is a deliberate subset: `.key`, `["key"]` (for keys containing `.`), `[N]`,
`[-N]`, `[-N:]` (last N), and `[*]`. Forward slices (`[1:3]`) and filters (`[?(...)]`) are **not**
supported — project with `[*]` and filter the returned array yourself.

<!-- @seg buffer-hint-and-placeholder -->
The envelope's `hint` is the tool's guess at where the payload is: usually the largest array of
any element type (`$.key[*]`); `read_file` and `memory` name their `content` string, and a
librarian result names its long text field (`markdown`, `body`) when its only arrays are id lists.
With none of these it is the placeholder `$.field` — **not a key**; a wrong path's error lists the
real ones. Among buffers, `json_path` addresses `@tool_*` only; `@cmd_*` and `@file_*` are raw
text, so use `grep`, `jq` or line ranges. On a real JSON file, pass `json_path` with the file's
path. A line wider than the inline budget is shown clipped and marked, and
`sed -n` or plain `grep` cannot page inside it: print the part you need with
`grep -o 'PATTERN[^,]*'`.

<!-- @seg write-answer-lines-checked -->
## What a write answer says
<!-- serves: create_file, edit_file, edit_code -->

`lines` names the lines the write changed, in the file as it is now (`"313-372"`; at most 10, then `"+N more"`). A removal names the line at the seam. `checked` names the checks that ran and passed: `syntax` (the language has a parser, the file parses after the write), `symbols` (no symbol was lost). Use `lines` for the next edit instead of reading the file again. An empty `checked` means only that the bytes were written: read the file if the result matters.

<!-- @seg buffer-internals-reading-makes-no-buffer -->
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
reports `↻ … refreshed from disk`. An evicted handle is refused as not found, so re-run the
command. A
larger output is kept as a prefix whose last line counts the kept and omitted lines: every
`read_file`, `grep` or `run_command` of its handle carries `buffer_truncated`, and `json_path`
cannot read a `@tool_*` kept that way.

<!-- @seg buffer-internals-cmd-handle-kept -->
A `run_command` result keeps its `@cmd_*` handle: a long stream in its summary is cut to
`N of M bytes shown` (stderr: `.err`), and an oversized envelope is clipped to fit. An
envelope that cannot be clipped to fit (bulk nested, spread over many small fields, or in strings
the clip stops cutting at 1,000 raw bytes each) is still wrapped in a `@tool_*`. Other tools
produce `@tool_*`. All are addressable by any tool that accepts a path.
`@file_*` and `@ack_*` are sibling handle kinds — same mechanics. `@ack_*`
covers dangerous commands, out-of-scope writes and writes refused by a read-only
activation: re-invoke the tool with the handle to acknowledge and proceed
(a read-only refusal replays with `ack="@ack_…"` on the refused call, sending nothing else).

<!-- @seg buffer-stderr-err-suffix -->
### Reading the stderr of a buffered command: the `.err` suffix

A `@cmd_*` handle holds **both streams**, and the bare handle answers from
**stdout only**. Append `.err` to read the stderr instead:

```
grep "error" @cmd_abc.err                  # search the stderr
read_file("@cmd_abc.err")                  # read it
run_command("tail -20 @cmd_abc.err")       # slice it
```

<!-- @seg buffer-stderr-bare-search-misses -->
**A bare-handle search that finds nothing has not shown the command did not
print it** — it may have gone to stderr. That distinction matters most for a
wrapper script, which writes its own verdict to stderr while the program it
wraps writes to stdout.

<!-- @seg buffer-stderr-line-numbers-per-stream -->
Line numbers are per-stream: `@cmd_abc` numbers stdout, `@cmd_abc.err` numbers
stderr, so a slice of one is never an offset into the other.

<!-- @seg buffer-stderr-err-on-bg-file-tool -->
`.err` is rejected on `@bg_*` handles, which capture both streams into one log
file — use the bare handle there. On `@file_*` and `@tool_*` it resolves but
finds nothing, because those kinds carry no stderr.



<!-- @seg bg-job-start-and-end-turn -->
## Background jobs: start, end the turn, read after the wake

`run_command(..., run_in_background=true)` returns at once with `output_id` (`@bg_N`), a `record`
path and a `hint`. The job's outcome is not in that response. Do not poll with sleeps or repeated
status calls.

<!-- @seg bg-job-step-start -->
1. **Start the job.** Note the `output_id`.
<!-- @seg bg-job-step-end-turn -->
2. **Do other work, or end the turn.** With the codescout-companion plugin a hook
   watches the job's `record` and wakes the idle session when the job ends. The wake text reads
   `codescout background job @bg_N ended: exited 0 after 20s. Read it with run_command("tail -50 @bg_N").`
   `exited` carries the exit code; `terminated by signal` means the job was killed; `failed` means
   it could not be started or tracked. After 30 minutes a still-running job wakes you once with
   `is still running`, and that wake ends the watcher. Then run one `run_command` that names the
   handle (for example `run_command("tail -1 @bg_N")`) and end the turn: that read starts a new
   30-minute watcher. Without it no wake arrives when the job ends. Repeat after each
   `is still running`. The plugin also reports a job that ended unannounced at your next prompt.
<!-- @seg bg-job-step-read-after-wake -->
3. **After the wake, read the job:** `run_command("tail -50 @bg_N")`. That response carries the
   job's state and its output. The exit code in the wake is the last command's. For `cargo test | tail`
   that is `tail`'s `0`, even when cargo failed, so start the job without the pipe and search its
   buffer with `grep`.

<!-- @seg bg-wait-is-a-job -->
## Background jobs: wake at a time or on a condition

A wake needs a job, so a wait is a job. Do not wait in a loop inside a script: the loop holds the
turn until its own deadline, and an exit test that never matches costs that whole deadline
(measured: 180 s lost to one status string that the test did not match). End the turn instead.

<!-- @seg bg-wait-at-a-time -->
- **At a time:** `run_command("sleep 300", run_in_background=true)`. The wake arrives after 5
  minutes. Use `sleep 600` for 10. Re-arm it if you still need to wait.
<!-- @seg bg-wait-on-a-condition -->
- **On a condition:** `run_command("timeout 600 sh -c 'until <test>; do sleep 5; done'",
  run_in_background=true)`. `exited 0` means the test passed. `exited 124` means 600 s ran out.
  Run the test once by hand first, on real output, so it can match.

<!-- @seg bg-no-wake-arrives -->
## Background jobs: when no wake arrives, and waiting on another process

**No wake arrives** when the plugin or its hook is absent, when another harness runs the session,
or when a subagent started the job. The record file is still written. Use your harness's timer
and read the job when it fires, or read the `record` JSON: `state` is `running`, `exited` or
`failed`, and `exit_code` is `null` for a signal death. The file is
`$TMPDIR/codescout-bg/<server pid>-<token>-<handle>.json`.

<!-- @seg bg-no-wake-server-ended -->
**If the wake says the server has ended, do not read `@bg_N`.** Handle numbers restart at
`@bg_00000001` in every server, so the handle may now name a different job. The old job's record
stays `running` for good, because only its server could finalise it. The job itself may still run:
the wake gives its pid. Check that pid, not the handle.

<!-- @seg bg-no-wake-foreign-process -->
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

<!-- @seg path-relative-banner -->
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

<!-- @seg path-relative-allowlist -->
Relativization applies only to a fixed allowlist of path-valued JSON fields — a
key outside that allowlist keeps its absolute path by design (verbose,
never corrupt; do not assume every path-looking field in a response is
relative). It never touches file content, shell output, prose, or error
text — all byte-faithful. Root-valued fields (`cwd`,
`git_root`, `new_root`, `old_root`, `project_root`, `repo_root`, `root`)
stay absolute — they are the anchor the rest resolve against. This is a
display-time transform, not a change to what's on disk.

<!-- @seg path-relative-run-command-verbatim -->
To compare a path, read the value straight from the
response — an allowlisted path field is relative, a root field absolute,
and content is verbatim. **Relativization never rewrites `run_command`
output**, so a path literal in shell output survives byte for byte.

<!-- @seg path-relative-workspace-notice -->
That is a claim about relativization, not a property of the channel. One
other mechanism does write there: a live workspace notice is prepended
into `stdout`, so the warning sits in the
field that is actually read. `stdout` is therefore the command's own
bytes, optionally preceded by a `⚠ …` advisory and a blank line — so do
not hash, diff, or positionally parse it without allowing for that.

<!-- @seg anti-pattern-handle-to-foreign-reader -->
## Anti-patterns

- **A handle given to a non-codescout reader** (the harness's file-read tool, `cat`). Handles
  live only in codescout's server, so only codescout's `read_file`, `run_command` and `grep`
  resolve them.
<!-- @seg anti-pattern-pipe-into-trimmer -->
- **A pipe into a trimmer.** A foreground pipe that ends in a terminal filter
  (`cargo test 2>&1 | grep FAILED`) returns the filtered result plus an `unfiltered_output`
  handle to the first command's stdout. Under `CODESCOUT_GUARDS=strict` a pipe the capture
  cannot serve is refused, and so is every pipe under `run_in_background`: run the command
  bare and grep its buffer.
<!-- @seg anti-pattern-result-round-trip -->
- **A big result round-tripped into an argument.** Every read of a result over ~9 KB buffers,
  so write it to a file and pass the path where the tool takes a file parameter, instead of
  the content.
