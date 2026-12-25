"""Call codescout's `doc` actions as Python functions. Standard library only.

    from codescout import doc
    bugs = doc.find(kind="bug", filter={"status": {"eq": "open"}})
    for row in doc.find_iter(kind="spec"):
        print(row.get("id") or row["key"])

Every call runs one `codescout` subprocess and returns the tool's JSON unchanged, envelope and
`hints` included. A failed call raises `CodescoutError` with `exit_code`, `error`, `hint` (or None),
`stderr` and `body` (the whole JSON object the binary printed, or None). Run the script with
`codescout py`, which sets `CODESCOUT_BIN` and `CODESCOUT_PROJECT`; the module raises
`CodescoutError` without them.

A verb that takes one JSON object reads it with `read_input()`:

    data, rest = codescout.read_input()

The object comes from the first argument when that starts with `{`, else from stdin. `--text
<field> <source>` (repeatable) fills one string field from stdin (`-`) or a file, so the text never
passes through JSON escaping; `--encoded` says an encoder wrote the JSON. A refusal raises
`InputError`.

A verb of a box files and changes entries with the core's own writes, for the box it runs in:

    key = codescout.box.add(entry_kind="residual", title="...", body="...")
    codescout.box.now(key, "what is under way")
    codescout.box.edit(key, "old words", "new words")
    codescout.box.close(key, "done", "why")

Each returns the key of the entry; a refusal raises `CodescoutError` with the reason.
`codescout.box.key()` is the address the verb runs under, `<box>/<collection>` (a box verb: `<box>`), and `box()` and
`collection()` are its two parts (`collection()` is `None` for a box verb, which names its target with
`add(collection=...)`): a verb files into `key()`, never into a name written in its code.

A verb may not import `subprocess`, so `git` answers come from here, read-only:

    full_sha, patch_id = codescout.git.patch_id("HEAD~1")   # `git show <sha> | git patch-id --stable`
    branch = codescout.git.branch()

`patch_id` ignores the user's git config, so the id is the same on every machine. Both raise
`CodescoutError` with the reason (an unknown revision, a merge or empty commit, a detached HEAD).
"""
import json
import os
import re
import subprocess
import sys

__all__ = ["CodescoutError", "InputError", "call", "read_input", "run", "hot_view", "doc", "box"]

_MAX_PAGE = 500
_MAX_OFFSET = 100000
_SEMANTIC_ARGUMENTS = ("semantic", "query", "q")
_CONTEXT_RADIUS = 20
_KEYS_SHOWN = 10
# An RFC 6901 array index: ASCII digits, no leading zero except `0` itself.
_ARRAY_INDEX = re.compile(r"0|[1-9][0-9]*", re.ASCII)
# A collection of a box: plain names (the key grammar) joined by `/`; `files` and `scripts` are
# the support folders of a box and never a collection's name.
_COLLECTION_PATH = re.compile(r"[a-z0-9]+(-[a-z0-9]+)*(/[a-z0-9]+(-[a-z0-9]+)*)*", re.ASCII)
_SUPPORT_FOLDERS = frozenset({"files", "scripts"})


class CodescoutError(Exception):
    """A codescout call failed: `exit_code`, `error`, `hint`, `stderr` and `body` say how."""

    def __init__(self, error, *, exit_code=1, hint=None, stderr="", body=None):
        text = error if hint is None else f"{error} (hint: {hint})"
        super().__init__(text)
        self.exit_code = exit_code
        self.error = error
        self.hint = hint
        self.stderr = stderr
        self.body = body


class InputError(CodescoutError):
    """`read_input` refused the input: the JSON, a `--text` argument or a `--text` source."""

    def __init__(self, error, *, hint=None):
        super().__init__(error, exit_code=2, hint=hint)


def _environment(name):
    value = os.environ.get(name)
    if not value:
        # `codescout py` sets the project and the binary; only a box verb sets the CODESCOUT_BOX_* names.
        remedy = "run this script with `codescout py`, which sets it"
        if name.startswith("CODESCOUT_BOX_"):
            remedy = "a script of a box runs as a verb: `codescout box <box>[/<collection>] <verb>`"
        raise CodescoutError(f"{name} is not set; {remedy}", exit_code=-1)
    return value


def _execute(argv, stdin=None):
    try:
        return subprocess.run(
            argv,
            input=stdin,
            capture_output=True,
            text=True,
            encoding="utf-8",
            errors="replace",
        )
    except OSError as e:
        raise CodescoutError(f"cannot run {argv[0]}: {e}", exit_code=-1) from e


def _parsed(text):
    """Return (True, value) when `text` is JSON, else (False, None)."""
    try:
        return True, json.loads(text)
    except ValueError:
        return False, None


