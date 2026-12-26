3. Run these with `run_command`, one at a time, and any commit line a call prints (an entry commits itself once its box is committed). They need the `.gitignore` line of `gitignore_commit` committed, and say so without it. With a memories box already there, skip the first.
   - `codescout box new memory memories/core --title "Core repository memories"`
   - `codescout box memories/core add --title development-commands --text body -`, the memory on stdin; the same for `gotchas`
   - `codescout box`: makes the index and the root ledger
