---
anchors:
- src/cli/call.rs#call_tool sha256:e888a98406790815c8c74e8e0c62d7dfa750b466e79f4747e57681435ebf220f
- src/cli/call.rs#fill_text_fields sha256:ea95ea42dab4e28f86553ee8d5e15168edc83df37372b448d061770452de7cf9
- src/util/path_security.rs#door_shell_hazard sha256:069c2ef951505dedae161432201a6399654f8311e60c541ef860d44257f24498
- src/cli/py/codescout.py#read_input sha256:fa8817a6aa284b88c5a63a81889c91f78d4050b95f3e03f11e9f6c826427c5de
---

# A text field of a door input comes raw from stdin or a file — design

**Date:** 2026-11-21
**Direction:** point 4 of `docs/boxes/knowledge/horizon/2026-11-18-the-doc-tool-leaves-the-mcp-surface-and-ledger-work-goes.md` ("A markdown body passes a shell safely").
**Evidence:** the measurement of 2026-11-21 (scratchpad report `door-markdown-body-measurement.md`, its `repro.sh` and `repro-output.txt`; the numbers that matter are copied below, because the scratchpad is not durable).

## Intent

In this project `doc` is not in the MCP tool list (`[librarian] doc_over_mcp = false`), so every session writes trackers, bugs and memories through `codescout call doc '<json>'` (the door) or through a box verb (`codescout box <key> <verb>`). Both take one JSON object. A markdown body must therefore pass two layers: bash (backticks, `$`, `'`) and JSON (`\n`, `\"`, `\\`).

The user of this work is an **ordinary agent**: a session that knows the door from the one line in `.codescout/system-prompt.md`, and that can use the scripts, boxes and skills of the repository. Writing a markdown body must be the easy, natural path for it: **one command, no hand escaping, no helper script, no temporary file**, and no trap that writes a wrong text with exit 0.

## What the measurement found (2026-11-21, window 2026-11-07 to 2026-11-21)

- 57 real door call sites (all through `mcp__codescout__run_command`, none through `Bash`), 41 door writes in `usage.db` (`tool_name = 'call:doc'`), 38 of them with a markdown-like body.
- **0 broken bodies.** Weak evidence: the door had been the only route for about 15 hours, and the writers were mostly the sessions that built the door.
- **The cost is prevention, not failure.** No body went inline or through a heredoc. Every one went through a JSON encoder (`json.dumps`, `jq`, a box verb) or a JSON file written with `create_file`: 3 helper scripts of 24–33 lines, 4 ad-hoc Python scripts, 13+ JSON files.
- **The form the system prompt teaches is unsafe at the JSON layer.** With `codescout call doc - <<'EOF'`, a body `"C:\temp\new"` was written as `C:` + TAB + `emp` + newline + `ew`; exit 0, recorded as a success. An `old_string` holding `\t` was refused as "nothing scored above 0.5 similarity", with no word about escaping.
- **The bash layer bites every form but a quoted heredoc or a file.** Single quotes: one apostrophe is a bash syntax error, two (`rock'n'roll`) silently give `rocknroll`. Double quotes and an unquoted heredoc ran the backticks and expanded `$HOME`, exit 0.
- The one escape-free form found is markdown in a file plus `jq -n --rawfile body draft.md '{…,body:$body}' | codescout call doc -`.
- Box verbs share the JSON layer: `.codescout/scripts/{horizon,residuals}/add.py` and `albert-feedback/file.py` each do `json.loads(sys.stdin.read())`.
- `usage.db` cannot see the failures: in `call_tool` (`src/cli/call.rs`), invalid JSON returns before `crate::usage::door::record_call`, and a silently changed body is recorded as a success.

## Goals