def _failure(proc):
    is_json, body = _parsed(proc.stdout)
    if is_json and isinstance(body, dict) and "error" in body:
        hint = body.get("hint")
        return CodescoutError(
            str(body["error"]),
            exit_code=proc.returncode,
            hint=None if hint is None else str(hint),
            stderr=proc.stderr,
            body=body,
        )
    detail = proc.stderr.strip() or proc.stdout.strip() or "no output"
    return CodescoutError(
        f"codescout exited {proc.returncode}: {detail}",
        exit_code=proc.returncode,
        stderr=proc.stderr,
        body=body if is_json and isinstance(body, dict) else None,
    )


def _box_failure(proc, key, verb):
    """The error of a `codescout box <address> <verb> --json` that exited non-zero.

    A refusal (`NOT DONE`, exit 2) is an object with `not_done` and maybe `hint`: its reason is the
    error. A write that wrote and then failed (`add` exits 1 when its commit step fails) answers
    with the key of the entry, which the error names so that a retry does not file it twice.
    """
    is_json, body = _parsed(proc.stdout)
    if is_json and isinstance(body, dict):
        reason = body.get("not_done", body.get("not_shown"))
        if isinstance(reason, str):
            hint = body.get("hint")
            return CodescoutError(
                reason,
                exit_code=proc.returncode,
                hint=None if hint is None else str(hint),
                stderr=proc.stderr,
                body=body,
            )
        if body.get("done") is True and isinstance(body.get("key"), str):
            detail = proc.stderr.strip() or "no output"
            return CodescoutError(
                f"codescout box {key} {verb} wrote the entry {body['key']} and exited "
                f"{proc.returncode}: {detail}",
                exit_code=proc.returncode,
                stderr=proc.stderr,
                body=body,
            )
    return _failure(proc)


def call(tool, **args):
    """Run `codescout call <tool>` with `args` as the JSON input; return the parsed result."""
    binary = _environment("CODESCOUT_BIN")
    project = _environment("CODESCOUT_PROJECT")
    proc = _execute([binary, "call", tool, "-", "--project", project, "--encoded"], json.dumps(args))
    if proc.returncode != 0:
        raise _failure(proc)
    is_json, value = _parsed(proc.stdout)
    if not is_json:
        raise CodescoutError(
            f"codescout printed output that is not JSON: {proc.stdout[:200]!r}",
            exit_code=proc.returncode,
            stderr=proc.stderr,
        )
    return value


def run(*argv):
    """Run `codescout <argv...>`; return its stdout parsed as JSON, or the text when it is not JSON."""
    proc = _execute([_environment("CODESCOUT_BIN"), *argv])
    if proc.returncode != 0:
        raise _failure(proc)
    is_json, value = _parsed(proc.stdout)
    return value if is_json else proc.stdout


def hot_view(key):
    """Return the hot-view object for a collection (its address `<box>/<collection>`, or its bare name
    when one box holds it); `{"shown": false, ...}` when it cannot show."""
    binary = _environment("CODESCOUT_BIN")
    project = _environment("CODESCOUT_PROJECT")
    proc = _execute([binary, "hot-view", key, "--json", "--project", project])
    if proc.returncode in (0, 2):
        is_json, value = _parsed(proc.stdout)
        if is_json and isinstance(value, dict):
            return value
    raise _failure(proc)


def _text_hint(field):
    return (
        f"Send the text raw instead: give the JSON without `{field}`, and add `--text {field} -` "
        "with the text on stdin (a heredoc: <<'EOF' … EOF)"
    )


def _no_constant(name):
    raise ValueError(f"`{name}` is not JSON")


def _is_tty(stream):
    isatty = getattr(stream, "isatty", None)
    try:
        return bool(isatty()) if callable(isatty) else False
    except (ValueError, OSError):
        return False


def _split_arguments(argv):
    """Take the `--text <field> <source>` pairs and `--encoded` out of `argv`.

    Returns `(texts, encoded, rest)`: the pairs in order, whether `--encoded` was given, and every
    other argument in order.
    """
    texts, encoded, rest = [], False, []
    i = 0
    while i < len(argv):
        argument = argv[i]
        if argument == "--text":
            if i + 2 >= len(argv):
                raise InputError(
                    "`--text` takes two values, a field and a source: `--text body -` reads "
                    "stdin, `--text body notes.md` reads a file"
                )
            texts.append((argv[i + 1], argv[i + 2]))
            i += 3
        elif argument == "--encoded":
            encoded = True
            i += 1
        else:
            rest.append(argument)
            i += 1
    return texts, encoded, rest


def _escape_segment(segment):
    return segment.replace("~", "~0").replace("/", "~1")


