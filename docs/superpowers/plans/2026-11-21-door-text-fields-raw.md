# Door text fields, raw from stdin or a file — Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** An agent writes a markdown body through `codescout call doc` or a box verb in one command with no escaping (`--text body - <<'EOF'`), and the two silent traps (a mis-escaped `\t` in JSON, a shell-expanded body) are refused instead of written.

**Architecture:** A new Rust module `src/cli/text_fields.rs` holds the `--text` grammar, the control-escape guard and their messages; `src/cli/call.rs` wires them into `call_tool` and records every input-stage failure. The Python helper `src/cli/py/codescout.py` gets the same grammar as `read_input()`, checked against one shared table of cases. `run_command` gets a shell-layer gate beside the commit-message gate, and the companion plugin repeats it for `Bash`.

**Tech Stack:** Rust (clap, serde_json, regex), Python 3.13 (stdlib only), Node (companion hook).

**Spec:** `docs/superpowers/specs/2026-11-21-door-text-fields-raw-design.md` (approved 2026-11-21). Read it before any task; D1–D6 below refer to its sections.

## Global Constraints

- `--text <field> <source>`: repeatable, exactly two values per occurrence (clap `num_args = 2`); `<source>` is `-` or a path; `<field>` is a bare key (no `/`, no `~`) or an RFC 6901 JSON Pointer starting with `/`.
- Stdin is used once: at most one `--text … -`, and none when the JSON input itself is `-`. Refused by name before anything is read.
- Text from a source is the bytes exactly, trailing newline included; invalid UTF-8 is refused with the source named.
- Every segment but the last must exist; the last must be a key of an existing object; nothing is created; a key already in the input, or a field named twice, is refused naming the field and both sources.
- Guard: refuse a string value (keys included) holding U+0009, U+0008, U+000C, U+000D or any other C0 control character except U+000A, unless `--encoded`. The refusal names the field as a JSON Pointer and the escape (`\t`, `\r`, `\b`, `\f`, or `\u00XX`), quotes ~40 characters around it, says it came from an escape in the JSON text (probably a `\` sequence such as `C:\temp` written by hand), shows `--text <field> -` first, and names `--encoded` second and only "if this JSON came from jq or json.dumps". It is a refusal, never a `corrections` entry.
- Order in `call_tool`: parse → guard (unless `--encoded`) → apply `--text` → `workspace` check → `normalize_params` → tool. Nothing after `--text` changes the bytes of a string value.
- Door failures stay one JSON value on stdout, exit 1, `{"ok":false,"error":…,"hint":…}`. Box verb refusals stay `NOT DONE — <reason>`, exit 2.
- Agent-facing text states the current situation only: no "no longer", "formerly", "was" (`src/prompts/README.md` rule 9).
- Shared checkout: commit by pathspec, never `git add -A`; see `docs/conventions/shared-checkout-commit-sequence.md`. Work in a worktree under `.worktrees/`.

## Review Focus

1. **A `<<'EOF'` delimiter or `{` inside a single-quoted JSON argument** (`codescout call doc '{"body":"write <<EOF here"}'`): D5 must not refuse it — the opener is inside quotes. Pinned in Task 1.
2. **A body that legitimately contains `\t` as two characters** (prose about escapes, sent correctly as `\\t` in JSON): the guard must pass it — after decoding it is a backslash and a `t`, not a TAB. Pinned in Task 2.
3. **`--text` naming an alias key** (`--text query -` on `find`, where `doc`'s only aliases are `query` and `q` for `semantic`): the text must reach `semantic`, and an inline `semantic` plus `--text query -` must not silently keep one of the two. Pinned in Task 3.
4. **An empty stdin for `--text body -`** (the heredoc was empty): the field becomes the empty string and the tool decides, no hang and no refusal by the door. Pinned in Task 3.
5. **A box verb run with no stdin attached and no JSON argument** (interactive terminal): `read_input` must not block forever; when stdin is a TTY it reads nothing and treats the JSON as `{}`. Pinned in Task 4.

---

### Task 1: The shell-layer gate in `run_command` (D5)

**Files:**
- Modify: `src/util/path_security.rs` (new pub fn beside `commit_message_backtick_hazard`, reusing `heredoc_opener` and `strip_heredoc_bodies`)
- Modify: `src/tools/run_command/inner.rs` (new step 2.7 right after the step 2.6 commit-message gate, same `!buffer_only && !acknowledge_risk` condition)
- Test: unit tests in `src/util/path_security.rs`'s test module; one gate test in `src/tools/run_command/tests.rs`

**Interfaces:**
- Produces: `pub enum DoorShellHazard { UnquotedHeredoc { delimiter: String }, DoubleQuotedJson { excerpt: String } }` and `pub fn door_shell_hazard(command: &str) -> Option<DoorShellHazard>` in `crate::util::path_security`.

- [ ] **Step 1: Write the failing unit tests** — one table test `door_shell_hazard_table` with these rows (command → expected):
  - `codescout call doc '{"action":"update","id":"x"}' --text body - <<'EOF'\nC:\temp `x` $HOME\nEOF` → `None`
  - `codescout call doc '{"action":"update","id":"x"}' --text body - <<EOF\nbody\nEOF` → `UnquotedHeredoc { delimiter: "EOF" }`
  - `codescout call doc '{"action":"update","id":"x"}' --text body - <<-END\nbody\nEND` → `UnquotedHeredoc { delimiter: "END" }`
  - `cat <<EOF | codescout call doc -\n{}\nEOF` → `UnquotedHeredoc { delimiter: "EOF" }`
  - `cat > d.md <<EOF\nx\nEOF\ncodescout call doc '{"action":"update","id":"x"}' --text body d.md` → `UnquotedHeredoc { delimiter: "EOF" }`
  - `codescout call doc "{\"action\":\"create\",\"body\":\"run \`ls\`\"}"` → `DoubleQuotedJson { .. }`
  - `codescout call doc "{\"action\":\"create\",\"body\":\"$HOME\"}"` → `DoubleQuotedJson { .. }`
  - `codescout call doc '{"action":"find"}' --project "$PWD"` → `None` (only the JSON argument is checked)
  - `codescout box horizon add '{"title":"x"}' --text body - <<EOF\nb\nEOF` → `UnquotedHeredoc { delimiter: "EOF" }`
  - `./target/debug/codescout call doc - <<EOF\n{}\nEOF` → `UnquotedHeredoc { delimiter: "EOF" }`
  - `codescout call doc '{"body":"write <<EOF here"}'` → `None` (Review Focus 1)
  - `git commit -F - <<EOF\nmentions codescout call doc\nEOF` → `None` (the invocation is inside a heredoc body, not a command)
  - `cat <<EOF > notes.md\nx\nEOF` → `None` (no codescout call/box)
  - `codescout call doc <<\EOF\n{}\nEOF` → `None` (backslash-quoted delimiter is safe)

- [ ] **Step 2: Run them to see them fail**
  Run: `scripts/with-slot.sh cargo nextest run --no-default-features --lib -E 'test(door_shell_hazard)'`
  Expected: compile error (`door_shell_hazard` not found).

- [ ] **Step 3: Implement `door_shell_hazard`.** Look for an invocation `(?:^|[\s;&|(])(?:\S*/)?codescout\s+(?:call|box)\b` in `strip_heredoc_bodies(command)`; if none, `None`. Then scan the stripped text quote-aware (single and double quotes, backslash escapes, as `commit_message_backtick_hazard` does): an unquoted `<<`/`<<-` that is not `<<<` and whose delimiter matches `heredoc_opener`'s bare group (3) is `UnquotedHeredoc`; a double-quoted word whose content starts with `{` and holds an unescaped `` ` `` or `$` is `DoubleQuotedJson` (excerpt: first 40 chars). Doc comment states what is checked and what is not (other arguments; apostrophes in single quotes).

- [ ] **Step 4: Wire step 2.7 in `run_command_inner`.** Refuse with `RecoverableError::with_hint`. Exact text:
  - error for `UnquotedHeredoc`: ``the heredoc `<<{delimiter}` is unquoted, so the shell runs backticks and expands `$` in its body before codescout reads it``
  - error for `DoubleQuotedJson`: ``the JSON argument is in double quotes, so the shell runs backticks and expands `$` in it before codescout reads it: {excerpt}``
  - hint (both): ``Put the body after the command with a quoted delimiter, and keep the JSON in single quotes:\n  codescout call doc '{"action":"create","kind":"…","title":"…","rel_path":"docs/…"}' --text body - <<'EOF'\n  <markdown>\n  EOF\nAn update that overwrites a whole body:\n  codescout call doc '{"action":"update","id":"…","patch":{}}' --text /patch/body - <<'EOF'\nPass acknowledge_risk=true if the expansion is intended.``
  Test in `src/tools/run_command/tests.rs`: `run_command_refuses_a_door_call_with_an_unquoted_heredoc` asserts the error contains `is unquoted` and the hint contains `--text body - <<'EOF'`; `run_command_runs_a_door_call_with_a_quoted_heredoc_past_the_gate` asserts the same command with `<<'EOF'` is not refused by this gate (use a command that fails later for another reason, e.g. a missing binary path, and assert the error does not contain `is unquoted`).

- [ ] **Step 5: Run the tests to see them pass**
  Run: `scripts/with-slot.sh cargo nextest run --no-default-features --lib -E 'test(door_shell_hazard) | test(door_call_with)'`
  Expected: all PASS.

- [ ] **Step 6: Commit**
  ```bash
  git add src/util/path_security.rs src/tools/run_command/inner.rs src/tools/run_command/tests.rs
  git commit -m "feat(run_command): refuse a codescout call/box command whose body the shell would expand (unquoted heredoc, double-quoted JSON)" -- src/util/path_security.rs src/tools/run_command/inner.rs src/tools/run_command/tests.rs
  ```

### Task 2: The `--text` grammar and the guard as a pure module (D1, D3)

**Files:**
- Create: `src/cli/text_fields.rs` (register `mod text_fields;` in `src/cli/mod.rs`)
- Create: `tests/data/text_fields_cases.json` (the shared case table; Task 4 reads it too)
- Test: unit tests in `src/cli/text_fields.rs` driven by the table via `include_str!("../../tests/data/text_fields_cases.json")`

**Interfaces:**
- Produces (all `pub(crate)` in `crate::cli::text_fields`):
  - `struct TextArg { field: String, source: String }`
  - `fn check_stdin_use(input_is_stdin: bool, texts: &[TextArg]) -> Result<(), String>`
  - `fn read_source(source: &str, stdin: &mut dyn std::io::Read) -> Result<String, String>`
  - `fn apply_text(input: &mut serde_json::Value, field: &str, text: String, source: &str) -> Result<String, String>` — returns the normalized JSON Pointer it filled
  - `struct ControlHit { pointer: String, escape: String, context: String }` and `fn find_control_escape(input: &serde_json::Value) -> Option<ControlHit>`
  - `fn guard_refusal(hit: &ControlHit) -> (String, String)` — `(error, hint)`
  - `fn parse_error_hint(raw: &str, err: &serde_json::Error) -> Option<String>`

- [ ] **Step 1: Write the case table** `tests/data/text_fields_cases.json`: a JSON object with two arrays.
  - `"apply"`: items `{"name", "input", "field", "text", "expect"}` where `expect` is `{"input": <result object>, "pointer": "/…"}` or `{"refused": "<substring>"}`. Rows, at least: bare key `body` into `{"action":"create"}`; pointer `/patch/body_edits/0/content` into an input with one `body_edits` item; key with `/` via `~1` (`/fields/a~1b`); key with `~` via `~0`; missing intermediate (`/patch/x/y`) refused naming segment `x`; index past the end (`/patch/body_edits/3/content`) refused naming `3`; last segment on an array refused; target key already present refused naming the field; empty field `""` refused; bare key containing `~` refused with a hint to use a pointer.
  - `"guard"`: items `{"name", "json_text", "expect"}` where `expect` is `null` (passes) or `{"pointer", "escape"}`. Rows, at least: `{"body":"C:\\temp"}` (decodes to backslash + t: passes, Review Focus 2); `{"body":"C:\temp"}` → `/body`, `\t`; `{"body":"a\rb"}` → `\r`; `{"body":"a\u0001b"}` → `\u0001`; `{"body":"line\nline"}` passes; `{"patch":{"body_edits":[{"content":"x\fy"}]}}` → `/patch/body_edits/0/content`, `\f`; a key `{"a\tb":"x"}` → `{"pointer": "/a\\tb", "escape": "\\t"}` (a pointer is shown with each control character written as its JSON escape, so the refusal stays on one line).

- [ ] **Step 2: Write the failing Rust tests** `apply_cases_match_the_shared_table` and `guard_cases_match_the_shared_table` (iterate the table, assert each row), plus `check_stdin_use_refuses_two_stdin_sources`, `check_stdin_use_refuses_stdin_text_when_the_input_is_stdin`, `read_source_refuses_invalid_utf8_naming_the_source`, `read_source_keeps_the_trailing_newline`, `guard_refusal_shows_text_first_and_encoded_second` (hint's first line contains `--text body -`; the word `--encoded` appears only on a later line, after `jq or json.dumps`), `parse_error_hint_names_text_when_the_error_is_at_a_backslash` (raw `{"body":"C:\Users"}` → `Some` containing `--text body -`), `parse_error_hint_is_none_for_a_missing_brace`.

- [ ] **Step 3: Run them to see them fail**
  Run: `scripts/with-slot.sh cargo nextest run --no-default-features --lib -E 'test(text_fields::)'`
  Expected: compile error (module empty).

- [ ] **Step 4: Implement the module.** Guard error text: ```{pointer}` holds a {escape} decoded from an escape in the JSON text, probably a `\` sequence such as `C:\temp` written by hand: …{context}…``. Hint: line 1 ``Send the text raw instead: codescout call doc '<json without {field}>' --text {field} - <<'EOF' … EOF``; line 2 ``If this JSON came from jq or json.dumps, add --encoded.`` For `{field}` use the bare key when the pointer has one segment, else the pointer. `parse_error_hint` returns the same line 1 (field `body`) when the byte at or just before `err.line()/err.column()` is `\`.

- [ ] **Step 5: Run the tests to see them pass** (same command). Expected: PASS.

- [ ] **Step 6: Commit** `src/cli/text_fields.rs`, `src/cli/mod.rs`, `tests/data/text_fields_cases.json` with message `feat(door): the --text grammar and the control-escape guard as one module with a shared case table`.

### Task 3: Wire `--text`, `--encoded` and the recording into the door (D1, D3, D4)

**Files:**
- Modify: `src/cli/call.rs` (`CallArgs`, `outcome_of`, `call_tool`, module doc's output contract)
- Modify: `src/usage/door.rs` only if `record_call` needs no change (it should not: see Step 3)
- Test: `tests/cli_call.rs`

**Interfaces:**
- Consumes: everything Task 2 produces.
- Produces: `CallArgs { …, text: Vec<String> /* pairs, flattened */, encoded: bool }`; `pub(crate) async fn call_tool(ctx: &ToolContext, tool: &str, raw_input: &str, texts: &[TextArg], encoded: bool, stdin: &mut dyn std::io::Read) -> Outcome`.

- [ ] **Step 1: Write the failing integration tests** in `tests/cli_call.rs` (use the existing `fixture`/`codescout`/`printed` helpers; a new helper `door_with(fx, args: &[&str], stdin: &[u8]) -> Output` that pipes stdin):
  - `a_body_from_stdin_is_written_byte_for_byte` — create a spec, then `update` with `--text body -` and stdin `` "Run `ls` in C:\\temp\\new and $HOME.\nIt's \"fine\".\n\tindented\n" `` (real TAB, real backslashes); `get` the artifact and assert the body equals those bytes.
  - `two_body_edits_from_two_files_land_in_one_call` — `--text /patch/body_edits/0/content a.md --text /patch/body_edits/1/content b.md`.
  - `a_mis_escaped_backslash_is_refused_and_names_the_field` — stdin input `{"action":"create",…,"body":"C:\temp"}` via `-`: exit 1, error contains `` `/body` `` and `\t`, hint's first line contains `--text body -`.
  - `encoded_input_passes_a_real_tab` — same JSON with `--encoded`: exit 0.
  - `text_on_stdin_while_the_input_is_stdin_is_refused_before_reading` — `codescout call doc - --text body -`: exit 1, error names stdin.
  - `an_alias_key_from_text_reaches_its_field` — `find` with `--text query -` (stdin `zzz`) answers as `semantic="zzz"` would (assert exit 0 and the answer equals the inline-`semantic` call's); and inline `"semantic":"a"` plus `--text query -` exits 1 naming both `query` and `semantic` (Review Focus 3).
  - `an_empty_stdin_gives_an_empty_field` — `--text body -` with empty stdin reaches the tool (the answer is the tool's own, not a door refusal naming `--text`) (Review Focus 4).
  - `input_stage_failures_leave_a_usage_row` — in a fixture with `.codescout/usage.db` present: one parse failure, one guard refusal, one `--text` pointer miss; each leaves a `call:doc` row with outcome not `success`; the parse failure's `input_json` is `{"_door":{"unparsed":"…"}}`.
  - `a_text_call_records_its_fields_and_encoded` — the row's `input_json` holds `"_door":{"text":["/body"],"encoded":false}`.
  - `invalid_json_at_a_backslash_carries_the_text_hint` — inline `{"action":"find","q":"C:\Users"}`: hint contains `--text`.

- [ ] **Step 2: Run them to see them fail**
  Run: `scripts/with-slot.sh cargo nextest run --no-default-features --test cli_call`
  Expected: FAIL (unknown argument `--text`).

- [ ] **Step 3: Implement.**
  - `CallArgs`: `#[arg(long = "text", num_args = 2, value_names = ["FIELD", "SOURCE"], action = clap::ArgAction::Append)] text: Vec<String>` and `#[arg(long)] encoded: bool`. Doc comments are the `--help` text (D6): `--text` — "Fill a string field raw from SOURCE (`-` = stdin, or a file), with no JSON escaping. FIELD is a key (`body`) or a JSON Pointer (`/patch/body_edits/0/content`). Example: codescout call doc '{\"action\":\"create\",\"kind\":\"…\",\"title\":\"…\",\"rel_path\":\"docs/…\"}' --text body - <<'EOF'; an `update` fills `/patch/body`"; `--encoded` — "The input was produced by a JSON encoder (jq, json.dumps), not written by hand: skip the check for control characters decoded from escapes."
  - `outcome_of`: build `Vec<TextArg>` from pairs; `check_stdin_use(raw == "-", &texts)` before `read_at_or_stdin`; pass `&mut std::io::stdin()` to `call_tool`.
  - `call_tool`: start the timer at the top. Parse; on error record and return failure with `parse_error_hint`. Guard unless `encoded`. For each `TextArg`: `read_source` then `apply_text`; collect pointers. Then the existing `workspace` check, `normalize_params`, tool. Record every outcome from parse onward through one local closure/fn so the input-stage failures and the tool result go through the same `record_call` path. The recorded `Value` is the effective input plus top-level `"_door": {"text": [pointers], "encoded": bool}` when `texts` is non-empty or `encoded`; for a parse failure it is `{"_door": {"unparsed": <first 2000 chars of raw>}}`. A reserved key, not a column: `record_call`'s lean INSERT fails on a schema it does not match (`src/usage/door.rs`, doc of `record_call`), so a new column would cost a migration.
  - An inline key plus a `--text` for an alias of the same field (`semantic` and `query`): after `apply_text` and before `normalize_params`, refuse when two keys that `librarian_param_aliases(tool)` maps to one field are both present and one came from `--text`. (`normalize_params` would otherwise keep one in silence.)
  - Update the module doc's **Output contract** paragraph for `--text` and `--encoded`.

- [ ] **Step 4: Run the tests to see them pass** (same command, then `scripts/with-slot.sh cargo nextest run --no-default-features --lib -E 'test(guide_tests)'` for the existing door unit tests). Expected: PASS.

- [ ] **Step 5: Commit** `src/cli/call.rs`, `tests/cli_call.rs` (and `src/usage/door.rs` if touched): `feat(door): --text fills a field raw from stdin or a file; --encoded; input-stage failures are recorded`.

### Task 4: `codescout.read_input()` and the three verbs (D2, D4)

**Files:**
- Modify: `src/cli/py/codescout.py` (add `InputError`, `read_input`, `_apply_text`, `_control_escape`; `call` passes `--encoded`; add both names to `__all__`)
- Modify: `.codescout/scripts/horizon/add.py`, `.codescout/scripts/residuals/add.py`, `.codescout/scripts/albert-feedback/file.py` (their `read_input` uses the helper; docstrings show the one-command form)
- Modify: `.codescout/harness.md` § *Add a verb* (one sentence: a verb that takes a JSON object reads it with `codescout.read_input()`, which gives `--text <field> <source>` and `--encoded` to every verb)
- Test: `tests/test_py_helper_module.py`, `tests/test_box_horizon_add.py`, `tests/test_box_residuals_add.py`, `tests/test_box_albert_feedback_file.py`

**Interfaces:**
- Consumes: `tests/data/text_fields_cases.json` (Task 2); the door's `--encoded` (Task 3).
- Produces: `class InputError(CodescoutError)`; `def read_input(argv=None, stdin=None, *, json_argument=True) -> tuple[dict, list[str]]` — `argv` defaults to `sys.argv[1:]`, `stdin` to `sys.stdin`; returns the input dict and the arguments it did not consume.

- [ ] **Step 1: Write the failing helper tests** in `tests/test_py_helper_module.py`:
  - `test_read_input_matches_the_shared_apply_table` and `test_read_input_matches_the_shared_guard_table` — load `tests/data/text_fields_cases.json`, run each row through `read_input` (apply rows: JSON as argv[0], `--text field <tmpfile>`), assert the same outcome as the Rust table.
  - `test_read_input_takes_json_from_the_first_argument_only_when_it_starts_with_a_brace`
  - `test_a_first_argument_that_starts_with_a_brace_but_is_not_an_object_is_refused`
  - `test_json_argument_false_reads_json_from_stdin_and_leaves_a_brace_argument_to_the_verb`
  - `test_text_from_stdin_while_the_json_comes_from_stdin_is_refused`
  - `test_encoded_skips_the_guard`
  - `test_a_tty_stdin_with_no_json_argument_gives_an_empty_object` (pass a stub stdin whose `isatty()` is True; Review Focus 5)
  - `test_unconsumed_arguments_are_returned` (`["{}", "--days", "3"]` → rest `["--days", "3"]`)
  - `test_call_passes_encoded` — extend the existing stub assertion style of `test_call_sends_action_and_args_on_stdin` to assert `--encoded` is in argv.

- [ ] **Step 2: Write the failing verb tests** — in each of the three verb test files, one test `test_<verb>_takes_the_body_raw_from_stdin_with_text`: run the verb with JSON as argv[0], `--text body -`, stdin = the markdown of Task 3's first test; assert the body the stubbed door received equals those bytes; and one test `test_<verb>_refuses_a_mis_escaped_body` (`NOT DONE —`, exit 2, message names `/body`).

- [ ] **Step 3: Run them to see them fail**
  Run: `python3 -m pytest tests/test_py_helper_module.py tests/test_box_horizon_add.py tests/test_box_residuals_add.py tests/test_box_albert_feedback_file.py -q`
  Expected: FAIL (`read_input` missing).

- [ ] **Step 4: Implement.** Same grammar, refusals and guard wording as Task 2 (Python's `json.loads` is strict by default, as `serde_json` is). In each verb, `read_input` becomes: `data, _ = codescout.read_input()` inside `try`, `except codescout.InputError as e: raise Refusal(str(e))`, then the verb's existing field checks unchanged. Docstrings: replace "Input on stdin is one JSON object" with the JSON-argument form plus `--text body - <<'EOF'`, keeping stdin JSON as the alternative.

- [ ] **Step 5: Run the tests to see them pass** — the Step 3 command plus `python3 -m pytest tests/test_box_verbs_write_only_through_the_door.py -q`. Expected: PASS.

- [ ] **Step 6: Commit** the five Python files, the four test files and `.codescout/harness.md`: `feat(box): codescout.read_input gives every JSON verb --text and --encoded; horizon, residuals and albert-feedback use it`.

### Task 5: Teach the form (D6)

**Files:**
- Modify: `.codescout/system-prompt.md` (Project Rules line about the door, line 39 today)
- Modify: `src/prompts/guides/scripting.md` (one line)
- Modify: `docs/trackers/ledgers/horizon/readme.md:76` (the `add` verb line)
- Modify: memory `research/python-script-runner-state-20261117` via `memory(action="write")` (only the line that teaches JSON to a box verb)
- Modify: the direction entry `docs/trackers/ledgers/horizon/2026-11-18-the-doc-tool-leaves-the-mcp-surface-and-ledger-work-goes.md` — a point-4 status paragraph like the existing point-6 one (through `codescout call doc` `update` with `--text`, which this plan just built)

- [ ] **Step 1: Edit the system-prompt line.** Replace ``inline JSON, `@file`, or `-` with a quoted heredoc for a markdown body`` with: ``inline JSON or `@file`; a markdown body goes raw after the command: `codescout call doc '{"action":"create","kind":"…","title":"…","rel_path":"docs/…"}' --text body - <<'EOF'` … `EOF` (an `update` overwrites a whole body with `--text /patch/body -`; several bodies: `--text <field> <file>`, field a key or a JSON Pointer)``. Keep the rest of the line.
- [ ] **Step 2: Add the scripting-guide line:** ``A body in a `codescout py` script goes in a raw string (`r"""…"""`) or is read from a file: `"C:\temp"` is a TAB in a Python literal, as in JSON.`` Keep it repo-neutral (the guide test refuses repo text).
- [ ] **Step 3: Edit the horizon readme line** to ``codescout box horizon add '{"entry_kind":"idea","title":"…"}' --text body - <<'EOF'``, with `< entry.json` kept as ``codescout box horizon add --encoded < entry.json`` for JSON made by a script.
- [ ] **Step 4: Edit the memory** the same way for JSON built by a script (`--encoded`).
- [ ] **Step 5: Run the prompt gates**
  Run: `scripts/with-slot.sh cargo nextest run --no-default-features --lib -E 'test(prompt_surfaces_reference_only_real_tools) | test(reader_docs_contain_no_retired_call_forms) | test(guide)'`
  Expected: PASS. `ONBOARDING_VERSION` is not bumped: `.codescout/system-prompt.md` is not the `onboarding_prompt` slice or `build_system_prompt_draft()` (`src/prompts/README.md` § Versioning).
- [ ] **Step 6: Commit** the system prompt, the guide, the readme and the direction entry (the memory is committed with them: `.codescout/memories/research/python-script-runner-state-20261117.md`): `docs(door): the taught form of a markdown body is --text body - with a quoted heredoc`.

### Task 6: The `Bash` hook in the companion plugin (D5, second layer)

**Files (repository `../claude-plugins/codescout-companion/`):**
- Create: `hooks/door-shell-guard.mjs`
- Create: `hooks/door-shell-guard.test.sh`
- Modify: `hooks/hooks.json` (a `PreToolUse` entry, matcher `Bash`, before `pre-tool-guard.mjs`'s entry is fine — order does not matter, both can deny)

**Interfaces:**
- Consumes: Task 1's table and refusal text (copy the 14 rows into the test; the two repositories cannot share a file).

- [ ] **Step 1: Write the failing test** `door-shell-guard.test.sh` in the style of `pre-tool-guard.test.sh`: feed each row as `{"tool_name":"Bash","tool_input":{"command":…}}` on stdin; rows Task 1 expects `None` must exit 0 with no deny; the others must print a `permissionDecision: "deny"` whose reason contains `is unquoted` or `double quotes` and `--text body - <<'EOF'`.
- [ ] **Step 2: Run it to see it fail** — `bash hooks/door-shell-guard.test.sh` → FAIL (file missing).
- [ ] **Step 3: Implement** `door-shell-guard.mjs` with `denyPreToolUse` from `hooks/lib.mjs`, the same detection as Task 1 (strip heredoc bodies, quote-aware scan) and Task 1's exact error and hint text.
- [ ] **Step 4: Run it to see it pass.** Expected: PASS. Also run `bash hooks/pre-tool-guard.test.sh` (unchanged, still PASS).
- [ ] **Step 5: Commit in that repository** by pathspec: `feat(hooks): door-shell-guard refuses a codescout call/box Bash command whose body the shell would expand`.

### Finish

- [ ] Run `./scripts/gate.sh --check` in the worktree; record `GATE EXITS`.
- [ ] Fast-forward `experiments`, remove the worktree with `scripts/worktree-remove.sh --stop --wait 5 <path>`.
- [ ] `post_notice` to the repository: the door and box verbs take `--text <field> -`; `run_command` refuses an unquoted heredoc in a codescout call/box command; scripts that pipe `jq`/`json.dumps` output into a box verb add `--encoded`.
- [ ] The new behavior reaches sessions only after `./scripts/rb.sh` and `/mcp`, which needs the user's OK.
