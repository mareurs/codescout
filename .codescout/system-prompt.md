# codescout — rules of this repository

- Change the set of `doc` actions that `tools/list` advertises in `advertised.rs`, not in the callable schema
- For three or more dependent `doc` calls or to filter rows, run a script with `codescout py - <<'EOF' … EOF` and import `doc` with `from codescout import doc`. Use `codescout py --help` for setup. In Python, use the built-in help on `doc` to list methods.
- Bugs filed before 2026-11-22 are files in `docs/issues/`: `codescout call doc '{"action":"find","kind":"bug","filter":{"status":{"in":["open","taken","investigating","zombie"]}}}'` lists them and does not list the box
- When a codescout tool, verb or hook costs you calls, file it with `codescout box frictions note --title "..." --tool <name>`: it attaches the failed calls of your session. `codescout box frictions recent` lists them first.
- Give a root-ledger entry (`codescout box add`; `codescout box runtime/runtime` reads the ledger) a topic: `codescout box add '{"title":"...","kind":"note","body":"...","fields":{"topics":["<topic>"]}}'`