def _unescape_segment(segment):
    out = []
    chars = iter(segment)
    for c in chars:
        if c != "~":
            out.append(c)
            continue
        following = next(chars, None)
        if following == "0":
            out.append("~")
        elif following == "1":
            out.append("/")
        elif following is None:
            raise ValueError(
                f"`{segment}` ends in a bare `~`; a JSON Pointer writes `~0` for `~` and `~1` for `/`"
            )
        else:
            raise ValueError(
                f"`~{following}` in `{segment}` is not an escape; a JSON Pointer writes `~0` for "
                "`~` and `~1` for `/`"
            )
    return "".join(out)


def _parse_field(field):
    """The key path a `--text` field names: a bare top-level key or an RFC 6901 JSON Pointer."""
    if field == "":
        raise InputError(
            "the `--text` field is empty; name a top-level key (`body`) or a JSON Pointer "
            "(`/patch/body_edits/0/content`)"
        )
    if field.startswith("/"):
        try:
            return [_unescape_segment(s) for s in field[1:].split("/")]
        except ValueError as e:
            raise InputError(f"`--text {field}`: {e}") from None
    if "/" in field or "~" in field:
        raise InputError(
            f"the `--text` field `{field}` holds a `/` or a `~` but does not start with `/`; a "
            "bare key holds neither. Write it as a JSON Pointer: start with `/`, and write `~1` "
            "for a `/` and `~0` for a `~` inside a key."
        )
    return [field]


def _pointer_of(segments):
    return "".join("/" + _escape_segment(s) for s in segments)


def _shown(pointer):
    return "the input" if pointer == "" else f"`{pointer}`"


def _holds_keys(mapping):
    if not mapping:
        return "holds no keys"
    keys = [f"`{k}`" for k in list(mapping)[:_KEYS_SHOWN]]
    if len(mapping) > _KEYS_SHOWN:
        keys.append("…")
    return "holds the keys " + ", ".join(keys)


def _describe(value):
    if value is None:
        return "null"
    if isinstance(value, bool):
        return "a boolean"
    if isinstance(value, (int, float)):
        return "a number"
    if isinstance(value, str):
        return "a string"
    if isinstance(value, list):
        return "an array"
    return "an object"


def _apply_text(data, field, text, source):
    """Put `text` at `field` in `data`; return the normalized JSON Pointer filled.

    `field` is a bare top-level key or a JSON Pointer. Every segment but the last must exist; the
    last must be a new key of an existing object. Nothing is created on the way, and a refusal
    leaves `data` untouched. `source` names where `text` came from.
    """
    segments = _parse_field(field)
    pointer = _pointer_of(segments)
    *parents, last = segments
    current = data
    here = ""
    for segment in parents:
        if isinstance(current, dict):
            if segment not in current:
                raise InputError(
                    f"`--text {field}`: segment `{segment}` does not exist: {_shown(here)} "
                    f"{_holds_keys(current)}"
                )
            current = current[segment]
        elif isinstance(current, list):
            length = len(current)
            if not _ARRAY_INDEX.fullmatch(segment):
                raise InputError(
                    f"`--text {field}`: segment `{segment}` is not an index: {_shown(here)} is an "
                    f"array of {length} item(s)"
                )
            if len(segment) > 18 or int(segment) >= length:
                raise InputError(
                    f"`--text {field}`: segment `{segment}` is past the end: {_shown(here)} is an "
                    f"array of {length} item(s)"
                )
            current = current[int(segment)]
        else:
            raise InputError(
                f"`--text {field}`: segment `{segment}` cannot be followed: {_shown(here)} holds "
                f"{_describe(current)}, not an object or an array"
            )
        here += "/" + _escape_segment(segment)
    if isinstance(current, dict):
        if last in current:
            raise InputError(
                f"`--text {field}`: `{pointer}` already holds a value, from the JSON input or an "
                f"earlier `--text`; the source `{source}` would be a second source for it. Give "
                "the text once."
            )
        current[last] = text
        return pointer
    if isinstance(current, list):
        raise InputError(
            f"`--text {field}`: {_shown(here)} holds an array of {len(current)} item(s), and the "
            f"last segment must be a key of an object. Name the item first: `{here}/0/{last}`."
        )
    raise InputError(
        f"`--text {field}`: {_shown(here)} holds {_describe(current)}, and the last segment must "
        "be a key of an object."
    )


def _escape_name(c):
    names = {"\t": "\\t", "\b": "\\b", "\f": "\\f", "\r": "\\r", "\n": "\\n"}
    return names.get(c) or f"\\u{ord(c):04x}"


def _written(text):
    """`text` with each control character written as its JSON escape."""
    return "".join(_escape_name(c) if ord(c) < 0x20 else c for c in text)


def _hit_in(text, pointer):
    for at, c in enumerate(text):
        if ord(c) < 0x20 and c != "\n":
            around = text[max(0, at - _CONTEXT_RADIUS) : at + 1 + _CONTEXT_RADIUS]
            return pointer, _escape_name(c), _written(around)
    return None