1. **G1 — one text field raw from stdin, in one command.** `codescout call doc '<small json>' --text body - <<'EOF'` … `EOF`: the JSON carries no markdown, the body is read from stdin byte for byte, with no JSON escaping. The same for the box verbs.
2. **G2 — more text fields from files.** The same `--text <field> <file>` takes a field from a file, for a call that fills more than one (several `body_edits`).
3. **G3 — the silent JSON trap is refused.** An inline input whose string values hold a control character that a mis-escaped body produces is refused, with a hint that names G1's form.
4. **G4 — the bash trap is refused before the shell runs.** A door or box command whose text the shell would substitute (an unquoted heredoc, a backtick or `$` inside a double-quoted argument) is refused by `run_command` before it runs, with G1's form as the hint. A command whose only expansions are names that it sets itself is exempt (D5).
5. **G5 — the taught form is G1's form.** The system-prompt line, the door's `--help`, the box verbs' docstrings and every refusal of G3 and G4 teach it.

## Non-goals

- The MCP path of `doc` (other projects, or this one with the switch on). A model's tool call has no shell layer.
- Guarding string literals in a Python script's own source (`"C:\temp"` in a `codescout py` script is a TAB in Python too). That is the script author's language; D6 only teaches it.
- A second input format (markdown with frontmatter, approach B below).
- Shells other than the one `run_command` and `Bash` start (a `.sh` file the agent wrote and runs is not inspected).

## Anti-goals (a failure even if it works)

- A guard refuses a body that an encoder produced correctly **and that says so with `--encoded`** (D4), e.g. a TAB read from a file and sent by `codescout.call` with `json.dumps`.
- The door changes a body to "fix" it (turns a TAB back into `\t`). A body is written as given or refused.
- A refusal points at a way around the guard before G1's form. (D3's refusal names `--encoded` second, and only for JSON that `jq` or `json.dumps` produced.)
- The safe form costs more steps than the unsafe one.

## Approaches considered

- **A — `--text <field> <source>` (chosen).** The JSON stays small and inline; the text comes raw from stdin (`-`) or a file. One command in the common case of one body; files for several bodies. The user's addition on 2026-11-21 made stdin the default source, so the common case needs no file and no second step.
- **B — markdown input with frontmatter** (arguments in the frontmatter, body below). One call, and looks like an artifact. Rejected: one body per call (no several `body_edits`), a second input format, and no better at the bash layer than A with stdin.
- **C — guard and documented `jq` recipe only.** Cheapest. Rejected as the whole answer: prevention stays with the agent, one script per write, which is the cost the measurement found. Its guard is kept as G3.

The user chose A with C's guard on 2026-11-21, then asked for stdin as the source (so the two steps become one command) and for the bash-layer check in the same design.

## Design

### D1 — `--text` on the door

`codescout call <tool> <input> [--text <field> <source>]...` — repeatable; each occurrence takes exactly two values (clap `num_args = 2`), so neither the field nor the source is split on a character.

