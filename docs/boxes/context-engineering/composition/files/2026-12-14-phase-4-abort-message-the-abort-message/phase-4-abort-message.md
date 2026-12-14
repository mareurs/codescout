If the matrix still has MISSING after the retry budget is exhausted, abort:

```
Onboarding aborted at Phase 4 — coverage incomplete after retries:

  <project>   missing: [<topic>, <topic>]

Workspace synthesis and CLAUDE.md refresh skipped.
To run the whole flow again: memory(action="delete", topic="onboarding"),
then `codescout onboard`.
```

Skip Phase 5 and Phase 6 on abort.