def _control_escape(value, pointer=""):
    """The first string or key in `value` that holds a control character other than newline.

    Returns `(pointer, escape, context)` or None. Walks object keys and string values, arrays by
    index; a key's own `~` and `/` and control characters are written escaped in the pointer.
    """
    if isinstance(value, str):
        return _hit_in(value, pointer)
    if isinstance(value, list):
        for i, item in enumerate(value):
            hit = _control_escape(item, f"{pointer}/{i}")
            if hit is not None:
                return hit
    elif isinstance(value, dict):
        for key, item in value.items():
            at_key = f"{pointer}/{_written(_escape_segment(key))}"
            hit = _hit_in(key, at_key) or _control_escape(item, at_key)
            if hit is not None:
                return hit
    return None


def _guard_error(hit):
    pointer, escape, context = hit
    error = (
        f"{_shown(pointer)} holds a {escape} decoded from an escape in the JSON text, probably a "
        f"`\\` sequence such as `C:\\temp` written by hand: …{context}…"
    )
    inner = pointer[1:] if pointer.startswith("/") else None
    if inner is None:
        field = "body"
    elif "/" not in inner and "~" not in inner:
        field = inner
    else:
        field = pointer
    hint = _text_hint(field) + "\nIf this JSON came from jq or json.dumps, add --encoded."
    return InputError(error, hint=hint)


def _read_stream(stream, label):
    """Read a stream whole and decode it as UTF-8, bytes exactly (no newline translation)."""
    try:
        raw = getattr(stream, "buffer", stream).read()
    except (ValueError, OSError) as e:
        raise InputError(f"cannot read {label}: {e}") from None
    if isinstance(raw, bytes):
        try:
            return raw.decode("utf-8")
        except UnicodeDecodeError as e:
            raise InputError(
                f"{label} is not valid UTF-8 (first invalid byte at offset {e.start})"
            ) from None
    return raw


def _read_source(source, stdin):
    if source == "-":
        return _read_stream(stdin, "stdin (`-`)")
    try:
        with open(source, "rb") as f:
            raw = f.read()
    except OSError as e:
        raise InputError(f"cannot read the `--text` source `{source}`: {e}") from None
    try:
        return raw.decode("utf-8")
    except UnicodeDecodeError as e:
        raise InputError(
            f"`{source}` is not valid UTF-8 (first invalid byte at offset {e.start}); `--text` "
            "takes UTF-8 text"
        ) from None


def _check_stdin_use(json_from_stdin, texts):
    """Refuse a second reader of stdin, by name, before anything is read."""
    on_stdin = [field for field, source in texts if source == "-"]
    if json_from_stdin and on_stdin:
        raise InputError(
            f"`--text {on_stdin[0]} -` and the JSON input both read stdin, and stdin is read "
            "once. Give the JSON as the first argument (it starts with `{`), or the text as a file."
        )
    if len(on_stdin) > 1:
        raise InputError(
            f"`--text {on_stdin[0]} -` and `--text {on_stdin[1]} -` both read stdin, and stdin is "
            "read once. Give one of them as a file."
        )


def _backslash_hint(raw, error):
    """The `--text` hint for a parse error that sits at a backslash (`C:\\Users`, `\\d`), else None."""
    at = getattr(error, "pos", None)
    if at is None:
        return None
    if raw[at : at + 1] == "\\" or (at > 0 and raw[at - 1 : at] == "\\"):
        return _text_hint("body")
    return None


def _parse_object(raw, origin):
    try:
        value = json.loads(raw, parse_constant=_no_constant)
    except ValueError as e:
        hint = _backslash_hint(raw, e)
        if origin == "stdin":
            raise InputError(
                f"the input on stdin is not JSON ({e}); send one JSON object", hint=hint
            ) from None
        raise InputError(
            f"the first argument starts with `{{` but is not JSON ({e}); give one JSON object, "
            "or send the JSON on stdin",
            hint=hint,
        ) from None
    if not isinstance(value, dict):
        raise InputError("the input must be one JSON object")
    return value


