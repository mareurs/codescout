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
"""
import json
import os
import subprocess

__all__ = ["CodescoutError", "call", "run", "hot_view", "doc", "box"]

_MAX_PAGE = 500
_MAX_OFFSET = 100000
_SEMANTIC_ARGUMENTS = ("semantic", "query", "q")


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


def _environment(name):
    value = os.environ.get(name)
    if not value:
        raise CodescoutError(
            f"{name} is not set; run this script with `codescout py`, which sets it",
            exit_code=-1,
        )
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


def call(tool, **args):
    """Run `codescout call <tool>` with `args` as the JSON input; return the parsed result."""
    binary = _environment("CODESCOUT_BIN")
    project = _environment("CODESCOUT_PROJECT")
    proc = _execute([binary, "call", tool, "-", "--project", project], json.dumps(args))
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
    """Return the hot-view object for a collection key; `{"shown": false, ...}` when it cannot show."""
    binary = _environment("CODESCOUT_BIN")
    project = _environment("CODESCOUT_PROJECT")
    proc = _execute([binary, "hot-view", key, "--json", "--project", project])
    if proc.returncode in (0, 2):
        is_json, value = _parsed(proc.stdout)
        if is_json and isinstance(value, dict):
            return value
    raise _failure(proc)


def _record_created(result):
    """Append the repository-relative path of a file `doc.create` made to `$CODESCOUT_BOX_CREATED`.

    Only when that variable is set (`codescout box <key> <verb>` sets it) and the result names the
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
    """The box a verb runs in, from the `CODESCOUT_BOX_*` variables `codescout box` sets."""

    def key(self):
        """The box key, such as `frictions`."""
        return _environment("CODESCOUT_BOX_KEY")

    def dir(self):
        """The collection folder, relative to the repository root."""
        return _environment("CODESCOUT_BOX_DIR")

    def state_dir(self):
        """The absolute folder the box keeps its state in; git ignores it."""
        return _environment("CODESCOUT_BOX_STATE")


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

    def graft(self, **args):
        """Fold one entry row's history into another."""
        return call("doc", action="graft", **args)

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
        """Append the next PREFIX-N entry to a tracker, assigning its id atomically."""
        return call("doc", action="append_entry", **args)

    def update_entry(self, **args):
        """Patch one entry row of a tracker in place."""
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
        """Attach or replace a document's augmentation (prompt and params)."""
        return call("doc", action="augment", **args)

    def gather(self, **args):
        """Collect an augmented document's refresh context without writing."""
        return call("doc", action="gather", **args)

    def list_stale(self, **args):
        """List augmentations older than a threshold."""
        return call("doc", action="list_stale", **args)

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


doc = _Doc()
box = _Box()
