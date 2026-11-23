# Scripting

Write a script when a job needs three or more dependent `doc` calls, or a filter over rows.

- `codescout py - <<'EOF' ... EOF` runs a script from stdin.
- `codescout py <file> [args]` runs a file.
- `codescout py add <pkg>` installs a package into the venv.

A one-off script goes on stdin; a script worth keeping is committed in the repository.

```python
from codescout import doc
hits = [d for d in doc.find_iter(kind="bug", status="open")
        if "cache" in d["title"].lower()]
print(len(hits), *(d["title"] for d in hits))
```

- Every method except `find_iter` returns the tool's JSON unchanged; `find_iter` yields the items. An item has `kind`, `status`, `title`, `updated_at`, `key` and `rel_path`; `id` too where a key cannot name the document, and `abs_path` and `id` instead of `key` and `rel_path` where no index is derived.
- `doc.find_iter(**filters)` pages every row. It reads every page before it yields, so a loop may update rows. It refuses `semantic`, `query` and `q`: ranked chunks do not page; call `doc.find` once with a `limit`.
- A failed call raises `CodescoutError` with `error` and `hint`. Pass no `workspace`.
- A doc body goes in a raw string (`r"""..."""`) or is read from a file: `"C:\temp"` holds a TAB in a Python literal.
- Exit code 70 marks a runner failure and 2 a bad command line; any other code is the script's, or 128+n when signal n stopped the run. `codescout py:` stderr lines are the runner's.
- `help(doc)` lists the `doc` methods; `codescout call doc help [<action>]` the actions or an action's fields; `codescout call doc --schema` the schema. MCP lists only the common actions; the others work too.

The first run installs the packages its committed manifest declares: in an untrusted checkout, read `.codescout/py/requirements.txt` first. A manifest cannot include files: an `-r` or `-c` line is refused (exit 70). A first run or `add` can pass `run_command`'s 30 s default: give it a `timeout_secs`; a killed setup or `add` restarts from nothing. Outside `run_command`, call `codescout` by absolute path unless it is on PATH.

A script runs with your full rights, network included.