def read_input(argv=None, stdin=None, *, json_argument=True):
    """Return `(input, rest)`: the verb's JSON object and the arguments this function did not take.

    The JSON object is the first argument when it starts with `{` (and `json_argument` is true), else
    stdin; a first argument that starts with `{` and is not one JSON object is refused. A verb whose
    own text argument may start with `{` passes `json_argument=False`. A terminal stdin with no JSON
    argument gives `{}`. Unless `--encoded` is given, the JSON is refused when a string holds a
    control character (other than newline) that an escape decoded to: the usual cause is `C:\\temp`
    written by hand. Then each `--text <field> <source>` puts the text of `-` (stdin) or a file
    into one string field, at a top-level key or a JSON Pointer, exactly as the door's `--text`
    does; the text is not guarded. Raises `InputError` on any refusal.

    `argv` defaults to `sys.argv[1:]` and `stdin` to `sys.stdin`.
    """
    argv = list(sys.argv[1:] if argv is None else argv)
    stdin = sys.stdin if stdin is None else stdin
    texts, encoded, rest = _split_arguments(argv)
    seen = {}
    for field, _source in texts:
        pointer = _pointer_of(_parse_field(field))
        if pointer in seen:
            raise InputError(
                f"`--text {field}` and `--text {seen[pointer]}` both fill `{pointer}`; give the "
                "text once"
            )
        seen[pointer] = field
    argument = rest.pop(0) if json_argument and rest and rest[0].lstrip().startswith("{") else None
    terminal = argument is None and _is_tty(stdin)
    _check_stdin_use(argument is None and not terminal, texts)
    if argument is not None:
        data = _parse_object(argument, "argument")
    elif terminal:
        data = {}
    else:
        data = _parse_object(_read_stream(stdin, "stdin"), "stdin")
    if not encoded:
        hit = _control_escape(data)
        if hit is not None:
            raise _guard_error(hit)
    for field, source in texts:
        _apply_text(data, field, _read_source(source, stdin), source)
    return data, rest


def _record_created(result):
    """Append the repository-relative path of a file `doc.create` made to `$CODESCOUT_BOX_CREATED`.

    Only when that variable is set (`codescout box <address> <verb>` sets it) and the result names the
    file: in `rel_path` (git-root-relative), else in `abs_path` (made relative to the project
    root). A failed create raises before this runs.
    """
    target = os.environ.get("CODESCOUT_BOX_CREATED")
    if not target or not isinstance(result, dict):
        return
    relative = result.get("rel_path")
    if isinstance(relative, str) and relative:
        relative = relative.replace(os.sep, "/")
    else:
        path = result.get("abs_path")
        if not isinstance(path, str):
            return
        root = os.path.realpath(_environment("CODESCOUT_PROJECT"))
        relative = os.path.relpath(os.path.realpath(path), root).replace(os.sep, "/")
    with open(target, "a", encoding="utf-8") as f:
        f.write(relative + "\n")


