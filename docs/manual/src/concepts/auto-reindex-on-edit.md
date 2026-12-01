# Auto-Reindex on Edit

codescout keeps an existing index in step with the files you edit through its write tools. A search a few seconds after an edit returns the new text.

## What happens on a write

1. A write tool (`edit_file`, `edit_code`, `create_file`, `edit_markdown`) modifies a file. codescout adds the file to the in-memory dirty set of the project, and the tool returns at once.
2. The first write also starts one background timer for the project. Each later write restarts a 5-second wait.
3. When 5 seconds pass with no write, codescout runs the same sync as `index(action='build')`. That sync re-embeds only the files that changed.
4. The sync takes the dirty set when it starts. A file written while it runs stays dirty and starts a second run.

## When it does not run

- **The project has no index yet.** The timer starts only when `.codescout/index-state.json` exists. Run `index(action='build')` once for the first index.
- **`CODESCOUT_NO_AUTO_REINDEX` is set** to any value.
- **A sync fails**, for example when the embedder is down. The files stay dirty and the timer ends. The next write starts it again. `index(action='status')` shows the failure.
- **Another build holds the slot**, here or in another process. The timer waits up to 12 quiet periods, then ends. The files stay dirty.
- **A file changes outside the write tools.** An editor, `git pull` or a formatter run through `run_command` does not mark files dirty. `index(action='build')` picks those up. The routing plugin also starts a background index at `SessionStart` when the index is behind `HEAD`. See [Routing Plugin](routing-plugin.md).

## Between the edit and the sync

For the 5-second wait and the time of the sync, `semantic_search` still returns the old text of the edited file. The sync asks the user nothing. It never builds a first index.
