# Auto-Reindex on Edit

`semantic_search` does not re-embed files that you edit. Its results reflect the index as it was last built or synced.

## What happens on a write

When a write tool (`edit_file`, `edit_code`, `create_file`) modifies a file, codescout adds the file to an in-memory dirty set for the project. The write tool returns at once.

`semantic_search` never reads the dirty set. It queries the index as it stands. A search shortly after an edit can therefore return the old text of the edited file.

## How the index catches up

- `index(action='build')` re-embeds changed files and then clears the dirty set.
- The routing plugin starts a background index at `SessionStart` when the index is behind `HEAD`. See [Routing Plugin](routing-plugin.md).

## History

An earlier design drained the dirty set at the start of every `semantic_search` call and re-embedded the changed files first. Commit `97b8a6aca` removed that code when it dropped the legacy code-search path.