class _Box:
    """The box a verb runs in, from the `CODESCOUT_BOX_*` variables `codescout box` sets.

    `add`, `now`, `edit` and `close` run the core verb of the same name for this box: the entry
    is sent as one JSON object on stdin, the answer is the key of the entry, and a refusal
    (`NOT DONE`, exit 2) raises `CodescoutError` with the reason as `error`. Each writes through
    the one door the core verbs use and takes the project write lock; the helper runs no `git`
    command and stages nothing. `add` commits the entry it files when the readme says
    `commit: new-entries`; `now`, `edit` and `close` leave the commit to the verb that called them.
    In a box whose readme says `commit: batched`, each write is recorded instead and
    `codescout box flush` commits it at the end of the turn; the answer then carries
    `"pending": true` and no `commit` string, so the helper prints no commit note for it.
    On success the helper prints what the core said about committing on its own stderr: the
    `git add … && git commit …` line that `now`, `edit` and `close` answer with, and the commit
    notes of `add` ("committed <sha>", "not committed: <reason>"); it relays only a `commit`
    string. Nothing is written to stdout; the return value is the key alone.
    """

    def key(self):
        """The address the verb runs under: `<box>/<path...>` (such as `quality/bugs`, or `harness/evals/context-miner` for a collection inside a group), or `<box>` for a box verb."""
        return _environment("CODESCOUT_BOX_KEY")

    def box(self):
        """The box the collection is in: the part of `key()` before the first `/`, such as `quality`."""
        return self.key().partition("/")[0]

    def collection(self):
        """The collection's path below its box: the part of `key()` after the first `/`, such as `bugs`, or `evals/context-miner` when the collection sits in a group.

        `None` when the key has no `/`: a box verb runs for the whole box and names its collection
        on each write (`add(collection=...)`).
        """
        box, slash, collection = self.key().partition("/")
        return collection if slash else None

    def dir(self):
        """The collection folder, relative to the repository root."""
        return _environment("CODESCOUT_BOX_DIR")

    def state_dir(self):
        """The absolute folder the box keeps its state in; git ignores it. Write there with `save_state`; read with `open`."""
        return _environment("CODESCOUT_BOX_STATE")

    def save_state(self, name, text):
        """Write `text` to the file `name` in `state_dir()`, replacing it; return the absolute path.

        This is the one way a verb writes there: the door guard (`tests/test_box_verbs_write_only_through_the_door.py`)
        refuses `open(..., "w")` in a verb. Read the file back with a plain `open(path)`. `name` is a plain file
        name: no `/` or `\\`, not `.`, `..` or `.gitignore` (the folder's own rule that keeps git out of it).
        The file is written to a temporary name and renamed, so a reader never sees half of it.
        Raises `ValueError` for a bad `name`, `TypeError` for a `text` that is not `str`, and
        `CodescoutError` when the state folder is missing (`codescout box` makes it before it runs a verb;
        this method does not, because a folder without its `.gitignore` shows in `git status`).
        """
        if not isinstance(name, str) or name in ("", ".", "..", ".gitignore") or "/" in name or "\\" in name:
            raise ValueError(f"the name of a state file is a plain file name, not {name!r}")
        if not isinstance(text, str):
            raise TypeError(f"the text of a state file is a str, not {type(text).__name__}")
        folder = self.state_dir()
        if not os.path.isdir(folder):
            raise CodescoutError(
                f"the state folder {folder} does not exist; run the verb with `codescout box <key> <verb>`, which makes it",
                exit_code=-1,
            )
        path = os.path.join(folder, name)
        temporary = f"{path}.{os.getpid()}.tmp"
        try:
            with open(temporary, "w", encoding="utf-8", newline="") as f:
                f.write(text)
            os.replace(temporary, path)
        except OSError as e:
            try:
                os.unlink(temporary)
            except OSError:
                pass
            raise CodescoutError(f"cannot write {path}: {e}", exit_code=-1) from e
        return path


    def add(self, *, collection=None, **fields):
        """File a new entry in this box; return its key.

        `collection` names the collection of the box to file it in: its path below the box, plain
        names joined by `/` (`stats`, or `evals/context-miner` inside a group). A collection verb
        may leave it out to write in its own collection; a box verb must name it.

        `fields` is the entry object of `codescout box <address> add`: `entry_kind` (or `kind`),
        `title`, `body`, and optionally `status` and `fields` (a dict). The core refuses any
        other key, and a live entry with the same title.
        """
        return self._write("add", None, fields, collection)

    def now(self, entry, text, *, collection=None):
        """Replace the `## Now` section of `entry` (a key, a fragment of one, or a title) with `text`; return its key."""
        return self._write("now", entry, {"text": text}, collection)

    def edit(self, entry, old=None, new=None, *, title=None, fields=None, status=None, collection=None):
        """Change `entry`; return its key.

        Either `old` and `new`: replace the one occurrence of `old` in the body with `new` (`""`
        deletes it). Or any of `title`, `fields` (a dict; a `None` value deletes the field) and
        `status` (a status of the box that is not terminal; `close` takes a terminal one). The two
        forms do not mix.
        """
        sets = {}
        if title is not None:
            sets["title"] = title
        if fields is not None:
            sets["fields"] = fields
        if status is not None:
            sets["status"] = status
        if sets and (old is not None or new is not None):
            raise CodescoutError(
                "edit: `old` and `new` change the body, `title`, `fields` and `status` change the frontmatter; give one kind of change per call",
                exit_code=2,
            )
        if sets:
            return self._write("edit", entry, sets, collection)
        return self._write("edit", entry, {"old": old, "new": new}, collection)

    def close(self, entry, status, text=None, *, collection=None):
        """Move `entry` to the terminal status `status`, with `text` as its reason; return its key."""
        fields = {"status": status}
        if text is not None:
            fields["text"] = text
        return self._write("close", entry, fields, collection)

    def _collections(self):
        """The collections of this box, `<box>/<path...>`, sorted: every folder below the box folder, at
        any depth, that holds a `readme.md`. A `files`, a `scripts` and a hidden folder are not entered.
        Empty when the folder cannot be read."""
        try:
            box_dir = os.path.join(_environment("CODESCOUT_PROJECT"), _environment("CODESCOUT_BOX_DIR"))
            found = []
            for here, folders, files in os.walk(box_dir):
                folders[:] = sorted(
                    name for name in folders
                    if name not in _SUPPORT_FOLDERS and not name.startswith(".")
                )
                if here != box_dir and "readme.md" in files:
                    found.append(os.path.relpath(here, box_dir).replace(os.sep, "/"))
        except (OSError, CodescoutError):
            return []
        return [f"{self.key()}/{path}" for path in sorted(found)]

    def _target(self, collection, verb_name):
        """The address a write goes to: `<box>/<collection>`, or the key of the running verb."""
        key = self.key()
        if collection is None:
            if "/" not in key:
                message = f"a box verb names its collection: codescout.box.{verb_name}(collection=...)"
                listed = self._collections()
                if listed:
                    message += f"; collections of {key}: {', '.join(listed)}"
                raise ValueError(message)
            return key
        if not isinstance(collection, str) or not _COLLECTION_PATH.fullmatch(collection) or any(
            segment in _SUPPORT_FOLDERS for segment in collection.split("/")
        ):
            raise ValueError(
                "collection must be the path of a collection of this box: names of lowercase letters "
                "and digits with single '-' between runs, joined by '/', none of them `files` or "
                f"`scripts`: {collection!r}"
            )
        return f"{key.partition('/')[0]}/{collection}"

    def _write(self, verb, entry, fields, collection=None):
        key = self._target(collection, verb)
        binary = _environment("CODESCOUT_BIN")
        project = _environment("CODESCOUT_PROJECT")
        argv = [binary, "box", "--project", project, "--json", key, verb]
        if entry is not None:
            argv.append(entry)
        # `json.dumps` escapes a tab or a line break; `--encoded` says an encoder wrote the JSON.
        argv.append("--encoded")
        proc = _execute(argv, json.dumps(fields))
        if proc.returncode != 0:
            raise _box_failure(proc, key, verb)
        is_json, body = _parsed(proc.stdout)
        entry_key = body.get("key") if is_json and isinstance(body, dict) else None
        if not isinstance(entry_key, str) or not entry_key:
            raise CodescoutError(
                f"codescout box {key} {verb} answered without the key of the entry: "
                f"{proc.stdout[:200]!r}",
                exit_code=proc.returncode,
                stderr=proc.stderr,
                body=body if is_json and isinstance(body, dict) else None,
            )
        notes = proc.stderr
        commit = body.get("commit")
        if isinstance(commit, str):
            notes += ("" if not notes or notes.endswith("\n") else "\n") + commit
        if notes:
            sys.stderr.write(notes if notes.endswith("\n") else notes + "\n")
            sys.stderr.flush()
        return entry_key


