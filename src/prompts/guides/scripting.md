# Scripting

Write a Python script when a job needs three or more dependent `doc` calls, or a filter over many rows. One script replaces the round trips.

- `codescout py - <<'EOF' ... EOF` runs a script from stdin.
- `codescout py <file> [args]` runs a file.
- `codescout py add <pkg>` installs a package into the project's venv.

A one-off script goes on stdin; a script worth keeping is committed in the repository.

```python
from codescout import doc
hits = [d for d in doc.find_iter(kind="bug", status="open")
        if "cache" in d["title"].lower()]
print("open bugs on cache:", len(hits), *(d["id"] for d in hits))
```

- Every method except `find_iter` returns the tool's JSON unchanged, `hints` included; `find_iter` yields the items. An item has `id`, `kind`, `status`, `title`, `abs_path`, `updated_at`.
- `doc.find_iter(**filters)` pages through every row. It refuses `semantic`, `query` and `q`: ranked chunks do not page, so call `doc.find` once with a `limit`.
- A failed call raises `CodescoutError` with `error` and `hint`.
- Exit code 70 marks a runner failure (setup, spawn) and 2 a bad command line; any other code is the script's own. Stderr lines starting `codescout py:` come from the runner: progress, or the reason for a 70 or a 2.
- `help(doc)` lists the `doc` methods. `codescout call doc --schema` prints the `doc` input schema.

A script runs with your full rights: it reads and writes any file you can, runs commands and uses the network.