- **`<source>`** is `-` (stdin, read whole) or a file path. A file is read whole. Both must be UTF-8; invalid UTF-8 is refused with the source named. The value is the bytes exactly, trailing newline included. A relative path resolves against the process's current directory, like `@<file>` today (`read_at_or_stdin`, `src/cli/mod.rs`).
- **Stdin is used once.** At most one `--text … -` per call, and none when `<input>` is `-`: both refused by name, before anything is read.
- **`<field>`** is either a bare key (no `/`, no `~`) naming a top-level field (`body`), or a JSON Pointer (RFC 6901) starting with `/` (`/patch/body_edits/0/content`, `/fields/source`). The pointer's `~1` and `~0` are the escape for a key holding `/` or `~` (`docs/conventions/parsers-over-a-namespace.md`).
- **Where it may point.** Every segment but the last must exist in the parsed input (an object key, or an index inside an existing array). The last segment must be a key of an existing object. So `--text /patch/body_edits/0/content s.md` needs `body_edits[0]` in the JSON. Anything else is refused by name (which segment, what exists there). No intermediate object or array is created: a missing segment has more than one reading.
- **Two sources for one field are refused.** If the inline input already holds the target key, or the same field appears twice in `--text`, the call is refused (field and both sources named).
- **Order in `call_tool`:** parse the JSON → G3 guard on it (D3, unless `--encoded`) → apply every `--text` → `workspace` check, aliases (`normalize_params`), tool, as today. Text from `--text` is inserted after the guard, so a TAB from stdin or a file is never refused, and before the aliases, so `--text query -` reaches `semantic` like an inline `query` (`doc`'s only aliases are `query` and `q` for `semantic`, `librarian_param_aliases` in `src/librarian/adapter.rs`). No later repair (including the schema repairs of `docs/superpowers/specs/2026-11-20-flexible-doors-design.md`, whose `repair_by_schema` will sit right after `normalize_params`) changes the bytes of a string value; it may rename or move a key. Its owner session (15caa73b) confirmed this order on 2026-11-21: `--text` fills the field before that repair, so its string rule never sees raw text.
- **Recorded.** The `call:doc` row notes which fields came from `--text` (as JSON Pointers) and whether `--encoded` was given, so the 14-day measure can count them. *(Builder's call: a column, or a reserved key beside the recorded input.)*
- `--text` combines with `'<json>'` and `@<file>` inputs, and with `-` input only when every `--text` source is a file.
- `--schema` ignores `--text`.

### D2 — `--text` on the box verbs

`codescout box <key> <verb>` already passes its arguments to the verb as they are and inherits stdin (`run_verb_with`, `src/cli/boxes/run_verb.rs`). So the grammar lives in the Python helper, not in the runner:

- `codescout.read_input()` in `src/cli/py/codescout.py` returns the verb's input dict:
  - the JSON object comes from the first positional argument when it starts with `{` (`codescout box horizon add '{"entry_kind":"idea","title":"X"}' --text body -`), else from stdin; a first argument that starts with `{` and does not parse as one JSON object is refused by name, not read as text; a verb whose own free-text argument may start with `{` calls `read_input(json_argument=False)` and takes its JSON from stdin only; the other arguments stay the verb's, so a verb such as the frictions box's `note` (`docs/superpowers/specs/2026-11-21-frictions-box-design.md`, input "JSON on stdin, or arguments") keeps its own argument grammar beside it;
  - `--text <field> -` while the JSON also comes from stdin is refused by name before anything is read;
  - a refusal raises `codescout.InputError` (a `CodescoutError`), which each verb turns into its own `NOT DONE — <reason>` with exit 2, as its other refusals;
  - the G3 guard runs on that JSON;
  - then `--text <field> <source>` pairs from `sys.argv` are applied with D1's exact grammar, sources and refusals (stdin once; not when the JSON itself came from stdin).
- The three stdin-JSON verbs (`horizon/add.py`, `residuals/add.py`, `albert-feedback/file.py`) replace their own `json.loads(sys.stdin.read())` with it and keep their own field checks after it. Their docstrings show the one-command form.
- `.codescout/harness.md` § *Add a verb* says a verb that takes a JSON object reads it with `codescout.read_input()`.
- The helper's door calls (`codescout.call`) send `json.dumps` output and pass D4's flag, so a TAB that came from `--text` survives the second hop.

### D3 — the G3 guard (JSON layer)

- **Where it runs:** on every JSON input the door or `read_input` parses — `'<json>'`, `@<file>`, `-` (stdin) and a box verb's JSON — unless `--encoded` is given. The door cannot tell a hand-written `\t` on stdin from a real TAB that `jq` encoded; the user chose on 2026-11-21 to guard everything and let encoders declare themselves (option a), over guarding only the forms that are visibly hand-written (option b: inline argv, plus heredoc JSON decoded by `run_command`), because (a) has one check and also covers JSON files written by hand with `create_file` (14 of the 41 measured writes). Measured cost: 19 of 3297 markdown files under `docs/` and `.codescout/memories/` hold a real TAB, so a correct encoder call without the flag is refused rarely, and loudly.
- **What is refused:** a string value anywhere in the guarded input (keys included) that holds U+0009 (TAB), U+0008, U+000C, U+000D, or any other C0 control character except U+000A (newline). TAB, backspace, form feed and carriage return are what `\t`, `\b`, `\f`, `\r` become when a Windows path or a `\something` in prose is put into JSON unescaped. The newline is kept: it is the normal content of a body.
- **The refusal** names the field (as a JSON Pointer) and the escape, quotes about 40 characters around it, and says what the JSON text held: a `\t` (or `\r`, `\b`, `\f`) escape, probably from a `\` sequence such as `C:\temp` written by hand. A strict JSON parser refuses a raw TAB inside a string (serde_json and Python's `json.loads` both do), so what the guard sees is always a decoded escape, never a raw control character in the file or on stdin; the wording must not tell a user with a real TAB in `entry.json` the wrong cause. It shows the `--text <field> -` form for that field first. Then, as a second line: if this JSON came from `jq` or `json.dumps`, add `--encoded`. The guard is a refusal, never an entry in a `corrections` list.
- **It is recorded.** A guard refusal leaves a `call:doc` row in `usage.db` as a failed call, so the refusals can be counted. *(Builder's call: how, given that `record_call` runs after `run_tool` today; passing the refusal as the `Err` result to `record_call` without running the tool is one way.)*
- Literal `\n` in a body (a double escape) is **not** refused: prose about code writes it on purpose. It is out of reach of a guard.
- **An input that is not valid JSON** (a stray `\` such as `C:\Users` or `\d` makes it so) gets the same `--text <field> -` hint when the parse error sits next to a backslash, and leaves a failed `call:doc` row too (input recorded as unparsed). Today it returns before `record_call` with no hint (`src/cli/call.rs`, `call_tool`).

### D4 — the encoder's exemption

An encoder (`json.dumps`, `jq`) escapes a real TAB correctly, so its output declares itself with `--encoded`, which skips D3. It exists on the door and on `read_input` (so on every box verb). `codescout.call` passes it always. It is documented in the door's `--help` as "the input was produced by a JSON encoder, not written by hand", in the `jq` recipe, in the horizon box readme (`codescout box horizon add --encoded < entry.json`, `docs/boxes/knowledge/horizon/readme.md:76`) and in memory `research/python-script-runner-state-20261117`. The system-prompt line does not mention it: an agent writing a body by hand uses `--text`.

### D5 — the G4 guard (bash layer)

- **Where:** in `run_command`, beside the commit-message check (`crate::util::path_security::commit_message_backtick_hazard`, called from `src/tools/run_command/inner.rs` near the "Write the message with a quoted heredoc and `git commit -F`" hint). The server sees the command text before any shell does. All 57 measured door calls went through `run_command`.
- **Which commands:** a command line that runs `codescout call` or `codescout box`, where the program word is `codescout` or a path ending in `/codescout`.
- **What is refused** in such a command line:
  - an **unquoted heredoc** (`<<WORD` or `<<-WORD` whose delimiter has no quote) **anywhere in the same command line**, unless the exemption below applies — this covers `cat <<EOF | codescout call doc -` and `cat > draft.md <<EOF … EOF; codescout call doc '…' --text body draft.md`; or
  - the **JSON argument** (the input of `call <tool>`, the first `{…}` argument of a box verb) in **double quotes** holding a backtick or `$` (`$(`, `${`, `$NAME`). Other arguments (`--project "$PWD"`, `--text body "$DIR/draft.md"`, a verb's own flags) are not checked: they are paths and options, where expansion is wanted.
- **The exemption** *(amended 2026-12-28: 109 refusals in 30 days, 0 live backticks; 68 of them pass now; the exemption does not read where a heredoc ends, so it stays safe when it is wrong about that)*. Such a command runs when, from the first `<<` that is not visibly quoted, `"{` or `--body "` to the end of the command, the only expansion is `$NAME` or `${NAME}` of a name that the command sets before that point. The exact rule and what it does not protect: the doc comment of `door_tail_live_text` (`src/util/path_security.rs`).
- **The refusal** says what the shell would do (run the backticks, expand the variable) and shows G1's form with `<<'EOF'`. `acknowledge_risk=true` passes it, as for the commit check.
- **A second layer for `Bash`:** the companion plugin (`../claude-plugins/codescout-companion/hooks/`) gets the same test as a `PreToolUse` hook on `Bash`, for harnesses and sessions where `Bash` runs commands. It uses the same refusal text. *(Builder's call: a new hook file, or a branch in `pre-tool-guard.mjs`; and how the two implementations share their test vectors.)* That repository is separate: its change lands as its own commit there.
- Not refused: a single-quoted argument with an apostrophe problem. The shell reports it (syntax error) or, for two apostrophes, silently drops them; detecting the second needs the agent's intent. The hint of D3 and the taught form avoid it.

### D6 — what teaches it

- `.codescout/system-prompt.md`, the Project Rules line about the door: a markdown body goes `codescout call doc '<json without the body>' --text body - <<'EOF'` … `EOF` for `create` (and `append_entry`), and `--text /patch/body - <<'EOF'` for an `update` that overwrites a whole body (`update` takes `body` only under `patch`; a top-level `body` is `create`'s field; surgical edits use `--text /patch/body_edits/<i>/content <source>`); several bodies go through files with `--text <field> <file>`. The current heredoc-of-JSON form is no longer given for a markdown body.
- The door's `--help` for `input` and `--text`, with one example for a top-level field from stdin and one for a `body_edits` item from a file.
- `src/prompts/guides/scripting.md` (`get_guide("scripting")`): one line saying that a body in a `codescout py` script goes in a raw string (`r"""…"""`) or is read from a file, because `"C:\temp"` is a TAB in a Python literal as in JSON. Raised by the Code Mode research session (764cde1f, 2026-11-21), which also judged `--text` the right layer: Code Mode's point is that the model never hand-encodes the transport, and `--text body -` applies it to the shell door, while `codescout py` stays the layer for composing several calls.
- The answer of a successful `--text` call is unchanged (the tool's result). *(Builder's call: whether to report which fields came from `--text`.)*

## Constraints

- Expected surface in this repository: `src/cli/call.rs`, `src/cli/mod.rs`, `src/cli/py/codescout.py`, `src/tools/run_command/inner.rs`, `src/util/path_security.rs`, the three verbs, their tests (`tests/cli_call.rs`, `tests/test_box_*.py`, `src/tools/run_command/tests.rs`), `.codescout/system-prompt.md`, `.codescout/harness.md`. In the companion repository: one hook and its test.
- `tests/test_box_verbs_write_only_through_the_door.py` must stay green: a verb still opens no file for writing (reading a `--text` file is a read).
- Other branches touch `tests/cli_call.rs` (the E4c-2 controller has no objection to new tests there, per `docs/superpowers/specs/2026-11-20-flexible-doors-design.md`). Check `git diff experiments...<branch>` for `src/cli/call.rs` and `src/tools/run_command/` before planning.
- The door stays one JSON value on stdout; failures exit 1 with `{"ok":false,"error":…,"hint":…}` as today.
- Prompt text states the current situation only (`src/prompts/README.md`).

## Success

- A body holding a backtick, `$HOME`, `"`, `'`, `\` and three lines is written verbatim by **one** `run_command` call of the form `codescout call doc '{"action":"create",…}' --text body - <<'EOF'` (or `update` with `--text /patch/body -`), and by `codescout box horizon add '<json>' --text body - <<'EOF'`. A test asserts the bytes.
- Two `body_edits` sections from two files land verbatim in one call.
- The reproduction of `C:\temp\new` through `codescout call doc - <<'EOF'` (JSON on stdin) is refused, names `/body` and TAB, and its hint shows `--text body -`.
- A body with a live backtick or `$HOME` sent with `<<EOF` (unquoted) is refused by `run_command` before it runs.
- `codescout.doc.create(body=<text with a TAB>)` from a verb still succeeds (D4).
- After 14 days of use: the share of door writes with a body that use `--text`, the number of D3 and D5 refusals, and the number of new helper scripts in transcripts. *(Not a gate for landing; it is how the direction entry learns whether the form became the natural one.)*

## Left to the builder

The items marked *(Builder's call)* above; the error-message wording within D3's and D5's content rules; the test file layout; whether the door, `read_input` and the two D5 implementations share test vectors (recommended: one table of pointer cases and one table of shell cases).