class _Doc:
    """One method per `doc` action. Each takes the action's arguments as keywords."""

    def find(self, **args):
        """Search or list documents by kind, status, filter or a semantic query."""
        return call("doc", action="find", **args)

    def get(self, **args):
        """Read one document, optionally one heading, its links or its entries."""
        return call("doc", action="get", **args)

    def create(self, **args):
        """Create a document with frontmatter and a body."""
        result = call("doc", action="create", **args)
        _record_created(result)
        return result

    def update(self, **args):
        """Patch a document's frontmatter, body or augmentation."""
        return call("doc", action="update", **args)

    def move(self, **args):
        """Move a document to a new path."""
        return call("doc", action="move", **args)

    def delete(self, **args):
        """Delete a document."""
        return call("doc", action="delete", **args)

    def link(self, **args):
        """Add a manual link between two documents."""
        return call("doc", action="link", **args)

    def graph(self, **args):
        """Walk the link graph from a document."""
        return call("doc", action="graph", **args)

    def state_at(self, **args):
        """Show a document as of a commit or a timestamp."""
        return call("doc", action="state_at", **args)

    def append_entry(self, **args):
        """Append the next PREFIX-N section to a prose ledger, assigning its id atomically."""
        return call("doc", action="append_entry", **args)

    def update_entry(self, **args):
        """Refused: codescout does not write augmentation params. Records live in a box."""
        return call("doc", action="update_entry", **args)

    def rekey_prefix(self, **args):
        """Rename a PREFIX-N namespace (dry run by default); call as `doc.rekey_prefix(**{"from": "T", "to": "X"})`."""
        return call("doc", action="rekey_prefix", **args)

    def event_create(self, **args):
        """Append an immutable event record to a document."""
        return call("doc", action="event_create", **args)

    def event_list(self, **args):
        """List a document's events, newest first."""
        return call("doc", action="event_list", **args)

    def augment(self, **args):
        """Refused: an augmentation is the sidecar file the document declares with `expects_augmentation:`; write it and commit it."""
        return call("doc", action="augment", **args)

    def find_iter(self, *, page=200, **filters):
        """Return an iterator over every `find` item, paging with `offset` while `hints.more_in_scope` is positive.

        Reads every page before yielding, so updating rows inside the loop is safe: an update moves
        its row (by `updated_at`) or out of the filter, and a lazy walk would skip rows.
        `page` is the SQL page size, 1 to 500 (the server clamps `limit` to 500); `offset` advances
        by `page`. A page can hold fewer rows than `page` and still not be the last. A semantic
        query (`semantic`, `query`, `q`) is refused: ranked chunk results do not page by offset.
        Raises `CodescoutError` when a page has no `items` list, or when the next offset would pass
        100000, the server's offset clamp.
        """
        if not 1 <= page <= _MAX_PAGE:
            raise ValueError(f"page must be between 1 and {_MAX_PAGE}, the server's limit clamp")
        for name in _SEMANTIC_ARGUMENTS:
            if name in filters:
                raise CodescoutError(
                    f"doc.find_iter does not take `{name}`: semantic results are ranked chunks "
                    "and do not page by offset; call doc.find once with a limit",
                    exit_code=-1,
                )
        items = []
        offset = 0
        while True:
            result = self.find(limit=page, offset=offset, **filters)
            page_items = result.get("items") if isinstance(result, dict) else None
            if not isinstance(page_items, list):
                raise CodescoutError(
                    f"doc.find returned no `items` list at offset {offset}: "
                    f"{json.dumps(result)[:200]}",
                    exit_code=-1,
                    body=result if isinstance(result, dict) else None,
                )
            items.extend(page_items)
            more = (result.get("hints") or {}).get("more_in_scope")
            if isinstance(more, bool) or not isinstance(more, (int, float)) or more <= 0:
                return iter(items)
            offset += page
            if offset > _MAX_OFFSET:
                raise CodescoutError(
                    f"doc.find_iter cannot read past offset {_MAX_OFFSET}, the server's offset "
                    f"clamp; {more} more rows match: narrow the filter",
                    exit_code=-1,
                )


