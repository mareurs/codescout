# LSP routing for linked worktrees: state at the end of the session of 2026-11-18

RESUME HERE. Everything below is on `experiments`, local, nothing pushed. Re-read `git log --oneline -15` first: peers move the tip every few minutes.

## Done
- **Routing** `64105b3e1` (patch-id `19fe4a32b189`): a file under a linked worktree of the project is served by a language server rooted at that worktree. `util::path_security::lsp_root_for` (and the pure `lsp_root_for_path`) pick the deepest listed worktree inside the project root, else the project root. Used by `get_lsp_client`, `search_files_restricted`, `list_overview` (one file, directory), `resolve_range_via_document_symbols`. Bug `e0e36385bef18e11`, fixed.
- **Sweep root** `746aeb8b0` (patch-id `88be6dd9687f`): `text_sweep_in_tree(display_root, walk_root, …)`; `rename`, `remove` and `AttemptEnv::scan` (references) walk `lsp_root_for(project, edited file)` and keep paths relative to the project. Bug `1e05f4a3bb804f98`, fixed.
- **Live checks** with the binary built 2026-11-18 14:00 (`target/release/codescout`): routing on two worktrees, `call_graph`, `edit_code` rename and replace, `references` (no false warning; names the worktree's file), `rename` (incomplete, only the worktree's file listed). Not live-checked: `remove`, glob overview.
- **Trackers**: `bug-fix-session-log` F-242 to F-245 and W-161, W-162; bugs `e0e36385bef18e11`, `1e05f4a3bb804f98` updated; new bug `47e51f455165c4ed` (open, see below).
- A peer (`codescout-d0`, A-014) had a red `result_caps` test on `experiments`; it fixed it in `8e4b0dac3` after notice 17.

## Open
1. **Cost of the per-worktree server, bug `47e51f455165c4ed`.** Measured once through codescout: first `references` on a new worktree 23.4 s; `rename` during the load 16.0 s; loaded calls 0.2 to 0.3 s. The server: 5.0 GB, 80% CPU; its child `cargo check --workspace --all-targets` compiles into a fresh `target/` in the worktree (1.2 GB after 96 s). **Experiment (a) done 2026-11-18 15:26 to 15:30** (`ra_probe.py` with `ARM=prod|nocheck|min REQ=refs DID_OPEN=1`, three fresh worktrees, two rounds in opposite order, loads 39 to 70): time to first `references` was 28.6 to 35.3 s for `nocheck` and `prod`, with no consistent gap; `min` was 17.3 s in round 1 and 32.2 s in round 2. Load noise is larger than any option effect, so check-on-save off is NOT a measured win for the first answer. `documentSymbol` answers in 0.2 s whatever the options (single-file request), so it is the wrong probe. Not measured: cost after the first answer, and the codescout path. Left: (b) time the parts of `rename`; (c) decide; repeat on a quiet machine, three runs per arm, sampling CPU and `target/` size for 5 minutes after the first answer. The three probe worktrees are removed.
2. **Not covered by the fixes**: the glob overview (a glob under `.worktrees` matches no file), `audit_doc_refs/resolver.rs:697` (repo root), the hint "Retry shortly" (false for a file no server knows), mutation-probe slots (`list_git_worktrees` skips them), `failed_start` keyed by language only, `list_overview.rs:271` (`timer.record` with the project root), `call_graph` answering `0 edges` with no notice while the server loads (seen once, not filed).
3. **Not pushed.** Push by refspec: `git push origin experiments:experiments`. Wait for the operator.
4. F-244: a `SendMessage(to: "uds:/run/user/1000/cc-socks/<pid>.sock")` route to Claude peers is listed by `scripts/peer-sessions.sh`; never tried.
5. After the last rebase the gate was not run again (the added commit changes one memory file). Say so if asked about the state.

## Scratchpad files (session-specific, may be gone)
`~/.cache/cc-tmp/claude-1000/-home-marius-work-claude-codescout/22ef6ed8-d5d2-4938-8111-544470afeb9a/scratchpad/`: `ra_probe.py`, `mcp_call.py` (BINARY PROJECT_DIR TOOL ARGS_JSON [CALLS] [PAUSE_S]: drives `codescout start` over stdio), `tx_times.py` (tool-call timings from a transcript). Worth moving to `scripts/` if the operator wants them kept.

## Traps met this session
- After `/mcp` the server loses the explicit activation; with linked worktrees a write is refused until `workspace(action="activate", path=<main>)` or `workspace=<main>` on the call.
- `scripts/worktree-remove.sh <path>` lists holders; `--stop` signals mux, rust-analyzer, cargo, rustc. It exits 6 when the worktree has modified or untracked files: restore them first (your own scratch only).
- `append_entry` on `bug-fix-session-log` needs `index_after_line` as one whole row, copied exactly (first match wins). The F anchor used: the `F-215` row; the W anchor: the `W-143` row.
- A grep for one method name is not a seam inventory (F-242). Read a whole function before editing it in two places (F-243).
- A pathspec commit takes the working-tree content of a file, including a peer's staged hunk. Check `git diff --cached` of the file first.
- A chained `git add && git commit` that outruns the tool's 30 s limit leaves staged rows with no session id, and the foreign-index guard then refuses your own commit (F-246). Run `add` and `commit` as separate calls, the commit with `timeout_secs=300`. If it happened: `git restore --staged` on your own named paths, then a fresh `git add`. Do not use `CODESCOUT_INDEX_ACK` for your own files.
