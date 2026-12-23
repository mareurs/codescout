# codescout — rules of this repository

- For three or more dependent `doc` calls or to filter rows, run a script with `codescout py - <<'EOF' … EOF` and import `doc` with `from codescout import doc`. Use `codescout py --help` for setup. In Python, use the built-in help on `doc` to list methods.
- Bugs filed before 2026-11-22 are files in `docs/issues/`: `codescout call doc '{"action":"find","kind":"bug","filter":{"status":{"in":["open","taken","investigating","zombie"]}}}'` lists them and does not list the box
- When a codescout tool, verb or hook costs you calls, record the tool and what failed with `codescout box scratch add --kind friction --title "..." --text body -` (the next root view moves it; `codescout box frictions recent` lists your session's failed calls).
- Give a root-ledger entry (`codescout box add`; `codescout box runtime/runtime` reads the ledger) a topic: `codescout box add '{"title":"...","kind":"note","body":"...","fields":{"topics":["<topic>"]}}'`