class _Git:
    """Read-only git answers for a verb, which may not import `subprocess` itself.

    Each call runs `git` in the project folder (`CODESCOUT_PROJECT`) and raises `CodescoutError`
    with the reason when git refuses. Nothing here writes.
    """

    def _run(self, *args, stdin=None, neutral=False):
        # Bytes in and out: a patch with a non-UTF-8 line must reach `git patch-id` unchanged, and
        # the text-mode `_execute` would replace the byte and sum another patch. `neutral` drops
        # the user's and the system's git config (`GIT_CONFIG_GLOBAL`, `GIT_CONFIG_SYSTEM`).
        argv = ["git", "-C", _environment("CODESCOUT_PROJECT"), *args]
        env = None
        if neutral:
            env = {**os.environ, "GIT_CONFIG_GLOBAL": os.devnull, "GIT_CONFIG_SYSTEM": os.devnull}
        try:
            return subprocess.run(argv, input=stdin, capture_output=True, env=env)
        except OSError as e:
            raise CodescoutError(f"cannot run git: {e}", exit_code=-1) from e

    @staticmethod
    def _text(data):
        return data.decode("utf-8", errors="replace")

    def patch_id(self, sha):
        """Return `(full commit sha, 40-hex patch-id)` of `git show <sha> | git patch-id --stable`.

        `sha` is any revision git resolves to a commit (a short sha, `HEAD~1`, a branch name); a
        value that starts with `-` is refused, so it cannot reach git as an option. A commit with
        no patch of its own (a merge, an empty commit) has no patch-id and raises.
        """
        if not isinstance(sha, str) or not sha or sha.startswith("-"):
            raise CodescoutError(
                f"{sha!r} is not a commit: a revision is not empty and does not start with `-`",
                exit_code=-1,
            )
        resolved = self._run("rev-parse", "--verify", "--quiet", f"{sha}^{{commit}}")
        full = self._text(resolved.stdout).strip()
        if resolved.returncode != 0 or not full:
            raise CodescoutError(
                f"{sha} does not name a commit in this repository",
                exit_code=-1,
                stderr=self._text(resolved.stderr),
            )
        # The user's diff and color settings must not change the sum: `diff.noprefix` gave another
        # patch-id with no error, and `color.ui=always` turned every commit into "no patch-id".
        # So `show` runs without the user's and the system's git config, with the prefixes pinned
        # and no color, external diff or textconv.
        shown = self._run(
            "show",
            "--no-color",
            "--no-ext-diff",
            "--no-textconv",
            "--src-prefix=a/",
            "--dst-prefix=b/",
            full,
            neutral=True,
        )
        if shown.returncode != 0:
            reason = self._text(shown.stderr).strip()
            raise CodescoutError(
                f"git show {full[:12]} failed: {reason}", exit_code=-1, stderr=reason
            )
        summed = self._run("patch-id", "--stable", stdin=shown.stdout, neutral=True)
        words = self._text(summed.stdout).split()
        if summed.returncode != 0 or not words:
            raise CodescoutError(
                f"commit {full[:12]} has no patch-id: it carries no patch of its own "
                "(a merge or an empty commit)",
                exit_code=-1,
                stderr=self._text(summed.stderr),
            )
        return full, words[0]

    def branch(self):
        """Return the name of the current branch; raise when HEAD is detached."""
        done = self._run("symbolic-ref", "--short", "-q", "HEAD")
        name = self._text(done.stdout).strip()
        if done.returncode != 0 or not name:
            raise CodescoutError(
                "HEAD is detached, so there is no current branch name", exit_code=-1
            )
        return name




doc = _Doc()
box = _Box()
git = _Git()
