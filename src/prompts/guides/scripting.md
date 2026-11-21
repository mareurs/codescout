# Scripting

Write a Python script when a job needs three or more dependent `doc` calls, or a filter over many rows.

- `codescout py - <<'EOF' ... EOF` runs a script from stdin.
- `codescout py <file> [args]` runs a file.
- `codescout py add <pkg>` installs a package into the project's venv.

A one-off script goes on stdin; a script worth keeping is committed in the repository.

```python
from codescout import doc
hits = [d for d in doc.find_iter(kind="bug", status="open")
        if "cache" in d["title"].lower()]
print(len(hits), *(d["id"] for d in hits))
```

- Every method except `find_iter` returns the tool's JSON unchanged; `find_iter` yields the items. An item has `id`, `kind`, `status`, `title`, `abs_path`, `updated_at`.
- `doc.find_iter(**filters)` pages through every row. It reads every page before it yields, so a loop may update rows. It refuses `semantic`, `query` and `q`: ranked chunks do not page; call `doc.find` once with a `limit`.
- A failed call raises `CodescoutError` with `error` and `hint`. Pass no `workspace`.
- A doc body goes in a raw string (`r"""..."""`) or is read from a file: `"C:\temp"` holds a TAB in a Python literal.
- Exit code 70 marks a runner failure and 2 a bad command line; any other code is the script's own, or 128+n when signal n stopped the run. Stderr lines starting `codescout py:` are the runner's.
- `help(doc)` lists the `doc` methods. `codescout call doc --schema` prints the `doc` input schema, every action; MCP lists only the common ones. `graft`, `state_at`, `rekey_prefix`, `gather`, `link`, `graph`, `list_stale`, `event_list` and `augment` work too.

The first run installs the packages its committed manifest declares: in a checkout you do not trust, read `.codescout/py/requirements.txt` first. A manifest cannot include files: an `-r` or `-c` line is refused (exit 70). A first run or an `add` can pass `run_command`'s 30 s default: give it a `timeout_secs`; a killed setup or `add` restarts from nothing. Outside `run_command`, call `codescout` by absolute path unless it is on PATH.

A script runs with your full rights, network included.
