# Changelog

All notable changes to codescout are documented here.

## [Unreleased]

### Fixed — on Windows, a path from a language server is a path of the project

- **The defect.** A server names a file as `C:\…` and the project root is `\\?\C:\…`. So `symbols(name=…)` dropped every match that came from a server, and `symbol_at` showed the absolute path of a file of the project. The legibility scan kept `\` in its keys, so it found no friction for a file.
- **The fix.** The two spellings are compared as one, and the scan uses `/`. Type-checked for Windows on Linux, not run there.

### Fixed — `memory(action="reviewed")` finds a topic with a dot in its name

- **The defect.** The check that the topic exists read the name as written, not as the store writes it. So `v1.2`, kept as `v1.md`, was reported as not found, and under the older name `refresh_anchors` a `../notes` passed on a file outside the memories.
- **The fix.** The check uses the same file name as every other action.

### Fixed — a Qdrant server that never answers no longer blocks each call for the vectors of the documents for two minutes

- **The defect.** The first request of a call to the document vectors in Qdrant had no limit of its own. So a server that accepts the connection and stays silent blocked a reindex, which asks for the vector size and the stored ids before it writes, for the 120 s of the client at each step.
- **The fix.** The first request of each call, and the creation of the collection, end after 5 s with a message, as they already did for the memories, and the next call tries again. The requests after it (a write, a delete, a search, a page of the ids) still have the 120 s of the client, and so has each write after the first successful one of a process.

### Fixed — `run_command` sees a filter behind `env` or `LC_ALL=C`

- **The defect.** The last command of a pipe was read as the first word after the `|`. So `false | env head -1` and `false | LC_ALL=C grep x` were not captured: the answer had no `producer_exit_code` and no `unfiltered_output`, and the check on a trimmed pipe did not see them.
- **The fix.** Assignments and wrappers (`env`, `nice`, `timeout` and the others) are skipped, as they already were for the first command. A last filter behind one of them ends a slow producer when it ends, as in the shell (`… | timeout 2 grep x`), and so does the filter of `env tail -f log | head -1`; before, that one ran to `timeout_secs`. The Pi extension blocks `LC_ALL=C grep -r` and `env grep -r` too.

### Fixed — a count from a search that stopped at its cap says so

- **The defect.** `symbols(name=…)` stops once it holds enough matches, and printed the number it held as the total: `limit=2` said 55 matches where `limit=500` said 1378. A `tree` listing said `200 of 201` for any longer listing, and `grep` with `context_lines` gave a bare count per file.
- **The fix.** Such a count now reads `showing 2 of at least 55` and `55 matches (capped)`, and a count per file in the `grep` hint ends in `+`, as do the counts of the "name matches in …" note after a zero under a path. A project-wide `symbols` that ran out of its time budget says so with matches too, not only for a zero. The JSON has `overflow.total_is_lower_bound`, as `grep` already did.

### Added — `box promote` and `box scratch promote` take `--anchor`

- **The flags.** Both take a repeatable `--anchor TARGET`, and `--distinct-from KEY`, as `add` does. The anchors of the source go first, and a repeated one is written once.
- **An anchor of the source never stops a promotion.** One that the destination cannot take, or that a live entry holds, is left behind, and a note names it. When the kind takes no anchors, `box scratch promote` keeps them as lines in the body, with no note.
- **`--anchor=TARGET`.** `add`, `supersede` and `reaffirm` read this form too. Before, `add` ignored it with a note and filed the entry with no anchor, and the other two refused it.
- **The miss.** `promote` of an entry that another collection holds names that collection.

### Fixed — a common `codescout box` refusal names the call that works

- **The key.** `box <collection>/<entry> <verb>` names `box <collection> <verb> <entry>`. With no verb it shows the entry.
- **The flag.** A flag that `edit`, `close`, `now`, `reaffirm` or `supersede` does not have names the flags of the verb, `--text reason -`, or the JSON that sets a declared field.
- **The miss.** `no entry matches` in one collection adds `found in <collection>: <entry>` when another collection holds it. Such a miss reads every collection, about 0.3 s more here.
- **Outside git.** The refusal names `--project`.

### Added — `json_path` takes a forward slice

- **The form.** `read_file("@tool_xyz", json_path="$.rows[8:11]")` gives the elements 8 to 10, and `[a:]` and `[:b]` work too. An end past the array stops at its last element, as in jq and Python. A slice that holds no element is an error with the length of the array.
- **Why.** In a test of 240 first calls on overflow buffers with three models, all 5 refused calls had this form.

### Added — a cap on the `rust-analyzer` servers of the whole machine

- **The problem.** Each worktree and each project has its own server of 4 to 8 GB, and nothing limited their number across sessions. Five at once filled a 54 GiB laptop, and `earlyoom` stopped three compiles.
- **The cap.** One server for each 16 GiB of RAM, and at least two. Over the cap, the servers that were unused for longest end, never one that was used in the last 2 minutes. A session that used one gets a new server at its next call. The warm-up at session start is skipped at the cap.
- **The setting.** `CODESCOUT_LSP_MAX_RUST_SERVERS=<n>` replaces the cap, and `0` turns it off.
- **Known limits.** Linux only without the setting. The count passes the cap while more servers are in use. A server that an older codescout started counts, but does not end itself for the cap.

### Fixed — on Windows, a checkout in a non-ASCII folder has its writers on record

- **The defect.** The bundled Python scripts that say which session wrote a file decoded the output of git, and some files, with the code page of Windows. For a checkout in a folder such as `ché`, `file-provenance.py` looked for `chÃ©` and could not resolve the workspace. They also printed non-ASCII paths in that code page, and codescout reads UTF-8.
- **The fix.** Each read names UTF-8, and `file-provenance.py`, `attribute-red.py` and `fmt_paths.py` read and print it. Where the locale is UTF-8 nothing changes. Tested on Linux with the code page simulated, not on Windows.

### Fixed — the `filter` of `doc` keeps the MongoDB rules it names

- **The defects.** `and`, `or` or `not` beside a field dropped one of the two in silence. `eq` on `tags` or `owners` compared the whole list, so it found nothing. Two fields in one object, a plain value and `{}` were refused.
- **The fix.** Several fields in one object mean `and`, `{field: value}` means `eq`, `{}` matches everything, and `eq` on a list matches an item of it. The same holds for `entry_filter`. The refusal of an unknown field names `codescout box <key> list --<field> V`, which reads the fields of box entries.

### Fixed — `codescout doc event list` no longer aborts on a long payload with non-ASCII text

- **The defect.** The table cuts a payload over 80 bytes at byte 79. When that byte was inside a character such as `—` or `ă`, the command aborted.
- **The fix.** The cut moves back to the start of that character.

### Fixed — a shared language server no longer freezes for every session

- **The defect.** The process that shares one language server (the mux) could stop for good: when a client sent a large document while the server was busy, or when one client stopped reading. Then no session got an answer, and the idle timeout and `SIGTERM` did nothing.
- **The fix.** The mux goes on reading while it writes to the server, and it hangs up on a client that takes no message for 10 seconds. That client connects again at its next call.

### Fixed — `codescout start` runs on a system without CA certificates

- **The defect.** With `[embeddings].url` set, the server aborted before its first answer when the system had no CA certificates (a minimal container, a sandbox without `/etc/ssl`), also for an `http://` url.
- **The fix.** The server starts and reaches an `http://` embedder. An `https://` request fails when it is sent, and one warning in the log says why. Certificates are still always verified.
- **Also.** `start -p <dir>` now writes `crash.log` and the debug logs under that project, as `--project <dir>` did; before, they went to the current directory.

### Fixed — `search_by_description` misses no chunk on Qdrant

- **The defect.** The approximate vector search could not reach some chunks that pass the filter. One project of 11 got no document at all, with no sign of it; in the others about one query in four missed one of its true first ten.
- **The fix.** The dense search is exact, and the collection gets a payload index on `language`, which keeps the exact search about as fast as the approximate one was.
- **After the update.** The next `codescout index` that writes adds the index to an existing collection. Until then a search in a large project takes longer (about 70 ms more for each of the two groups at 153k chunks).
- **Known limits.** Measured on a dense-only stack. The sparse leg does not change.

### Added — `search_by_description` names the files that rank after the page

- **`more_files`.** After the results, the answer lists up to 10 files of the next places as `path:start-end`, code first, with no text. The search had already fetched them, so the page and the time of a call do not change.
- **When it is absent.** No further file matched, or the list would push the answer past the inline limit, where the agent gets a summary in place of the text of the results.
- **Measured.** On 131 queries that agents typed (dense-only stack), the answer names an expected file for 103 instead of 95, and no query lost one. The list adds about 630 bytes where it is present, 953 at most.
- **Known limits.** Whether an agent opens a file that it sees only as a path is not measured. The hybrid stack is not measured.

### Changed — `search_by_description` shows each file once first, and tests after the code

- **The order.** Inside the code group and the document group, a second chunk of a file comes after the first chunk of each file, and a test file comes after the other files. A query that holds the word `test`, `tests` or `testing` keeps tests at their rank. No result is dropped.
- **Measured.** On 108 queries that agents typed, whose answer is in code, an expected file is in the first five results for 88 instead of 73, and no query lost its file. On gold set v1: 14 of 18 instead of 12.
- **Known limits.** The expected files of the 108 queries are never tests, so that figure favours the rule on tests. Paging with `offset` can still repeat or lose a hit at a page border.
- **Removed.** `apply_file_diversity_cap`, which nothing called.

### Fixed — `run_command` no longer acts on the main checkout from a half-made worktree

- **The refusal.** A command whose `cwd`, or whose opening `cd`, is a folder below `.worktrees/` or `.claude/worktrees/` with no working `.git` link is refused. Before, `cargo test` there built the main checkout with no sign of it. `acknowledge_risk: true` runs the command as it is.
- **The cause.** A `git worktree add` cut by its timeout deletes the folder it was filling. It gets up to 60 s for that instead of 2 s before `SIGKILL`, and its timeout hint says what can be left.
- **Known limits.** Only an opening `cd` to a literal path is followed. Interactive mode and the file tools do not check the folder.

### Added — box entries follow their branch across layout moves: `box target`, `box relayout`, `box merge-entry` and a drift guard

- **`codescout box target [--json]`** names the branch finished work merges into: the `target` of table `[branch]` in `.codescout/box/roles.toml`, else the branch `refs/remotes/origin/HEAD` names (the local branch of that name when it exists, else `origin/<name>`), else none. `--json` answers `{"target", "source"}`, the source being `override`, `origin/HEAD` or null. With no target branch, the `box mv` limit, the guard and its notes are off.
- **`box mv --apply` records each move.** It appends one record (id, from, to, date) to `docs/boxes/moves.toml`, in move order; records are never rewritten. It runs only from the tip of the target branch: each commit beyond the tip must be a box commit (paths under `docs/boxes/` or `.codescout/`, and `.md` files elsewhere when it changes `docs/boxes/moves.toml`).
- **`codescout box relayout [--to <ref>] [--apply] [--json]`** replays on a branch the moves `<ref>` recorded (default: the target branch), with the plan of `box mv`, so the branch merges into `<ref>` with no layout conflict. `<ref>` is read at the one commit it names when the run starts, printed in the first line (`relayout to <ref> at <id>`) and in `--json` (`at`). A record the branch's own map holds is skipped; a chain of moves replays in one run; a file of a moved collection the branch did not change takes `<ref>`'s version, or is left out when `<ref>` removed it; citations are rewritten only in the files the branch changed and in the moved collections. A dry run (the default) writes nothing; `--apply` writes `<ref>`'s map byte for byte, commits nothing and prints the commit line. Refused: a map at `<ref>` that does not parse, and (`--apply`) a path it writes that holds uncommitted changes. An apply that stops keeps what it wrote (each write goes through a temporary file and a rename) and prints the reason with the commit `<ref>` was read at, each place a second run does not settle with the command that does (`not settled <place>: <command>`, or `, after the re-run, before its commit` for a file a move left still has to carry), and the commit line; `--json` gives `not_settled`, `after_the_rerun` and `commit`.
- **`codescout box merge-entry <base> <ours> <theirs> [<path>]`** is a git merge driver for box entries. Set it up with the line `docs/boxes/**/*.md merge=box-entry` in `.gitattributes`, and once per clone `git config merge.box-entry.driver "codescout box merge-entry %O %A %B %P"`. `log` is the union of both sides; `status`, `status_since` and `closed` come from the side that changed the status last, and of two changes to one status from the earlier, unless the entry was opened again between them (a conflict when both changed it on one date, or when one side set it with no log line and the other changed it too); any other key is merged three-way; a body both sides only appended to keeps both texts, `<ours>` first, with one `## Closed` section last. It exits 0 (clean), 1 (conflict, markers written; the markers of a key stand in the frontmatter) or 129 (failed: `<ours>` is unchanged and git stops the merge, with one line on stderr).
- **The drift guard.** A box commit on a spent branch (at least one of its commits outside `docs/boxes` landed on the target as another commit, by zero-context patch ID, and none of the rest is work the target lacks) is refused, and the refusal prints the commands that take the write to the target branch. A box write off the target branch prints a note that the entry travels with this branch; a branch whose layout is behind the target's map prints `box: this branch's layout is N move(s) behind <target>; run codescout box relayout`. A detached `HEAD` gets neither. When git cannot tell whether a branch is spent, the commit goes on with a note; an unknown target refuses.
- **Known limits.**
  - A commit that landed on the target and that the target later reverted still counts as landed, so the guard can refuse a branch that is not spent.
  - A squash of several commits into one on the target does not match them, so the branch reads as not spent.
  - A branch rebased after its commits landed reads as copies of the target (their twins there are older), so it is not spent.
  - A one-line change matches the same line added at another place of the file.
  - The merge must follow the relayout: a commit `<ref>` adds after the relayout can conflict again. A `<ref>` that renamed an untouched entry after its collection moved reads as having removed it, so relayout leaves it out and the merge reports a rename/delete.
  - A dry run of relayout leaves the rewrites of a chained move out of its counts (`chained: true`).
  - Where the driver is not set up in a clone, git merges an entry with its own text merge.
  - Two side changes of one date can merge differently by direction, because the target's lines of one date come first.

### Added — `codescout box changes` shows which box entries changed since the session last asked

- **The verb.** `codescout box changes [--since YYYY-MM-DD] [--json]` lists the entries added (`+`), edited (`~`), moved to another status (`>`) or removed (`-`) since the session last ran it: key, kind, status and title, never a body. A new collection is one line with its entry count. Edited means the title, a field, a tag or the body changed. The answer holds about 4,000 bytes: a large collection shows its counts and the command that lists it, and the collections that do not fit wait for the next call. The first box call of a session takes the baseline (a scratch call takes none); only `changes` moves it. `--since` needs no session and stores nothing. `changes` is a reserved root key beside `flush` and `mv`, and not a core verb.
- **Known limit.** A subagent shares the session id of its parent, so a subagent's `changes` moves the parent's baseline.

### Added — `codescout box scratch` takes `plan`, `friction` and `residual`; the root view promotes a dead session's frictions and residuals

- **Kinds.** A scratch box takes `plan` beside `note`, `todo`, `question` and `ruling`, and `friction` and `residual`. A scratch box that already exists keeps its four kinds until its session ends.
- **Default targets.** `scratch promote <entry>` with no `--to` files a `friction` in `frictions` and a `residual` in `residuals`: a role of `.codescout/box/roles.toml`, or a collection of that bare name. `--to` also takes a role. Where the repository has no such target, `scratch add --kind friction|residual` says so in one line, and `promote` names the `--to` form and the role file.
- **The bare root view promotes.** `codescout box` files the open `friction` and `residual` entries of the scratch boxes of sessions that are gone, one hour after the box's last write. It runs only in the main checkout, only where a target exists and only for boxes this checkout made (the box records its git common directory), within 1500 ms, and it files nothing twice. A live session keeps its entries: Claude Code by its registry, and on Linux an Antigravity CLI or Codex session by the lock its process holds open. Each box gets one line that counts each cause of the entries left open; a missing target and a refusal of the target get one line each that says what to do.
- **Known limit.** A scratch box made by an earlier binary has no checkout record: it is not promoted and expires as before.
- **Release order.** Install the binary before the `codescout-companion` plugin that tells sessions about these kinds.
- **The sweep ignores `plan`.** The root view does not count or list an open `plan` entry of another session's scratch box: a box with a plan and another open entry shows the count without the plan, and a box with only open plans gets no line. Expiry names a plan in `expired.log` only beside another open entry. A box with only open plans stays 14 days after its last change, like any other box with entries, then goes with no line and no log: a session resumed the next day finds its plan. Install this binary before the `codescout-companion` plugin whose start text asks for a plan at every task.
- **`scratch add --body <text or ->` is read as `--text <text or ->`**, with a note. It was ignored, and the entry was filed with no text.

### Removed — the migration source (breaking)

- `codescout cutover`, `codescout derive-shadow` and `doctor fix=export_augmentations` are gone. `doctor` with a `fix` argument (or `--fix`) refuses in one line and writes nothing. `trackers apply` no longer reads an old catalog; it accepts and ignores `--no-old-catalog` and `--old-root`.

### Removed — the old-catalog read arms (breaking)

No read verb reads the old catalog now. A read on a checkout that has not committed `/.codescout/derived.db*` in `.gitignore` is refused in one line that names the line to commit; a read with no current project is refused in one line; neither falls back. `doctor` with no current project refuses in one line too, and its old-catalog scan is gone: an umbrella member whose index is pending, failed or unreadable is named in `summary.served` with its state, gets no row check, and is read by nothing. A member that has not opted in is skipped and named in `hints.not_opted_in`. `librarian(link_scan)` has no `limit` parameter: a call that passes one reports it in `ignored_params`. The `find` hints are `more_in_scope`, `more_in_repo`, `widen_to_umbrella` and `hidden_archived`; `more_in_umbrella`, `more_in_workspace` and the `scope="all"` expand are not emitted. A hex id that names a row outside the checkout still refuses with the same three texts (`id`, `src_id`, `dst_id`); the write and cite doors now recognise that refusal by a typed kind, not by its text.

### Removed — the refresh workflow (breaking)

`doc(action="gather")`, `doc(action="list_stale")`, `doc(action="update", commit_refresh=true)`, `codescout doc refresh gather|list-stale` and `codescout doc update --commit-refresh` are gone, with the goal-tracker aggregation kernel and the `gather_from` sources. A tool call that names one is refused in one line (`gather` and `list_stale` point to `doc(action="get")` for a document's state and `doc(action="find")` for lists; `commit_refresh` says nothing was run and to resend without it); the CLI forms get clap's standard "unexpected argument" error. The rows of `shape_census.txt`, the cap probe and the probe scripts that named them are gone too.

The live header of `librarian(context)` for an augmented document reads `<!-- [LIVE]: <title> -->` and no longer prints a refresh time or count; `doc(get)`'s `augmentation` block no longer holds `params`, `last_refreshed_at`, `refresh_count` or `refreshed_at_commit`, and `provenance.refreshed_at_commit` comes only from the newest `reviewed` event, and `provenance` omits `refreshed_at_commit` and `commits_behind_head` for a document with none. `doctor` no longer runs `snapshot_drift`, `ledger_defines_nothing`, `entry_without_definition`, `params_behind_body`, `params_status_drift` or `rendered_region_drift`, and its `by_check` has no key for them. `librarian(legibility_scan)` ranks candidates only: `write=true` is refused. `doc(get, entry_filter=...)` reads the entry table of a collection readme and refuses a document that has none. The `goal` archetype of `librarian(tracker_design)` is gone. `render_template` is gone too: `doc(augment)` and `doc(create, augment=...)` refuse it as an unknown field, `codescout doc augment --render-template` does not exist, `doc(get)`'s `augmentation` block has no `render_template` key, the `[LIVE]` block of `librarian(context)` renders no template, and the derived index has no such column (a version-3 index is rebuilt on open); a sidecar that carries a `render_template:` key still parses, and the key is dropped on the next write.

### Fixed — a constitution can be created again: `constitution-check` reads a box collection

`codescout constitution-check` read the rules from the augmentation params of a tracker, which `doc create` and `doc update` refuse to write, so no constitution could be made. It now reads the `constitution` collection of a box: one entry is one rule (title, body, optional list field `paths`, status `active` or `superseded`). `codescout box new constitution` makes the collection from a new built-in template. The JSON the hooks read is unchanged. A constitution that still lives in tracker params is no longer read: move its rules into the box.

### Fixed — `librarian(tracker_design)` no longer advertises `entry_collection`

The archetypes `failure_table`, `audit_issues`, `task_list` and `constitution` gave an `entry_collection` that `create`, `update` and `append_entry` refuse. The field is gone from every archetype, and a test keeps it out. Entries that repeat belong in a box: `codescout box new <template>`.

### Changed — `semantic_search` answers in a worktree that has no delta index

- **One call, results.** In a linked worktree without a delta index, `semantic_search` searches the main checkout's index and leaves out the files the worktree changed and the files main changed since its index commit. The response always carries `approximate_note` with the number of files left out. Run `index(action="build")` in the worktree to search them too. The call stays read-only. When main holds no chunks, git cannot list the changed files, or more than 500 changed, the call returns zero results and the no-index `hint`, as before.

### Changed — a box is a folder of collections; the old layout needs `codescout box migrate` (breaking)

- **Layout.** A box is `docs/boxes/<box>/`, and each collection of it is `docs/boxes/<box>/<collection>/` with its own readme, schema, statuses and verbs. A collection is addressed `<box>/<collection>`; the bare name (`codescout box recon`) works wherever one box holds it. Verbs and state move to `.codescout/box/{scripts,state}/<box>/<collection>/`. The old `docs/trackers/{ledgers,streams,temp}/<key>/` folders are gone.
- **Lifetime is a property, not a folder.** A collection readme says `lifetime: ledger` or `lifetime: stream`; `ended:` and an entry's `archived:` are properties too. No folder encodes a state.
- **Old layout is refused.** Every box command in a repository that still has the old folders stops with `NOT DONE — the boxes use the old layout`, and names `codescout box migrate`.
- **`codescout box migrate [--mapping <file>] [--apply]`.** The dry run lists every step and writes nothing. `--apply` moves the folders, verbs and state, adds `lifetime:` and `archived:`, writes the box readmes, and rewrites old paths and `[[keys]]` in every tracked text file. It commits nothing and prints the commit line. Without a mapping each collection becomes a box of one; a mapping `{"boxes": {"<box>": ["<collection>", ...]}, "skip": [...]}` groups them. Collection keys are repository-wide, so a grouped collection can get a new key (`recon` in box `runtime` is `runtime-recon`); the rewrite repoints `[[key]]` citations.
- **Machine-readable.** Each collection in `codescout box --json` carries `box`, `address`, `dir` and `hot_cap`; `codescout box <address> --json` carries `box`, `address` and `dir`. A hook or skill finds a box through them and never builds a tracker path.
- **What migrate does not do.** It reads only the old layout, so it cannot regroup collections that are already migrated: move them with `git mv` and repoint the citations. A moved document gets a new artifact id; a repository on the derived index cites it by `[[key]]` after a move.

### Changed — the helper scripts that the binary embeds live in `bundled/`

- **18 files moved from `scripts/` to `bundled/`** (`fmt-mine.sh`, `file-provenance.py`, `native_provenance*.py`, `observation_store.py` and the other helpers that `include_str!` embeds). The packaged crate excluded `scripts/`, so it did not compile. `bundled/` ships in the package.
- **The trusted formatter command is now `bash bundled/fmt-mine.sh` or `./bundled/fmt-mine.sh`.** A binary built before this change trusts only `./scripts/fmt-mine.sh` and fails closed on the new path, so run `./scripts/rb.sh` and then `/mcp`. Hook text that names `scripts/fmt-mine.sh` is stale until the companion plugin has a release.
- **`tests/packaged_includes.rs` now reads the `concat!(env!("CARGO_MANIFEST_DIR"), …)` form** and fails when a `.py` or `.sh` embed target is not under `bundled/`, or when a `bundled/` file is not embedded.

### Changed — an edit of a field leaves a line in the entry's `log`

`doc(update)` and the box verbs `edit --fields` and `edit --title` append `<date> edited:<field> <actor>` for each of `title`, `valid`, `revisit_by` and each declared field that ends with another value (a deleted field counts); a value set to what it was, and `tags`, append none. The line names the field, not the value. A binary built before this change cannot read the line and refuses the whole entry (`log item N does not read as a log item`), so update every binary that reads a repository before an entry is edited with this one. `timeline` shows the line as `edited <field>` (`"kind": "edited"`, `"field"` in `--json`).

### Changed — the built-in classifier no longer maps `docs/adrs/*.md` to `adr`

- **The default rule `**/docs/adrs/*.md` → kind `adr` is removed**, from the compiled-in defaults
  and from the rules `import_codescout` writes (8 rules, not 9). This repository keeps its
  decisions in the `adr` box and no longer has the directory. A project that still keeps ADRs
  under `docs/adrs/` gets them as `unknown` until it adds the rule to its own
  `.codescout/librarian.toml` or gives each file `kind: adr` in its frontmatter. The kind `adr`
  itself stays valid.

### Changed — `local-embed` is opt-in again

- **`local-embed` leaves the default Cargo features.** It joined `default` on 2026-09-17 and
  leaves it now. A plain `cargo build` / `cargo install` no longer links ONNX Runtime and the
  fastembed stack. A stripped release binary measured 40.3 MiB without `local-embed` and
  61.9 MiB with it (2026-11-08): 21.6 MiB, or 53%, larger. `ort` also publishes no prebuilt
  for `x86_64-pc-windows-gnu`. To get the
  in-process backend, build with `--features local-embed` (or `local-embed-dynamic` where the
  ONNX build script is blocked; the two are mutually exclusive).
- **What this costs, stated plainly.** The built-in default model is still
  `local:AllMiniLML6V2Q`. A default build in a project with no `[embeddings]` config and no
  `CODESCOUT_EMBEDDER_URL` fails at index time. The error names both ways out: set
  `[embeddings].url` to an OpenAI-compatible endpoint, or rebuild with `--features
  local-embed`. This is the failure the 2026-09-17 change removed; it comes back on purpose,
  with an actionable hint.
- **`cargo rb` is lean again** (it passes no `--no-default-features`, so it follows
  `default`). The live MCP binary cannot resolve a `local:` model unless you add the feature.
- **Guards.** `the_default_feature_set_can_construct_the_default_embedding_model` is replaced
  by `the_onnx_backends_are_opt_in_not_default` (tests/feature_lanes.rs), which keeps both ONNX
  backends out of `default`, and `a_default_build_fails_on_the_default_model_with_both_remedies`
  (src/retrieval/client.rs), which pins the failure's hint. The CI lane guard now reads matrix
  `flags:` entries and ignores YAML comments; before, a comment was what vouched for the
  `local-embed` test lane.
- `docs/adrs/2026-11-08-local-embed-is-opt-in.md` has the full account and the alternative
  that was rejected.

### Changed — `fmt-mine` is no longer refused by a process that keeps an inherited lease

- **Only a formatter with a native proof takes the provenance leases exclusively.** Before,
  every foreground `bash bundled/fmt-mine.sh` / `./bundled/fmt-mine.sh` call did, from the
  command text alone. Any process that had inherited a lease and outlived its call (a dev
  server, a detached script, an `adb` server, the rust-analyzer mux) then refused it, often
  for hours, on every checkout of the account. A 160-minute census found such a holder in
  33 of 33 samples. Now the exclusive leases are taken only for a foreground `fmt-mine` call
  from `codex-mcp-client` with `fence_capability`, the one case that can use a native
  checkpoint. Every other formatter call shares the leases like any other command.
- **What this gives up.** A formatter without a native proof may now run while another
  session writes. The approved design states no such guarantee for those clients, but that
  does not show that nothing relies on it. A native formatter still holds both leases
  exclusively, and the unverified-shell marker and the certificate checks are unchanged.
- **Guards.** `a_formatter_without_a_native_proof_shares_the_leases` and
  `only_the_codex_client_with_the_fence_capability_takes_the_leases_exclusively`
  (src/tools/provenance_fence_context_tests.rs). Commit `1ccf33e7b`, bug `91b5ffce06ede31a`.

### Changed — a refused provenance lock names its holders (Linux)

- **"…refused dispatch: lock acquisition failed because the operation would block" now says who
  holds the lock.** The message appends the processes that have the lock file open (an inherited
  descriptor counts) and the owners the kernel records, each marked "not running" when the
  process is gone. Before, a peer that was mid-call and a lock kept for hours by a daemon read
  the same. The text before the new part is unchanged, and nothing else about the lock changed:
  a process started inside a fenced call, such as the shared rust-analyzer mux, can still keep
  the lock after the call ends. That still holds; since the change above, such a holder no
  longer refuses a formatter that has no native proof (bug `91b5ffce06ede31a`).

### Fixed — `doc` refuses `dry_run=true`

- **`doc(action="update", dry_run=true, …)` used to perform the write.** `dry_run` is a parameter
  of `librarian(action="merge_worktree")`, not of `doc`; `doc` dropped it without a word, so a
  caller who expected a preview got an applied edit. `doc` now refuses `dry_run=true` for every
  action, before anything runs, and the refusal says what to do instead (`delete`, `graft` and
  `rekey_prefix` already preview until `force=true`; read the target with `doc(action="get")` to
  preview an `update`). `dry_run=false` is not refused. Other undeclared top-level keys are still
  dropped: that is deliberate, because `doc` passes one argument blob to every action.

### Fixed — `semantic_search` searches a library again

- **`semantic_search(scope="lib:<name>")` now searches the library.** It had returned "library
  scope is not yet supported by the Qdrant retrieval stack" since the retrieval stack replaced
  the legacy index, while the manual said it worked. `index(scope="lib:<name>")` stores a
  library under the project id `lib:<name>` in `code_chunks`, and the search now targets that id.
  An unregistered library, or a registered one that is not indexed yet, is refused with the call
  to run next, not returned as an empty page. Tracker row L-12 is closed.
- **Removed:** `RetrievalClient::search_libraries`. It queried a `library_chunks` collection
  that nothing writes to, so wiring it in as planned would have returned nothing.
- **Also removed:** twelve functions and types with no use anywhere in the tree, found by the
  dead-code audit of 2026-11-09 (the commit message lists them), and
  `RetrievalClient::search_memories`. Nothing called it, and under the default sqlite store it
  would have searched the code index, not the memories (that store ignores the collection name).
  Memory recall uses `SemanticMemoryStore`. `LspClient::did_close` was examined and kept.

### Fixed — `grep` bounds the size of a file it reads

- **`grep` no longer reads a text file of any size whole.** A file over 64 MiB is not searched.
  It is counted in a new `skipped_large` field, and the rendered result says "N file(s) over
  64 MiB were not searched; a missing match proves nothing about them", also over a zero. Before,
  one huge log was read in full into memory, and the wall-clock budget (checked once per file)
  could not stop that read. A large binary still counts as `skipped_binary`, because the 8 KiB
  sniff runs first. The 64 MiB value is a judgment, not a measurement. To search a larger file,
  run `rg` on it through `run_command`.

### Changed — tool surface collapse (26 → 21 tools)

- **`artifact` is now `doc`.** `artifact_event`, `artifact_augment` and `artifact_refresh`
  are `doc` actions: `event_create` / `event_list` (the event fields gathered under one
  `event` object), `augment` (reusing the `augment` object `create` already took, plus a
  top-level `merge`), and `gather` / `list_stale`. `state_at` takes `id` like every other
  action.
- **`read_markdown` and `edit_markdown` are gone.** `read_file` returns the heading map for
  a `.md` path and takes `heading`/`headings`; `edit_file` takes the heading grammar
  (`heading` + `action`, heading-addressed `edits[]`) and `frontmatter`. A batch may not mix
  the heading grammar with `old_string`/`new_string` items — the call is refused rather than
  half-applied, because their atomicity and shrink-guard semantics differ.
- **Iron Laws 4 and 5 survive, with new subjects.** They are no longer "use this other tool";
  they are "use the heading-addressed parameters". `read_file(path.md, force=true)` still
  returns raw lines and bypasses the heading map, so the rule still has content.
- **Two behaviour changes worth naming, not just relocations.** `offset`/`limit` now work on
  markdown reads (they were silently dropped by `read_markdown`), and a plain
  `old_string`/`new_string` edit on a `.md` path now succeeds where `edit_file` used to
  refuse it. Librarian-managed artifacts are still refused on every branch.
- **No aliases.** The six retired names return the MCP unknown-tool error; there is no
  compatibility shim. CLI: `codescout doc …`.
- `Tool::description_cap()` replaces the librarian-family name-prefix exemption.

### Added

- **Statement validity — a `**Valid:**` decay class on tracker entries, and four `doctor`
  checks that rank what has gone stale by how much rests on it.** A tracker entry may declare
  one of three classes — `invariant`, `dated YYYY-MM-DD`, or `conditional — <event>` — plus a
  `**Rests on:**` line naming the durable route back to its proof. `librarian(action="doctor")`
  gains `entry_conditional_past_due`, `entry_dated_stale`,
  `entry_cited_from_outside_but_undeclared` and `validity_unparseable`; all four are read-only
  (no `fix=`) and report a worklist, never a verdict. Malformed declarations are refused rather
  than accepted: a bare `conditional` naming no event, an unknown class (`conditionally
  speaking` fails on a word boundary, not a prefix), and a calendar-invalid date —
  `dated 2026-02-30` is rejected by a real calendar parse, not only by a shape regex.

  The first three checks are gated on citation exposure — how many *other* files cite the
  entry — because an unranked list of every dated entry past a horizon is thousands of rows and
  will be ignored, which is the same outcome as not shipping the check. **Exposure stays
  cross-repo while the reported worklist is scoped to the active project**, so an entry that is
  load-bearing precisely because another repo depends on it keeps its true exposure, and a
  developer is still not handed another project's work. Scoped-out rows are counted in
  `catalog_health.entry_validity_scoped_by_project` and named in the report hint rather than
  silently dropped. `doc(action="append_entry")` stamps `**Valid:** dated <today>` into
  the section it writes unless the caller passes a class, in the same transaction as the
  entry-id high-water mark. Docs: `docs/manual/src/concepts/statement-validity.md`.

- **`librarian(action="doctor")` gains an `abs_path_outside_managed_roots` check.** Reports
  catalog rows whose `abs_path` falls under no configured root — the drift class behind the
  Windows `containing_root` failure below. Rows outside the active project's roots are
  EXPECTED on a catalog spanning several workspaces, so the emitted list is capped at a
  10-row sample with the elision announced in the hint rather than applied silently.
  `summary.total` and `summary.by_check` both count every violation and partition each
  other; `summary.shown` carries the post-cap emitted count.

- **`CODESCOUT_RERANK` — the cross-encoder reranker is now opt-in and OFF by default.**
  Measured on the AMD profile (bge-reranker-v2-m3 Q4_K_M over llama-server) with sparse
  fusion on and a freshly rebuilt index, two arms differing in exactly one dimension:
  reranking scored 23/75 at a 1559 ms warm median against 26/75 at 990 ms without it —
  about 569 ms per query for a result that did not improve. Set `CODESCOUT_RERANK=1` to
  restore the previous behaviour. The cost is serving-runtime specific (the same weights
  over TEI measure ~80 ms), so this is a knob rather than a removal; measure on your own
  stack with `scripts/run-tc-benchmark.py`. Details:
  `docs/issues/archive/2026-07-28-reranker-costs-42x-latency-and-lowers-score.md`.

- **Opt-in idle shutdown for the stdio server** (`CODESCOUT_IDLE_SHUTDOWN_SECS`).
  Exits after the given number of seconds with no tool call. Closes the accumulation in
  `docs/issues/archive/2026-07-28-mcp-servers-outlive-their-clients.md`, where a client that is
  abandoned but never exited holds stdin open and stays alive — so neither EOF nor a signal
  ever arrives, and one server per stale session piles up (18 measured, oldest 93.5 h,
  ~1 GiB RSS aggregate). Time since the last tool call is the only observable separating an
  abandoned session from a quiet one; `list_tools`, resource reads and pings deliberately do
  not count, or a client polling capabilities would pin the server open. **Disabled unless
  set, with no default** — how long a server may sit idle is a property of the operator's
  workflow, and exiting on a merely-quiet client costs a `/mcp` reconnect. The LSP mux's
  180 s is not a precedent: a mux is re-dialled transparently on the next navigation call,
  whereas an MCP server exiting is user-visible.
- **Worktree sessions now overlay the artifact catalog instead of forking it.**
  A session running from a linked git worktree reads the main checkout's
  artifacts live until it writes one. The first mutating call (`append_entry`,
  `update`, `artifact_event`, `artifact_augment`, `link`) forks that artifact —
  seeding a shadow row at the worktree path, a `worktree_fork` event carrying
  the fork-time base, and a `worktree_of` lineage link. `find`/`get` dedup
  shadow against main, annotating the winner `"overlay": true`. Fold a session
  back with `librarian(action="merge_worktree", root=…, dry_run=true)`, which
  applies each shadow's *delta* against its fork-time base rather than
  overwriting the main row; `abandon=true` drops the shadows instead.
  `delete`/`move` against a main-root artifact from a worktree session are
  refused — act from the main checkout. `doctor`'s `worktree_scoped_row` check
  and `fix=reseat_worktree` are now the legacy fallback, for rows with no
  active registration.
- **Catalog garbage collection with a grace period (schema v10).** A row whose
  file has vanished is stamped `missing_since` rather than dropped, hidden from
  `find` once past the grace window (listing and search only — `get` and
  `doctor` still see it), and reconciled back to visible if the file returns.
  `doctor` reports a `catalog_health` block (`hidden_rows`, `move_candidates`,
  `move_candidates_detail`), where move candidates are detected by commit-hash
  overlap between a dead row and a live one — i.e. the file was moved, not
  deleted. Reconciliation also runs throttled and best-effort on ordinary
  librarian calls, so a stale catalog heals without a manual pass.
- **`doctor` gained three repair modes.** `fix="prune_missing"` batch-drops rows
  under a dead root, `fix="rehome"` rewrites a moved root's ids while preserving
  every child row (events, observations, links, augmentation) via a deferred-FK
  id-rewrite, and `fix="reseat_worktree"` re-points worktree-scoped rows. All
  three are dry-run by default and require `confirm=true` to write.
- **`doc(action="append_entry")` — atomic entry allocation for monotonic-ID
  trackers.** Assigns the next `<id_prefix>-<n>` from the live maximum across
  both the augmentation's `entry_collection` rows *and* the ids the markdown
  body already claims, so a body that ran ahead of params cannot reissue an id
  (the response carries a `warning` when params lags). Replaces the
  read-then-write dance for F-N / W-N / T-N logs.
- **Entry-grain citations (`entry_cite`, schema v9).** Artifacts gained a lazy,
  deduped, immutable `slug`, and entries can cite other entries: pass `cites`
  to `append_entry` with 16-hex artifact ids, `<slug>:<local>` entry ids, or
  unique rel_paths, and the edges are created atomically — an unresolvable or
  ambiguous ref aborts the whole call rather than guessing. `doc(action=
  "get", include_links=true)` surfaces them. Not supported from a worktree
  checkout.
- **`librarian(action="link_scan")` — derive citation edges from prose.** Parses
  artifact bodies, resolves citation tokens against their defining headings, and
  materializes or prunes scanner-owned `rel="cites"` edges. Ambiguous tokens are
  reported, never guessed. `write=false` (the default) reports; `write=true`
  applies. Idempotent, and the repair path after moves or reindex — the catalog's
  abs_path pre-clean cascade-drops a moved artifact's links, and a re-scan heals
  them. First live run on this repo: 755 artifacts, 430 edges from zero.
- **`doc(action="graft")` — merge one artifact into another.** Re-points the
  source's events, observations and links onto the destination, merges
  augmentation params with collision renumbering, flags near-duplicate entries
  for review, and deletes the source last.
- **Constitution trackers and `codescout constitution-check`.** A new tracker
  archetype holds project rules with optional path scoping. The CLI subcommand
  is a read-only, fast query for hook consumption: with `--path` it returns the
  rules matching that path (for a `PreToolUse` hook), without it the global
  path-less rules (for `UserPromptSubmit`). Always exits 0 and prints `[]` on
  any internal error, so a hook can never block on it.
- **`edit_markdown` now explains why an edit missed.** A failed `old_string`
  match returns a tiered diagnostic instead of a bare miss: nearest-match
  similarity scoring, whitespace and invisible-character classification rendered
  visibly, and detection of whether the target line sits inside a fenced code
  block. The hint adapts to which tier fired, and survives into `body_edits` on
  augmented artifacts. Batch edits also gained overlap detection and an
  end-to-start apply engine, so a multi-section batch cannot corrupt its own
  later offsets.
- **Opt-in startup dotenv, so the MCP launcher needs no env injection.** At
  startup codescout loads `$CODESCOUT_ENV_FILE`, or else
  `<global_config_dir>/.env` (e.g. `~/.config/codescout/.env`). A variable
  already present in the process environment always wins over the file. A
  missing default path is a silent no-op; a missing *explicit*
  `$CODESCOUT_ENV_FILE` is a surfaced warning. The current working directory is
  never read — a user-scoped server must not absorb an arbitrary repo's `.env`.
- **`get_guide("project-activation-bootstrap")`, auto-injected on activate.** A
  main-agent exploration protocol (load project memories and the open-bug ledger
  before exploring; route lookups by what you already know; verify at the bytes)
  that arrives with the first `workspace(action="activate")` of a session rather
  than waiting to be asked for.
- **`librarian(action="reindex", reembed=true)`.** Content that had not changed
  was previously never re-embedded, so enabling embeddings or switching
  model/backend left the corpus silently un-vectorized. `reembed` requeues it,
  independent of `force`. The response now also reports `embedded` and an
  `embed_note`, because `unchanged: N` alone read identically whether N files
  needed no work or N files were skipped by mistake — which is exactly how the
  no-op stayed invisible.
- **A minimum chunk size for AST-split code (`AST_CHUNK_MIN`, 250 chars).** Inner-node
  decomposition emitted one embedding per declaration however small it was; on a
  real Kotlin corpus 5,133 of 43,582 chunks were single lines. Runs of adjacent,
  contiguous, undersized declarations now coalesce into one chunk. Only
  contiguous chunks merge, which keeps reconstruction byte-exact, and gap chunks
  are excluded so a container's declarations keep their own metadata headers.
  **Existing semantic indexes chunk differently after this change and should be
  rebuilt.**
- **Per-project index lock**, so two concurrent index builds on one project can
  no longer interleave writes.
- **Embed batch size is discovered from the sparse backend's `/info`** instead of
  being assumed, and sub-batches are pipelined order-preservingly.
  `CODESCOUT_EMBED_BATCH` overrides it.
- **Opt-in `artifact_vec` dimension migration**, for switching to an embedding
  model with a different vector width without discarding the catalog.
- **`grep` gained ripgrep-style flags and modes.** `ignore_case`, `whole_word`,
  `glob`, and `include_hidden` params; `mode="files"` for ranked per-file
  match counts instead of line-level hits; hits carry their enclosing symbol
  when the result set is small.
- **`ignored_paths` config is now honored by the code index.** The embedding
  indexer, background auto-index, and manual `index(action="build")` all skip
  configured ignore patterns, matching the file-tree walker's existing
  behavior.
- **Out-of-scope writes return a resumable acknowledgment instead of a hard
  denial.** `create_file`, `edit_file`, and `edit_markdown` now capture the
  attempted content behind an `@ack_*` handle when a write targets a path
  outside the active project; re-invoking with the handle replays the
  original write after `approve_write`.
- **`artifact` create/update accept custom frontmatter.** New `extra` param
  round-trips arbitrary YAML keys; `time_scope` is now wired through both
  `create` and `update` (previously silently dropped on `update`).
- **Background auto-index now gates on a heartbeat**, tagging the background
  indexing operation so a crash mid-index is distinguishable in OOM forensics
  from other work.
- **`contrib/pi/`** — codescout&lt;-&gt;Pi coding-agent integration: MCP config, a
  `codescout-mode` extension that promotes a codescout tool hot-set and
  disables Pi's native `edit`, `AGENTS.md` tool-map guidance, and an
  idempotent installer.
- **Worktree-aware `semantic_search`.** Running from a linked git worktree with no
  explicit `project_id`, `semantic_search` now serves main's vectors for byte-identical
  files and a per-worktree delta index for the files that differ, ranked together as a
  single result page. The union is expressed at the vector store, not composed by the
  caller: backends whose scores are absolute functions of content (sqlite-vec,
  in-memory) satisfy it by querying twice and merging, while Qdrant — whose hybrid
  scores are Reciprocal Rank Fusion, a function of rank position only — answers with
  one query so the delta cannot take a fixed share of every page. The dirty set is
  derived by comparing `(file_path, content_hash)` pairs, not a git diff — no base
  commit to choose, no staleness window. `index(action="build")` is the only thing
  that writes a delta; `semantic_search` itself never does, and nothing runs it for
  you automatically yet — you must call it yourself inside the worktree. The response
  may carry `drift_note`, `worktree_state_warning`, or `main_never_indexed_note` when
  the worktree's own bookkeeping is stale or inconsistent. Full design and the rest of
  the cohort: `docs/superpowers/plans/2026-08-13-worktree-semantic-search.md`.
  - *If you built a worktree delta on an earlier `experiments` build:* the delta is
    keyed on git's worktree name rather than the checkout directory's basename (so
    two worktrees sharing a basename stay distinct). A delta built before that change
    is orphaned under its old id — re-run `index(action="build")` in the worktree.
    `git worktree add <path>` names the worktree after `basename(path)`, so the two
    keys only diverge for a renamed or explicitly-named worktree. No migration is
    provided; the feature is unreleased.

### Changed

- **`edit_code replace` returns an `advice` field when a changed declaration has a by-name call in another file, and no longer carries an unconditional `hint`; the `rename` hint names the new symbol.** The declaration header is read from the tree-sitter parse of the old and the new text (Rust, Python, TypeScript and JavaScript, Java, Kotlin). `advice` has `verified: true` only when both texts parse to one declaration whose header tokens differ and a call to the name exists in another file. When the header changed but the check cannot decide (too many candidate files, an unfinished search, or no call found in a language whose callers can sit in files of another extension), or when the reader cannot tell (the text does not parse cleanly, is not exactly one declaration with a body, or the language has no grammar), the replace returns `advice` with `verified: false` and the `verify callers` text. When the header tokens are equal there is no advice. Known limits of the reader: decorators count unevenly (a changed decorator on a TypeScript class, and a Java or Kotlin annotation, is a header change; a Python decorator, a Rust attribute such as `#[inline]` to `#[cold]` above an unchanged function, and a TypeScript method decorator are not); a Rust struct or enum field or variant edit and a TypeScript interface member type change (`a: number` to `a: string`) read as body edits, so they give no advice; Go has a grammar but no declaration kinds here, so it reads as `None`. A changed header with no call found in Rust or Python gives no advice.

- **`codescout backfill-chunks` reports its scope as `scope.abs_path_root`, not
  `scope.abs_path_like`, and the value is a plain path.** The scoped run now selects rows at or
  under the project root by exact comparison instead of `abs_path LIKE '<root>%'`, which had no
  `/` boundary (`/x/app` also selected `/x/app2/...`), read `_` and `%` in the path as wildcards
  and folded ASCII case, so a scoped run could embed a sibling project's artifacts and file their
  vectors under the scoped one. **A script that reads `scope.abs_path_like` gets `null` and must
  read `scope.abs_path_root`.** The cursor that resumes an interrupted scoped run is keyed by the
  scope string, which no longer ends in `%`, so such a run restarts from the beginning once.
  See `docs/issues/archive/2026-10-18-the-remaining-like-prefix-sites-are-case-folded-or-unbounded-and-none-is-destructive-today.md`.

- **An `append_entry` cite given as a rel_path is matched case-sensitively.** `resolve_cite_ref`
  compared the path suffix with `LIKE`, which folds ASCII case, so a cite of `notes.md` resolved
  to the row of `Notes.md` (and reported two case-variant files as ambiguous). It now resolves
  only to the file whose path ends in exactly that spelling; a cite that matched by case alone
  fails with `did not resolve`. A 16-hex id or a `<slug>:<local>` cite is unaffected.

- **Writes are now refused when git worktrees exist and no project was chosen this
  session.** `guard_worktree_write` gated on `is_project_explicitly_activated`, which the
  `current_dir()` startup fallback sets in essentially every session — so the guard never
  fired in production, and the write target was whatever the server happened to resolve at
  launch. It now gates on `is_project_chosen_this_session`, which only
  `workspace(action="activate")` sets. **In a checkout with linked worktrees this refuses
  the first write of a session until you activate**, and the refusal names the candidate
  roots. Repos with no worktrees are unaffected, and that case is pinned by its own test.
  See `docs/issues/archive/2026-08-16-worktree-write-guard-is-dead-code-in-production.md`.

- **`doc(action="get")` on an unknown id now returns an error instead of `null`.**
  The `None` arm returned `Ok(Value::Null)` — a *success* carrying a null payload, which
  no caller could tell from an artifact that exists with an empty body. Since an artifact
  id is `sha256(abs_path)`, archiving one re-keys it, so "this id stopped resolving" is a
  routine event with three different causes and three different repairs. The error now
  names the id and **both** recovery paths: `librarian(action="reindex")` for something
  never indexed, and a `find` by `rel_path` with `include_archived=true` for something
  re-keyed by a move. **MCP callers are unaffected** — they already collapsed `Ok(Null)`
  and `Err` identically — but the CLI now exits non-zero where it used to print `null`.
  See `docs/issues/archive/2026-08-17-artifact-get-returns-null-for-unknown-id.md`.

- **The IL3 advisory hook is gone** (`codescout-companion` 1.16.9). It decided
  "unbounded LHS" from one flat regex that included `ls`, `cat`, `diff`, `du`, `stat` and
  an unconditional `git` — every one of which this server's gate treats as **bounded and
  allowed** — so it warned on legal pipes while its own message named `ls` and `cat` as
  pass-through. Measured 3 warnings, 3 legal pipes, 0 true positives. It was deleted
  rather than corrected: being `contextPreToolUse` it could never block, so it was
  redundant whenever the server refused and wrong whenever the server allowed, and
  re-deriving its predicate would have rebuilt the duplication that caused the bug.
  **Enforcement is unchanged** — `run_command` still refuses real violations, with the
  `@cmd_*` recovery path the advisory lacked.
  See `docs/issues/archive/2026-08-17-il3-warn-hook-flags-bounded-lhs-pipes.md`.

- **The per-session guide-hint ledger moved out of the project tree into per-user state.**
  It now lives at `<per-user-state>/codescout/guide_hints/` — `$XDG_STATE_HOME`, else
  `~/.local/state` — instead of `<project>/.codescout/guide_hints/`. Ledgers idle past 35
  days are garbage-collected on load. **Nothing reads the old location**, and nothing will
  ever clean it: the GC only walks the directory it is handed, which is now the per-user
  one, so every project that ran codescout before this carries an orphaned
  `<project>/.codescout/guide_hints/` holding one JSON file per session ever opened there.
  It is unreachable data and safe to delete with no migration step — but **check whether
  your repo tracks it first** (`git ls-files` under that path): codescout gitignores
  `.codescout/` and most projects do, but not all, and a blanket sweep will delete
  committed files in one that doesn't. The
  `LedgerFile::Legacy` arm that survives handles the legacy *shape* (an unstamped
  `Vec<String>`), not the legacy *location*. See `docs/state-protocol.md` §
  *Backwards-compat fossils*.

- **sqlite-vec indexes now live under the project root, not `$HOME`.** The store
  directory resolves as `CODESCOUT_SQLITE_DIR` if set, else
  `<project_root>/.codescout/embeddings/`, else — for callers with no project root at
  all — `<home>/.codescout/embeddings/`. **This affects the sqlite-vec backend only** —
  the lean default build. Anyone on the Qdrant server stack
  (`--features server-stack`, or `CODESCOUT_VECTOR_BACKEND=qdrant`) keeps their index
  where it is and needs to do nothing. **For sqlite-vec users, existing indexes are
  orphaned: each project re-indexes once**, after which the old
  `$HOME/.codescout/embeddings/` directory is safe to delete.
  Three problems went with the old default and only the first was visible: tests build
  projects in tempdirs, so every `cargo test` run minted fresh databases in the
  developer's home that nothing removed (~148 per run; 8,452 files and 2.7 GB
  accumulated on one machine). Nothing bounded growth in production either — a deleted
  project left its store behind forever, at 3.2 MB preallocated per `vec0` table. And
  because a project's id is its **directory basename** when it has no config of its own,
  `$HOME` was a single global namespace keyed by that basename: two projects named `api`
  shared one database file, and the `project_id` column inside it could not tell their
  rows apart. Per-root paths cannot collide.
  The directory is created with a self-ignoring `.gitignore`, so a regenerated index
  never surfaces in `git status` even in repositories that do not themselves ignore
  `.codescout/embeddings/`.

- **`run_command` executes through Git Bash on Windows, not `cmd.exe`.** Commands now run
  under a POSIX shell on every platform, which is what makes the documented buffer-query
  idioms (`grep`, `tail`, `awk`, `tee`) work there at all — under `cmd /C` none of those
  binaries exist, so the documented workflow was simply unrunnable on Windows.
  **This makes Git for Windows a hard runtime requirement**: there is no `cmd.exe`
  fallback. The shell is resolved from `CODESCOUT_BASH`, then `CLAUDE_CODE_GIT_BASH_PATH`,
  then the standard Git install roots, then `PATH` — deliberately skipping
  `%SystemRoot%\System32`, whose `bash.exe` is the WSL launcher and would silently run
  every command in a different filesystem namespace. A host with no Git Bash now gets a
  `RecoverableError` naming the requirement instead of a bare `program not found`.
  Paths in commands follow POSIX rules on both platforms as a result (`C:/Users/...`, not
  `C:\Users\...`); buffer refs are substituted forward-slashed automatically. See
  `docs/manual/src/tools/workflow-and-config.md` and
  `docs/issues/archive/2026-08-08-run-command-unusable-without-git-bash.md`.

- **Path parameters are aliased consistently across every tool.** `file_path`
  works wherever `path` does, and vice versa; a wrong-but-obvious param name is
  repaired and the call proceeds, with the hint naming the canonical form. The
  same repair-and-continue treatment covers inverted filter-AST leaves — the
  `{"eq": {"field": …, "value": …}}` shape is accepted and corrected rather than
  rejected.
- **The IL3 shell gate parses shell structure instead of matching raw text.** The
  unbounded-LHS-piped-to-a-trimmer check no longer trips on a pipe character
  inside a heredoc body or a quoted string.
- **`symbols` advertises body availability in overview mode**, not only in search
  results, so the follow-up call that fetches a body is discoverable from the
  first response.
- **`memory(action="read", sections=…)` follows the memory's shallowest heading
  level** rather than assuming `###`, so section filtering works on memories
  written with `##` sections.
- **Embedding sub-batch inflight defaults to 1**, not 4 — the higher default
  saturated modest backends and cost more in retries than it won in throughput.
- **`usage` tags errors with a tool-scoped `err_family`**, so recurring failure
  shapes are aggregatable per tool rather than a flat error string.
- **Dense embeddings are now always OpenAI-compatible.** Removed the
  `DenseProtocol::Tei` path and the `CODESCOUT_EMBEDDER_PROTOCOL` env var —
  every shipped profile (cpu/gpu/amd) already used the OpenAI-compatible
  `/v1/embeddings` endpoint (llama-server, vLLM, Ollama, OpenAI, or a
  corporate gateway). The dense leg is one code path now; nothing to
  configure. The reranker protocol toggle
  (`CODESCOUT_RERANKER_PROTOCOL=tei|infinity`) is unchanged.
- **Output buffers (`@tool_*` handles) dedupe by content hash (C-1)**,
  avoiding redundant storage when a tool call reproduces an identical large
  result.
- **`run_command` background-process heartbeats are now durable and
  per-operation-tagged**, surviving a `SIGKILL` so OOM forensics can identify
  which background operation was running at time of death.

### Deprecated

- **`codescout::util::text::extract_lines_to_budget`** — scheduled for removal in the next
  breaking release. Every budgeted chunk in this crate is inlined into a JSON tool response,
  where the post-escaping cost is the binding one, so
  `extract_lines_to_json_budget` is the correct choice everywhere. Callers outside this crate
  should switch; the two differ only in how they charge a line.

  It was retained in `7712d8e6` (2026-08-25) on the stated grounds that it "keeps its
  raw-byte contract for callers whose budget really is raw bytes" — while the same commit
  migrated all four call sites away from it, so that class has had zero members since the
  day the sentence was written. `#[deprecated]` now makes the emptiness compiler-enforced
  rather than documented. Removal is tracked in `docs/RELEASE-TODO.md` § Next Breaking
  Release, together with the note that its tests must be retargeted rather than deleted —
  they are the direct coverage of the shared `extract_lines_with_cost` core.

### Fixed

- **A pinned (`workspace=`) memory call wrote into the session default project's state.**
  Its vectors went to the default project's `.codescout/embeddings/<name>.memories.db` (one
  store built once from the default root and never rebuilt, so also after an `activate`), and
  were embedded with the default project's model. Under the sqlite-vec backend the store is
  now resolved per call from that call's own root, and the memory embedder follows the
  resolved root's embedding config (url, model, dimension pin, key), shared between projects
  with an identical config. The Qdrant backend keeps its single collection and, with it, the
  default embedder for every root (a second model would be rejected on dimension or mix
  embedding spaces in that collection). `onboarding`'s `## User Preferences` section reads the
  same per-call store. Also: the usage recorder (`open_db`) no longer re-creates a project
  root that was deleted under a running call. Other `create_dir_all` sites still can:
  `write_utf8` (`create_file`, `src/util/fs.rs`), `MemoryStore::from_dir`/`open`,
  `WriteTransaction::prepare`, the write-lock file, and `sqlite_vec_ext::open_conn` — which,
  because the sqlite memory store is now built per call, runs on every memory call and so
  widens that window.
- **Local ONNX model cache moved out of the working directory.** fastembed's default cache is
  the relative `.fastembed_cache`, so the first model load created that directory beside
  wherever the server was started. Weights now go to `<user cache dir>/codescout/fastembed`
  (`$XDG_CACHE_HOME` or `~/.cache` on Linux, `~/Library/Caches` on macOS, `%LOCALAPPDATA%` on
  Windows; the temp dir when there is none). `FASTEMBED_CACHE_DIR` still replaces that default
  when set and non-empty, and `HF_HOME`, when set, replaces both (fastembed prefers it), so
  **users with `HF_HOME` set are unaffected**. **Upgrade note:** otherwise, weights already in a
  `.fastembed_cache` are not found; the model downloads once into the new location, or set
  `FASTEMBED_CACHE_DIR` to the old directory to keep using it.
- **The dimension-migration backup was a `fs::copy` of a WAL-mode catalog, so it silently
  omitted everything committed since the last checkpoint.** `catalog.db` is opened
  `journal_mode = WAL`; the main `.db` file holds only checkpointed pages, and the rest lives
  in the `-wal` sidecar a single-file copy leaves behind. Measured on a catalog in this shape:
  51 rows visible to the live connection, **1** in the copy. The lost rows are not the
  vectors — those regenerate — but the artifacts, events and augmentations committed since,
  and augmentations are not in git. The backup now uses `VACUUM INTO`, which snapshots WAL
  content and is not blocked by concurrent readers. `PRAGMA wal_checkpoint(TRUNCATE)` before a
  copy is **not** an equivalent fix: it reports `busy = 1` rather than failing when any other
  connection holds a read lock, and this catalog is shared by every codescout process on the
  machine. The pre-existing test asserted only that a file with the right *name* appeared;
  the new one opens the backup and reads a post-checkpoint row out of it.

- **`LIBRARIAN_ARTIFACT_VEC_MIGRATE=1` rebuilt a table search no longer reads.** After
  switching to an embedding model with a different width, every `doc(find, semantic=)`
  failed with `Expected 768 dimensions but received 3072`. The migration backed up the
  catalog, rebuilt `artifact_vec` (v1), and left `artifact_vec_v2`, which is the table
  chunk-grain search queries, at its hardcoded `FLOAT[768]`. `backfill-chunks` crashed
  on its first insert with vec0's raw error. The gate now rebuilds `artifact_vec_v2`
  (backup: `catalog.db.pre-vec-v2-dim-bak.<ts>`), and the guard also reads an empty
  table's declared width. Recover with `LIBRARIAN_ARTIFACT_VEC_MIGRATE=1`, then
  `backfill-chunks --all` and a `reembed` reindex.

- **`read_file` on a buffer returned an envelope instead of content when a single line
  was wider than the whole inline budget.** `read_from_buffer` documents that it never
  re-wraps its own result, but the safety valve in `extract_lines_with_cost` always emits
  at least one line — deliberately, so a caller cannot re-request the same range forever —
  so an over-budget line went out whole, the response reached 14508 bytes against a
  10000-byte threshold, and `call_content` wrapped it. Measured on a `run_command` envelope
  whose pretty-printed form is four lines, the third being all of stdout as one
  JSON-escaped string 9998 bytes wide: line-slicing could never address it.

  Such a chunk is now cut to fit, marked in-band, and the response carries
  `line_truncated: true` plus a hint naming `json_path` — which reaches the payload in one
  call where line addressing cannot reach it at all. It deliberately does not set `next`,
  since the only range that would advance past the line is the one that produced it. The
  shared extractor is unchanged: its trade-off is documented, test-pinned, and shared with
  `read_markdown`, which has no stake in this. See
  `docs/issues/archive/2026-08-28-tool-buffer-grep-returns-envelope-not-stdout.md`.

- **The body-shrink guard compared only bytes, so a write that truncated a document to its
  long-lined front was accepted and reported success.** The two ratios diverge whenever line
  lengths are uneven, which is the normal shape of prose, tables and code: a write keeping the
  first 500 of 1553 lines of a tracker lost **68% of the lines but only 29% of the bytes**,
  because the retained prefix was an index table whose rows run 3–7 KB each. The guard
  declined to fire — correctly by its own terms — and 1047 lines were deleted by a call that
  returned `updated: true`. It now refuses when **either** bytes or lines fall by more than
  half, and the message names which dimension went over while reporting both.

  The predicate, its 200-byte floor and the report type move into
  `crate::util::shrink_guard`, shared by all three surfaces that overwrite documents
  wholesale — `doc(update, patch={body})`, `edit_markdown` and `memory(write)`. Each
  previously carried its own copy, which is why fixing one would have left the other two;
  `edit_markdown` had no shrink-guard test at all and now has two. `force=true` still
  bypasses both arms. The read side that fed the bad write already warned three times over
  (`body_meta.line_count` vs `source_line_count`, plus an `overflow` object) — a `.body`
  pipeline just never looks at sibling keys, so **never build a write payload from a `get`
  response**; `get`'s body is capped at 500 lines and `full=true` opts out of section-scoping,
  not out of the cap. See
  `docs/issues/archive/2026-08-28-capped-get-body-round-trips-into-truncating-write.md`.

- **`doc(action="find")` answered `count: 0` identically for "nothing is there" and
  "the catalog has never looked."** An artifact created outside `doc(action="create")`
  — by `create_file`, a plain write, or a peer's git commit — is absent until a reindex,
  and the response said nothing, so a lagging catalog and an empty filesystem were
  byte-identical answers. `find` now walks the scope's own root with the same two filters
  the indexer applies and reports `unindexed_files` plus a hint naming `reindex`. Skipped
  inside a linked worktree, where the disk count and the overlay catalog count are not the
  same quantity. See
  `docs/issues/archive/2026-08-17-artifact-find-is-silent-about-files-the-catalog-has-never-seen.md`.

- **`doc(action="find")` silently dropped a top-level `rel_path` and answered with
  page 1 of the whole catalog.** `rel_path` is a create-time parameter; on `find` it was
  accepted and ignored, so a narrowing query returned every artifact in scope and looked
  like a successful broad search. It is now lifted into
  `filter={"rel_path": {"contains": …}}` and the lift is reported under `corrections`, so
  the response says what it actually ran. See
  `docs/issues/archive/2026-08-17-find-silently-drops-top-level-rel-path.md`.

- **The source gate's heredoc carve-out covered only the segment holding `<<`, so one `|`
  anywhere in the body re-exposed it.** A heredoc body is data, not a command line, but the
  body was split into segments before the carve-out ran — and each fragment after a pipe was
  then read as a command. Bodies are now stripped *before* the split, which also closes the
  inverse bypass where `cat src/main.rs <<< x` skipped the whole segment because it contained
  `<<`. See `docs/issues/archive/2026-08-17-heredoc-carve-out-defeated-by-a-pipe-in-the-body.md`.

- **Neither gate split on a newline, so a source read on the second line of a multi-line
  command was never seen.** A segment's command is its first token, and without a newline
  separator `echo hi\ncat src/main.rs` was one segment whose first token was `echo`. Both
  gates now treat `\n` as a separator; quote state carries across line breaks, so a newline
  inside a quoted argument stays data. See
  `docs/issues/archive/2026-08-17-source-gate-does-not-split-on-newlines.md`.

- **The shell-on-source gate counted every relative path as in-project, refusing reads it
  could not offer an alternative for.** `run_command` starts at the project root, so a
  relative token was treated as inside "by construction" — but `cd` moves the shell, and the
  gate already split on `&&` without consulting it. A second, independent path in: an option
  can carry a source extension without naming a file, and `--include='*.mjs'` forced the
  in-project verdict on its own. Both refusals named `symbols`/`read_file`/`grep`, which
  resolve against the active project and cannot serve an outside path at all. `cd` is now
  tracked per run — never across a pipe, where it runs in a subshell — and only when fully
  resolved; an option glob is discounted only given positive evidence of an out-of-project
  operand, because `grep -rn x src/ --include='*.rs'` genuinely is a project read and the
  glob is the only token that says so. See
  `docs/issues/archive/2026-08-17-source-gate-treats-relative-paths-after-cd-as-in-project.md`.

- **`chunk_id` omitted the chunk index, so duplicate-content chunks in one file collapsed to
  a single point.** Two chunks with identical text hashed to one id and the later overwrote
  the earlier, silently losing a retrieval target. Ids are now disambiguated by `start_line`.
  See `docs/issues/archive/2026-08-16-chunk-id-omits-index-so-duplicate-chunks-collapse.md`.

- **After `EnterWorktree`, MCP writes were blocked until activation but reads were not.**
  Git reconnaissance answered about the *old* checkout while the notice saying so sat in a
  sibling field beside the answer, where it read as boilerplate rather than as a correction
  to the result just given. The notice is now prefixed into stdout itself. See
  `docs/issues/archive/2026-08-17-worktree-reads-resolve-against-the-old-project.md`.

- **`edit_file(action="edit")` deleted the matched text when `new_string` was
  omitted.** The key was read as `unwrap_or("")`, so a `content`/`new_string` mix-up —
  the sibling edit tools disagree on the name — turned a scoped replacement into a silent
  deletion and returned `{"status":"ok"}`. Three independent read sites now require the
  key to be **present**; `new_string: ""` still deletes, so deliberate deletion stays
  reachable and is distinguishable from a typo. The third site was
  `doc(update, patch={body_edits})`, which edits trackers and bug files — the
  artifacts least likely to have their content asserted by any test. See
  `docs/issues/archive/2026-08-17-edit-markdown-edit-action-deletes-when-new-string-is-omitted.md`.

- **`read_file(path, force=true)` was accepted and discarded on a whole-file read.**
  `force` bypasses the symbol-overlap refusal on a *line range*; it never bypassed the
  size budget, and letting it would defeat progressive disclosure. The defect was the
  silence — the parameter went in and nothing came back to say it had no effect. The
  overflow hint now says so and names the call that does work, and the schema says it
  before the call is spent. See
  `docs/issues/archive/2026-08-15-read-file-force-ignored-on-full-reads.md`.

- **`grep`'s overflow hint ranked and reported the per-file count *after* capping.** The
  cap flattens files to a handful each, so nearly everything tied and path-ascending
  order decided the ranking — it offered three-match files and never named the one
  holding twenty. Candidates now come from a pre-cap tally, with a `16+` floor marker
  when collection itself stopped early, so the fix does not trade one piece of false
  precision for another. See
  `docs/issues/archive/2026-08-17-grep-narrowing-hint-ranks-by-capped-display-count.md`.

- **`## Project Status` was trimmed from the tail, which is where the user's own text
  lives.** When the block exceeded the MCP `instructions` channel, `## Custom
  Instructions` was sacrificed first and the memories list — which
  `memory(action="list")` reproduces on demand — was kept longest. Segments are now
  dropped by priority: substitutable content first, user-authored text next, and the
  active-project and worktree lines never, since a missing worktree banner sends commits
  to the wrong branch. The note names what it dropped rather than only announcing that
  something went. The two genuinely oversized blocks (Kotlin known issues, an unbounded
  custom prompt) still cannot fit at any position; see
  `docs/issues/archive/2026-08-16-project-status-blocks-do-not-fit-the-instructions-channel.md`
  (mitigated and archived 2026-08-21).

- **`append_entry` asserted a heading level it never read, and reported one of its three
  derivation inputs.** The reservation hint told every ledger to write `## <id> — <title>`
  while the `U-N` ledger — along with its own augmentation prompt and `docs/TAXONOMY.md` —
  uses `###`. The level is now derived from the body the allocator already scans, and when
  a ledger heads nothing the hint says its suggestion is a **default** rather than sounding
  certain. The response also carries `reserved_max` and `frontmatter_max` beside
  `body_max`, so a caller can see which input governed — in particular a committed mark
  leading both others, which means the ledger was compacted. See
  `docs/issues/archive/2026-08-17-allocate-outcome-frontmatter-max-dropped-at-the-mcp-boundary.md`.

- **Project-root stripping is now field-aware, not a text-level guess.** Tool results
  used to have their absolute project root stripped by `post_process`
  (`strip_prefix_from_text`) — a one-character lookbehind run *after* the tool's typed
  `Value` had already been rendered to text. That guess over-stripped quoted path
  literals inside file content (breaking any edit keyed on the displayed text, since
  the "Nearest content" hint was filtered through the same transform), under-stripped
  85% of measured leaks hidden inside serialized `\n` escapes, and collapsed
  root-valued fields — `workspace(activate).project_root`, the librarian's
  `scope.abs_path` / `scope.git_root` — to `""`, measured 136 times across 12 sessions.
  Stripping now runs on the typed `Value` inside `Tool::call_content`, keyed by an
  allowlist of path-carrying JSON keys (`PATH_KEYS`) plus a separate keys-that-stay-
  absolute list (`ROOT_KEYS`) — see `src/tools/core/path_strip.rs`. A new CI corpus
  gate (`no_absolute_project_paths_in_rendered_output`) catches a forgotten path key
  on the file-tool surface (`tree`/`grep`/`read_file`/`read_markdown`/`symbols`); it
  does not reach librarian-emitted path keys, which remain covered only by unit tests
  against synthetic `Value`s. **Side effect:** stripping now runs before the
  inline-vs-buffered size check, so that check measures the shorter, already-relative
  form — a result that used to just clear the buffering threshold can now come back
  inline instead of buffered. See
  `docs/issues/archive/2026-08-09-path-strip-corrupts-file-content-and-root-fields.md` and
  `docs/superpowers/specs/2026-08-09-field-aware-path-strip-design.md`.

- **The shipped build could prepend a dependency's diagnostic to `--json` output.**
  `qdrant-client`'s version-compatibility probe is on by default, and when it cannot
  reach a server it reports that with `println!` — onto codescout's **stdout**, ahead
  of the JSON envelope. Every `--json` CLI command that builds the librarian tool
  context was affected whenever Qdrant was down (Qdrant is the default artifact backend
  on a `server-stack` build): a correct payload, a zero exit code, and output no parser
  accepts. The librarian's own degradation path was never at fault — it catches the
  unreachable-Qdrant error and reports it through `tracing`; the `println!` fires inside
  the dependency, before any of our error handling exists to intercept it. The probe is
  now disarmed at both client-construction sites, which also removes a blocking health
  check from a call already wrapped in `spawn_blocking` + `timeout` to survive blocking.
  Only `cargo rb` — the configuration we ship, and the one no CI lane compiled until this
  cohort — was affected; the `server-stack` lane added in this cohort caught it on its
  first run. See
  `docs/issues/archive/2026-08-08-qdrant-compat-check-printlns-to-stdout.md`.
- **The chunk metadata header reached neither the embedder nor the payload.**
  `build_metadata_header` computes an identity line for every chunk —
  `` `src/foo.rs :: impl Bar :: fn baz(…)` `` — and has nine tests pinning its shape, yet
  nothing outside the chunker consumed it: `flush_pending` embedded `payload.content`
  alone and `stream_index` wrote `ast_header` as `String::new()`. Measured against the
  live collection: empty on **579,311 of 579,311** points, across every project and
  language. The legacy `embed::index` path *did* prepend it — its migration comment
  reads *"searchable header prepended before embedding"* — and the test pinning
  `{metadata}\n{content}` was deleted along with that module in `66db4c70`, so nothing
  failed when the surviving path turned out not to implement the contract. What a chunk
  looks like to the embedder is now `embed_text`'s decision and no one else's. Fixing it
  surfaced a second defect it would have shipped: the chunker was handed the *absolute*
  file path, so prepending the header as-was would have embedded the machine's checkout
  location into every vector — it now carries the same forward-slashed relative path the
  payload stores, which is what all 31 of the chunker's own call sites already passed.
  Reaching an existing corpus needs `index --force`: chunk ids are content-addressed and
  content is unchanged, so a normal sync skips every chunk by id. The retrieval benchmark
  has **not** been run — this restores a declared contract and is not yet evidence of
  better retrieval. See
  `docs/issues/archive/2026-08-08-metadata-header-computed-but-never-embedded-or-stored.md`.

- **`edit_code(action="remove")` now verifies what it wrote, and rolls back an edit that
  breaks the file.** `remove` — the one action whose entire purpose is deleting a range —
  had **no post-edit verification at all**: it wrote and returned `status: "ok"`, while
  `replace` next door checked for dropped symbols and rolled back. A removal whose range
  overshot by two lines took the closing `)` and `}` of the *preceding* function with it
  and reported success; the file was left syntactically invalid. `remove` now runs the same
  check as `replace`, and both gained a `SyntaxBroken` verdict for damage the symbol-level
  checks structurally cannot see — dropping a delimiter loses no symbol *name*, so the file
  was reported clean. The check only fires when the file parsed **before** the edit, so
  editing an already-broken file is never refused. See
  `docs/issues/archive/2026-08-07-edit-code-remove-ast-repair-over-deletes.md`.

- **`edit_code(action="rename")` no longer reports a partial rename as a success.** When
  the language server resolves no reference outside the declaration file — measured and
  reproducible on Kotlin for a top-level `object`, in a tree that compiled green — the
  rename edited only that file and returned `status: "ok"`. The call sites it missed were
  already in the same response under `textual_matches`, neither edited nor flagged, and
  `verify_hint` pointed the wrong way: it warned about over-reach *in changed files* while
  the failure was under-reach in *unchanged* ones. The rename now returns
  `status: "incomplete"` with `completeness_warning` and `uncovered_source_files` whenever
  the LSP reached only the declaration while other source files still name the symbol —
  the same disagreement check `references` already performed on the read path. The compact
  output is also corrected: it summed renamed and un-renamed occurrences into one "sites"
  figure, so a rename that changed 2 sites and missed 45 displayed as `47 sites`. See
  `docs/issues/archive/2026-08-08-edit-code-rename-under-reaches-and-reports-ok.md`.

- **`artifact`'s `extra` can no longer silently unclassify the artifact it writes.**
  `extra` is for frontmatter keys the schema does not model, but nothing stopped it naming
  one that it does. Because the writer emits the typed fields first and then appends
  `extra` verbatim, `extra={"kind": "bug"}` produced **two `kind:` lines in one YAML
  mapping** — which does not parse, so the artifact lost its kind, status, title, owners
  and tags together and dropped out of `doc(find, kind=…)` entirely. The file still
  read correctly to a human and no gate noticed; one bug file sat outside the ledger for a
  working day. `create` and `update` now refuse an `extra` key that names a modelled field
  and name the parameter that owns it, and the writer additionally drops such a key rather
  than emitting a document that cannot be read back. See
  `docs/issues/archive/2026-08-08-artifact-extra-key-collision-unclassifies-silently.md`.

- **The `run_command` safety layer now reads a command the way the shell will run it.**
  Since the switch to executing through a POSIX shell on both platforms (`sh -c`, Git Bash
  `bash -c`), the gates still split on whitespace and matched raw substrings, so quoting or
  escaping could hide what a command actually does. `is_dangerous_command` now matches
  every pattern against the raw string **and** a shell-normalized form — a union, so
  nothing it caught before slips through — closing evasions such as `r''m -rf /tmp/x` and
  `rm -r\f /tmp/x`. The six pipeline and source-file helpers (`stage_trims`,
  `grep_is_counting`, `is_unbounded_lhs`, `has_recursive_flag`, `extract_grep_pattern`,
  `check_source_file_access`) now tokenize the same way, closing the sharper bypass:
  `'cat' src/main.rs` used to skip the source-file block entirely, because the quoted
  command name matched no blocked command.

  **This can flag commands that previously ran.** A flag is not a refusal — re-invoke with
  the returned `@ack_*` handle. One check got *looser* in the same pass: a quoted `-c` no
  longer makes a counting `grep` look like a log-trimmer, so `… | grep '-c' pattern` is
  allowed again. See
  `docs/issues/archive/2026-08-08-security-layer-tokenizes-unlike-the-shell.md` and
  `docs/issues/archive/2026-08-08-buffer-only-gate-misses-tilde-and-home.md`.

- **`librarian` path matching could never succeed on Windows.** `containing_root` compared
  a catalog `abs_path` (stored forward-slashed and `//?/`-prefixed) against a root spelled
  with backslashes, so `doc(action="move")` and `doc(action="delete")` answered
  `no managed root contains …` for every row on that platform. Both sides now go through a
  normalized comparable form, and the match is segment-aware — a sibling directory sharing
  a name prefix still does not match. See
  `docs/issues/archive/2026-08-07-artifact-move-cannot-resolve-source-in-subroot-workspace.md`.

- **MSYS argument conversion is no longer disabled on Windows.** `MSYS_NO_PATHCONV` and
  `MSYS2_ARG_CONV_EXCL` are now explicitly removed from the child environment rather than
  set, so MSYS-form paths (`/c/Users/...`) resolve for native binaries such as `git.exe`,
  and a value exported in the parent shell cannot change how commands resolve. See
  `docs/issues/archive/2026-08-07-msys-pathconv-optout-breaks-native-exe-paths.md`.

- **`librarian(action="context", anchor_id=…)` no longer starves the anchor's
  neighbours.** The packing loop's "always include the first item" guard
  admitted an oversized anchor unconditionally and exhausted the token budget
  before any neighbour was considered. Anchor mode now reserves half the budget
  for neighbours and truncates the anchor's own section when it exceeds the
  reserve; topic-search behaviour is untouched.
- **`link_scan` no longer swallows every other tracker entry.** It enabled
  pulldown_cmark's `ENABLE_YAML_STYLE_METADATA_BLOCKS`, which pairs *any* two
  bare `---` lines as a metadata block — and session-log trackers separate
  entries with a bare `---`, so roughly every other entry heading was never
  registered as a link target. Frontmatter is now skipped by an explicit
  byte-offset guard instead. The post-fix rescan surfaced 16 previously
  invisible edges and pruned 8 stale ones.
- **`edit_code` with `action="replace"` preserves the symbol's doc comments**
  instead of dropping them with the rest of the lead region.
- **`edit_code` reindent no longer shifts the contents of multi-line string
  literals**, and samples its indentation base from a validated non-blank line.
  An unclosed `"` at end of line is now treated as opening a multi-line literal.
- **Tool state is never indexed.** Internal state files no longer enter the
  semantic index as if they were project content.
- **Disk-backed catalog connections set `busy_timeout`**, so a concurrent writer
  yields instead of failing the call outright.
- **The LSP mux dedups `cached_capabilities` by registration id**, fixing
  duplicate capability entries after repeated client registration.
- **Test lock files no longer leak into the per-user runtime directory**, where
  they outlived the test run and confused later sessions.
- **Memory recall no longer makes a wasted sparse-embedding HTTP call.**
  `HttpDenseEmbedder` (memory / dense-only retrieval) now hits only the
  dense endpoint via `EmbedderHttp::dense_query`, instead of computing a
  sparse vector it immediately discarded.
- **`edit_code` `insert`/`after` into a Kotlin class with backtick-named
  `@Test` methods** (`` fun `test name`() ``) now resolves the correct AST
  end line via `name_path` first, fixing a false "AST parse failed" on the
  annotation-to-`fun`-line gap.
- **kotlin-lsp's JVM heap is now capped (`-Xmx2g`)**, closing an
  unbounded-growth path surfaced during a 2026-06-19 MCP server OOM
  investigation.
- **`sync_project` now streams instead of loading the whole project into
  memory**, bounding indexing at O(batch) — the other fix from the same OOM
  investigation.
- **Heartbeat log pruning no longer evicts a recent crash victim's log**
  before it can be inspected — pruning is now age-floored.
- **`read_file`'s `json_path` supports quoted keys**, so dotted object keys
  (e.g. `"a.b.c"`) are reachable without being misparsed as a path
  separator.
- **`grep` decodes escaped newlines in `@tool_*` buffers**, so multi-line
  field values are searchable instead of collapsing to one line.

### Removed

- **The v1 `artifact_vec` table.** Nothing had written or read it since chunk-grain
  retrieval moved to `artifact_vec_v2`. Schema v13 drops the table and its
  `artifact_vec_cascade_delete` trigger once per catalog. An older codescout binary
  sharing the catalog re-creates an empty copy on its next open, which is harmless and
  left alone. Also gone: the v1 writers, v1's dimension-migration copy, the rehome
  helper for v1 ids, and the orphan sweep that ran on every catalog open.

- `CodePayload::ast_kind`. Declared, serialized, deserialized — and written as `""` at
  every construction site in the tree. It had no producer anywhere, so populating it
  would have meant inventing a value; a permanently-empty payload field is worse than no
  field. Points written before 2026-08-08 still carry the key and it is no longer read.

<!-- audit-doc-refs:ignore -->
<!-- A "Removed" entry cites the path it removed, so every ref under this heading
     is dangling BY CONSTRUCTION — that is the entry being accurate, not drift.
     The marker's scope is one section, which is exactly the right scope here. -->

- **Benchmark matrix scaffolding** — `docker-compose.matrix.yml` and
  `scripts/chunk-model-matrix.py`. The tuned defaults they produced (chunk
  size, `CODESCOUT_BM25_BOOST`) remain baked in; the orchestration harness
  is recoverable from git history.
- **`shell_enabled` config flag and the vestigial `shell_output_limit_bytes`**
  — redundant with `shell_command_mode = "disabled"` and dead code
  respectively.

### Docs

- **`src/prompts/README.md` claimed `/mcp` re-reads the sliced prompt text.** It does
  not: MCP delivers `instructions` once, at `initialize`, and a mid-conversation reconnect
  refreshes tool schemas without rebuilding the already-composed system prompt. Two commit
  messages had told the next author to verify a prompt-surface change by rebuilding and
  reconnecting in the same session — the one procedure that cannot show it. Corrected, and
  split into the two halves that behave differently. See
  `docs/issues/archive/2026-08-17-mcp-reconnect-does-not-refresh-server-instructions.md`.

- **A doc comment in `edit_markdown` opened an unterminated rustdoc code fence.** It
  described fence detection with a literal triple-backtick at line start, so rustdoc read
  the rest of the line as fence attributes and rendered the remaining prose as code —
  warning on every `cargo test`. Escaped as inline code.

- **Seven new manual pages** for subsystems that had none: worktree overlay,
  catalog GC &amp; repair, entry citations, `link_scan`, `doc(action="graft")`,
  constitution trackers, and `edit_markdown` miss diagnostics. Also corrected
  `concepts/librarian-embedded.md`, which still advertised "15 librarian tools"
  including a standalone `workspace_state_at` — there are five, and
  `workspace_state_at` folded into `librarian(action="workspace_state_at")`.
- **Three new ADRs**: `docs/adrs/2026-07-10-repair-and-continue-input-handling.md`
  (why a malformed-but-unambiguous tool input is repaired and continued rather
  than rejected), `docs/adrs/2026-07-20-artifact-vec-shared-catalog-boundary.md`,
  and `docs/adrs/2026-07-25-embedding-transport-boundary.md`.
- **`CLAUDE.md` cut from 42KB to 12.5KB** (677→184 lines), relocating Git
  release/ship procedures to `docs/RELEASE.md`, companion-plugin hook
  inventory to `docs/architecture/companion-plugin.md`, and prompt-surface
  operational rules to `src/prompts/README.md`. New gate
  `claude_md_contains_no_deprecated_tool_names` keeps it tool-name-consistent
  with the server-instructions prompt surface going forward.
- **`docs/SECURITY.md`** — vulnerability reporting process and an honest
  threat-model summary, including previously-undocumented limitations (the
  dashboard has no built-in auth; the default security profile is a
  deny-list, not a containment sandbox).
- Corrected a self-contradicting tool count in `docs/manual/src/architecture.md`
  and a stale `run_command` background-output example; removed documentation
  for a `denied_read_patterns` config option that was actually removed from
  the code in an earlier release.
## [0.14.0] — 2026-05-25

### Added

- **Surgical body editing for `doc(update)` — `patch={body_edits: [...]}`.**
  Mirrors `edit_markdown`'s batch shape: each entry is `{heading, action,
  content? | old_string+new_string?, at?, replace_all?, include_subsections?}`,
  applied atomically. Mutually exclusive with `patch={body}`. Removes the
  temptation to write a partial body in the first place — the anti-pattern
  that cost a real ~600-line tracker on 2026-05-25 (`doc(get,
  heading=…)` returns *a section*, but `patch={body: <section>}` *replaces
  the entire body*). See
  [[augmented-artifacts|docs/architecture/augmented-artifacts.md § Body editing surfaces]]
  and the live MCP guide at `src/prompts/guides/librarian.md § Body Editing
  Surfaces`. Refs `docs/issues/archive/2026-05-25-augmented-artifact-body-overwrite.md`.

### Changed

- **Body-write safety net: 50% shrink guard + `force=true` escape hatch.**
  Any `patch={body}` (or `edit_markdown`) write that would reduce the file
  by more than 50% is refused with
  `RecoverableError("body-shrink guard: …")`. The error hint names both
  `body_edits[]` and `force=true`. Exemptions: files under 200 bytes (the
  percentage is meaningless for shells), and augmentations with
  `append_mode + history_cap` set (legitimate history trimming).

- **Strict patch deserializer on `UpdatePatch`.** Misspelled keys like
  `body_prepend_section` now return `RecoverableError` listing the valid
  fields instead of silently no-opping. (Strictness applies to the patch
  body only; the outer `Args` still accepts dispatcher-injected fields.)

- **Forensic body-mutation trail.** Every body write emits a `field_patch`
  event with `payload={field: "body", prev_bytes, new_bytes, edits_count,
  mode, forced}`. Query via `artifact_event(action="list", artifact_id=X)`
  — a body write that shouldn't have happened is now reconstructable from
  the event timeline.

### Fixed

- **`call_graph` depth > 1 timeout.** BFS now parallelizes per-level LSP
  one-hop queries via `futures::try_join_all`; previous serial loop
  saturated at ~6s × N siblings, hitting the 60s tool timeout on depth=2
  walks across realistic call sites.

- **`call_graph` spurious self-edges in the tree-sitter fallback.** When
  rust-analyzer cannot model a symbol (e.g. `#[test]` fns), the
  `references()` fallback could return locations inside the symbol's own
  body, which the AST walk-up resolved back to the symbol itself. Filtered
  at the edge construction site.

- **Test isolation regressions.** `retrieval_unit` env tests now use the
  `temp-env` crate (drop `serial_test` markers; concurrent test runs no
  longer leak env into sibling tests). `symbols_no_body_start_line` pins
  the new auto-inline contract.

### Docs

- New section in `docs/architecture/augmented-artifacts.md` covering the
  body / `body_edits` / `force` surfaces, the shrink-guard exemptions, the
  forensic trail, and the anti-pattern story.
- New `## Body Editing Surfaces` section in the live MCP guide
  (`src/prompts/guides/librarian.md`).
- `librarian` guide action table now includes `doctor` and `audit_doc_refs`.
- `progressive-disclosure` guide documents the path-relative annotation
  convention.

## [0.12.1] — 2026-05-16

### Added

- **`audit_doc_refs` librarian action** — scans markdown for stale code refs
  (file paths, line refs, symbols, module paths, link targets) against the
  current filesystem and LSP symbol index. Emits findings as an `audit_issues`
  tracker at `docs/trackers/doc-ref-audit.md` (auto-created). Manual cadence
  in v1; `fail_on` flag available for downstream CI integration. See
  [[audit-doc-refs]].

### Changed

- **LSP pool default capacity bumped 5 → 10** to support multi-worktree swarm
  workflows. Each `(language, project_root)` pair gets its own pooled LSP
  client; with 5 slots, a swarm of 3-4 worktrees touching 2 languages would
  thrash via LRU eviction and pay cold-start cost on every switch. 10 covers
  realistic parallel-agent setups while staying well under per-process memory
  ceilings. ([#5](https://github.com/mareurs/codescout/issues/5))

### Docs

- **README compacted and rewired to the manual.** Dropped detail-heavy sections
  (full retrieval-stack tables, Kotlin specifics, embedding model rundown) in
  favour of short summaries that link to the corresponding pages on
  [mareurs.github.io/codescout](https://mareurs.github.io/codescout/). Added a
  prominent **Artifacts** section advertising the embedded librarian — what it
  is, why it matters, and a four-call usage example.
- Manual is now advertised on the repo landing page: 3 badges (docs /
  crates.io / license), a 📖 callout linking to the manual root, `homepage`
  and `documentation` fields populated in `Cargo.toml` (so crates.io shows
  them), and 9 GitHub topic tags (`mcp`, `mcp-server`, `claude-code`, etc.)
  for discovery.
- Plugin documentation consolidated: there is only one plugin
  (`codescout-companion`), not two. Removed the stale "companion-plugin.md"
  duplicate and merged content into the single canonical page.

### Publishing

- **First publish of `codescout-embed` (0.1.0) and `librarian-mcp` (0.1.0)**
  to crates.io. Both were previously workspace-internal path dependencies and
  blocked `codescout` itself from publishing past 0.9.0. Now public.
- License unified to MIT across the workspace (was inconsistently Apache-2.0
  in `[workspace.package]` while the repo `LICENSE` file is MIT).

## [0.12.0] — 2026-05-16

### Breaking changes

- **Retrieval substrate replaced.** The in-process sqlite-vec + Tantivy index
  is gone. Semantic search now talks to a network-attached retrieval stack:
  Qdrant (`:6334`), a dense embedder service (`:48081`), a sparse SPLADE
  service (`:48084`), and a cross-encoder reranker (`:48083`). All four ship
  as a single `docker-compose.yml` with `cpu` and `gpu` profiles. See
  [`docs/manual/src/concepts/retrieval-stack.md`](docs/manual/src/concepts/retrieval-stack.md)
  for setup, Ollama/llama.cpp/OpenAI integration, and the benchmark we used
  to pick defaults.
- **`local-embed` is no longer the default Cargo feature.** Default build
  drops `local-embed` from defaults; `cargo install codescout` produces a
  network-only binary. Use `--features local-embed` to re-enable the
  in-process ONNX path; note that it skips the rerank + sparse fusion
  pipeline (benchmark penalty ~9 points on the 75-query suite).
- **Memory IDs are UUIDs now.** `memory.recall` returns string UUIDs (UUIDv5
  of `(project_id, bucket, title)`); the prior integer rowids no longer
  apply. `memory.forget` accepts UUID strings.

### Added

- **`codescout migrate-memories` subcommand** for moving legacy
  `.codescout/embeddings/project.db` content into Qdrant. `--dry-run` previews;
  the active-project banner shows a `⚠ LEGACY INDEX` hint when it detects an
  old file.
- **`CODESCOUT_RERANKER_PROTOCOL=tei|infinity`** env knob for swapping
  between TEI-protocol (default `bge-reranker-v2-m3`) and Infinity-protocol
  (e.g. `jina-rerank-v2`) rerankers without rebuilding.
- **`CODESCOUT_QUERY_PREFIX`** env for asymmetric retrieval models that
  require a query-side prefix (e.g. Nomic, BGE-large).
- **`semantic_search` mode parameter** — `code` (default) excludes markdown
  chunks for implementation queries; `full` includes all indexed content.
- **`call_edges` cache extracted to `.codescout/call_edges.db`** — call-graph
  data is now in its own SQLite file rather than co-housed with the deleted
  chunk storage.
- **Nav-tool eval harness** (`tests/e2e/nav_eval_harness.rs`,
  `tests/fixtures/nav-eval-rust/`). Library-level adversarial eval grading
  action-correctness of `symbols`, `symbol_at`, `references`, and `call_graph`
  on hand-authored Rust ambiguity traps. Run via
  `cargo test --test e2e_tests -- --ignored run_nav_eval`. Verdicts for
  rounds 1-4 under `docs/superpowers/specs/2026-05-15-nav-eval-round-*.md`.
- **Adversarial library-level eval for `edit_code`** — 14 cases across
  replace/insert/remove/rename, graded via composite (return + on-disk content
  + cargo check exit). Shared `eval_common` module factored out of nav-eval.
- **`call_graph` TS same-file fallback (LIMIT-001 Phase A).**
  `CachedResolver::lookup_pos` now falls back to a tree-sitter scan of the
  seed file when both pre-seeded positions and LSP `workspace_symbols` are
  unavailable, rescuing depth-≥2 BFS in LSP-down scenarios. Closes nav-eval
  C-11 (a→b→c→a cycle, depth=5).

### Changed

- **AMD ROCm profile in `docker-compose.yml`.** New `amd` profile alongside
  `cpu` and `gpu`. Dense embedder and cross-encoder reranker run as
  `rocm/llama.cpp:b6652_rocm7.0.0_ubuntu24.04_server` containers with
  `/dev/kfd` + `/dev/dri` passthrough; sparse SPLADE stays on CPU (no llama.cpp
  MLM path). Ports `48081`/`48083`/`48084`/`6334` are profile-agnostic — only
  the underlying container changes. Codescout ships `.env.amd` setting
  `CODESCOUT_EMBEDDER_PROTOCOL=llama-server` and
  `CODESCOUT_RERANKER_PROTOCOL=llama-server`. See
  [`docs/manual/src/concepts/retrieval-stack.md`](docs/manual/src/concepts/retrieval-stack.md)
  → "AMD ROCm profile".
- **Protocol aliases.** `CODESCOUT_EMBEDDER_PROTOCOL` and
  `CODESCOUT_RERANKER_PROTOCOL` now accept `llama-server` (and `llamacpp`,
  `llama_server`) as aliases for the OpenAI/Cohere-compatible shapes, so users
  configuring against llama-server's `/v1/embeddings` and `--reranking`
  endpoints can use the mental model of the backend rather than its wire
  protocol.
- **Binary size 54 MiB → 30 MiB (–44%).** Dropped `ort_sys`, `tokenizers`,
  `hf-hub`, `image`/`ravif` (~22 MiB) by moving `local-embed` out of defaults.
  Dropped `aws_lc_sys` (~2 MiB) by switching `rustls` to the `ring` crypto
  provider. Trimmed `qdrant-client` to `default-features = false, features =
  ["serde"]` to drop a duplicate `reqwest` dep tree.
- **`fs2` → `fs4`** for cross-process file locking (fs2 unmaintained since
  2018).
- **Tool hint strings** updated to current names (`index_project` →
  `index(action='build')`, `Run index_project()` → `Run index(action='build')`).
- **`symbols` `scope="project"`** now filters out stdlib/dependency matches
  whose path is outside the project root (only when scope is strictly
  `Project`, not `All`). Found via nav-eval round 3.
- **`call_graph` BFS** no longer aborts when a non-seed node's resolver
  returns `RecoverableError` — skips that hop and continues, matching the
  existing `lookup_pos` behavior. Found via nav-eval round 3.

### Removed

- `src/embed/index.rs` (~4900 LOC), `src/embed/drift.rs`, `src/embed/bm25.rs`,
  `src/embed/chunker.rs`, `src/embed/local.rs`, `src/embed/remote.rs`.
- `sqlite-vec` and `tantivy` dependencies (still pinned in `[workspace.dependencies]`
  for librarian-mcp, which retains its own sqlite-vec store).
- `percent-encoding` dep (URL handling is fully covered by the `url` crate).

### Fixed

- `semantic_search` now classifies retrieval-stack errors into actionable
  hints (which service is down, how to start it) rather than opaque
  transport errors.
- `memory.delete` (unified-tool path) correctly removes the anchor sidecar
  file alongside the memory entry.
- `create_semantic_anchors` now uses the cross-encoder reranker for anchor
  selection, raising precision.
- `edit_code(replace)` no longer strips preceding `///` doc comments or
  `#[...]` attributes when the new body omits them. The walk-back extension
  introduced for [[2026-03-to-2026-04-tool-misbehaviors:BUG-031]] was unconditional; it now narrows back forward past
  decorator lines when `new_body` does not lead with one. Regression:
  `tests/symbol_lsp.rs::replace_symbol_preserves_doc_when_new_body_has_no_doc_comment`
  and edit-eval R-08 ([[todo-tool-misbehaviors:BUG-055]]).
- Nav-eval runner grades transient LSP `-32801 / content modified` errors as
  SilentWrong (retryable) instead of Panic; the existing retry-on-warmup loop
  now absorbs LSP reindex races.

---
## [0.11.0] — 2026-05-06

### Breaking changes — tool consolidation

- **`replace_symbol`, `insert_code`, `rename_symbol`, `remove_symbol`
  consolidated into `edit_code`** with `action: replace|insert|remove|rename`.
  The four standalone tools are no longer registered. Migration:
    - `replace_symbol(name_path, path, new_body)` → `edit_code(symbol, path, action="replace", body=...)`
    - `insert_code(name_path, path, code, position)` → `edit_code(symbol, path, action="insert", body=..., position=...)`
    - `rename_symbol(name_path, path, new_name)` → `edit_code(symbol, path, action="rename", new_name=...)`
    - `remove_symbol(name_path, path)` → `edit_code(symbol, path, action="remove")`
- **GitHub tools unregistered** (`github_identity`, `github_issue`,
  `github_pr`, `github_file`, `github_repo`). Code remains in `src/tools/github.rs`
  but tools are not exposed to MCP clients. Use the `gh` CLI via `run_command`
  for GitHub operations.

### Added

- **`edit_code`** unified structural-edit tool (consolidates four prior tools).
- **`call_graph`** — transitive caller/callee traversal with `direction` and
  `max_depth` for impact analysis before refactoring.
- **`approve_write`** — session-scoped grant for writes outside the project
  root (e.g. user's home dotfiles).
- **`read_file` source-range gate** — line-range reads that overlap a named
  symbol redirect to `symbols(include_body=true)`. Bypass with `force=true`.
- **JVM pre-warm on activation** for Java/Kotlin projects — the JDTLS / Kotlin
  LSP process starts in the background during `workspace(action="activate")`
  rather than on first symbol query.
- **9 experimental features graduated** to stable docs (`concepts/` from
  `experimental/`): security profiles, diagnostic logging, memory sections
  filter, call_graph, auto-reindex, hybrid search, librarian guide resource,
  artifact_refresh list_stale, augmentation templates.
- **`symbol_at`** + **`references`** added to the prompt's pre-edit
  navigation strategy.

### Changed

- **Librarian-mcp default-on** — the embedded librarian indexer is compiled
  in by default. Runtime registration remains opt-in via `LIBRARIAN_ENABLED=1`
  or `[librarian] enabled = true` in `project.toml`.
- **Librarian tool collapse (16 → 5)** — `artifact`, `artifact_event`,
  `artifact_augment`, `artifact_refresh`, `librarian` cover what 16 individual
  tools did before.
- **`edit_code` rename/replace caller-check hint** appended to success
  responses so the LLM verifies call sites without a separate `references`
  call.

### Fixed

- `edit_code` propagates the caller hint through `format_compact` for large
  rename results (was previously dropped on overflow).
- Stale `replace_symbol` tip in `read_file` blocking error.
- LSP tool enforcement gaps where `symbols` / `references` could be skipped
  in favour of `Read` / `Grep`.

---

## [0.2.2] — 2026-03-11

### Added

- **Hardware-aware embedding model selection** — `onboarding` now picks the best
  available embedding model based on detected hardware (GPU/CPU/Apple Silicon),
  writing the optimal `embedding_model` into `project.toml` automatically.
- **`index_project` progress reporting** — live progress output during indexing
  (files processed, ETA) so long runs are no longer silent.
- **`project_status` trimmed output** — cleaner, more scannable status view with
  memory staleness section (`stale` / `fresh` / `untracked`).
- **Memory staleness detection** — `memory` tool tracks path anchors and semantic
  anchors; `project_status` reports which memories have drifted from their
  source files since last write.
- **Pre-onboarding semantic index gate** — prevents `semantic_search` from
  returning empty results on a freshly cloned project before indexing completes.
- **`language-patterns` shared memory** — curated per-language anti-patterns and
  correct idioms for 7 languages, consulted automatically before code changes.
- **CWD awareness in Agent** — `home_root` tracking so tools resolve relative
  paths correctly when invoked from a subdirectory.
- **LSP `RequestCancelled` retry** — LSP `-32800` errors are now retried
  automatically instead of surfacing as failures.

### Fixed

- **UTF-8 byte-slice crash in onboarding** ([[2026-03-to-2026-04-tool-misbehaviors:BUG-026]]) — preference text was
  sliced at a byte offset that could fall inside a multi-byte character, causing
  a panic. Now uses `char_indices` for safe truncation.
- **Stale `@bg_*` refs** — background command refs that have expired now return
  a `RecoverableError` with a descriptive hint instead of an opaque failure.
- **`.env` accidentally tracked** — added `.env` to `.gitignore`.

---

## [0.2.1] — 2026-03-09

### Fixed

- **`github_file` schema** — `files` array parameter now includes a proper `items`
  schema (`{ path, content }` object with required fields). VS Code and other
  spec-compliant MCP clients rejected the tool with *"tool parameters array type must
  have items"* because JSON Schema requires `items` on every `array` type.

---

## [0.2.0] — 2026-03-09


> **TL;DR:** The project was renamed from `code-explorer` to `codescout`. If you're
> migrating, update your MCP config and any scripts that reference the old binary name.
> [[history|Full story and migration guide →]]

### Breaking changes

- **Binary renamed:** `code-explorer` → `codescout`
- **MCP server ID renamed:** `code-explorer` → `codescout` — update `.mcp.json` or Claude Code settings accordingly
- **Tool renames** (API consistency):

| Old name | New name |
|---|---|
| `get_symbols_overview` | `list_symbols` |
| `find_referencing_symbols` | `find_references` |
| `replace_symbol_body` | `replace_symbol` |
| `insert_before_symbol` + `insert_after_symbol` | `insert_code` (+ `position` param) |
| `execute_shell_command` | `run_command` |
| `create_text_file` | `create_file` |
| `search_for_pattern` | `search_pattern` |
| `search_code` | `semantic_search` |
| `index_stats` | `index_status` |
| `get_current_config` | `get_config` |
| `check_onboarding_performed` | `onboarding` |

- **Tool consolidations** — `insert_before_symbol` + `insert_after_symbol` merged into
  `insert_code(position)`, `is_onboarded` folded into `onboarding(force)`

### Added

#### New tools
- `goto_definition` — LSP-backed jump to symbol definition; auto-discovers libraries
- `hover` — LSP type info and doc comments at a given position
- `insert_code` — insert code before or after a named symbol (replaces the separate
  `insert_before_symbol` / `insert_after_symbol` tools via a `position` parameter)
- `list_libraries` — list all registered external libraries and their index status
- `memory` semantic actions — `remember`, `recall`, `forget`, `refresh_anchors` added
  to the unified `memory` tool for vector-backed episodic memory
- `github_identity`, `github_issue`, `github_pr`, `github_file`, `github_repo` — five
  new GitHub tools backed by the `gh` CLI

> **Note:** `edit_lines` (line-splice editing) and `index_library` (separate library
> index tool) were drafted during this cycle but not shipped. Library indexing is covered
> by `index_project(scope: "lib:<name>")` instead.

#### Library search
- Symbol tools (`list_symbols`, `find_symbol`, `find_references`, `goto_definition`,
  `hover`) and `semantic_search` now accept a `scope` parameter: `"project"` (default),
  `"libraries"`, `"all"`, or `"lib:<name>"` for a specific library
- `LibraryRegistry` — persistent registry; libraries auto-registered via `goto_definition`
  when definitions resolve outside the project
- Manifest discovery auto-registers `Cargo.toml` / `package.json` / `go.mod` paths as
  named libraries

#### Semantic search improvements
- Incremental index: hash-based change detection (git diff → mtime → SHA-256 fallback);
  only changed files are re-indexed
- Semantic drift detection in `index_status` — surfaces files whose content has drifted
  significantly from their indexed embeddings
- sqlite-vec extension replaces hand-rolled Rust cosine loop for distance computation
- AST-aware chunker splits files by symbol boundaries before embedding
- `local-embed` feature flag: fastembed-rs LocalEmbedder for CPU-only inference,
  no Ollama required
- CPU fallback: automatically switches to local model when Ollama is unreachable
- Concurrent embedding with single-transaction writes for faster indexing
- `.cjs` and `.mjs` files now indexed as JavaScript

#### Progressive disclosure
- `OutputGuard` module enforces two output modes across all list/search tools:
  - **Exploring** (default): compact, capped at 200 items, overflow hint included
  - **Focused**: full detail with `detail_level: "full"` + `offset`/`limit` pagination
- `read_file` capped at 200 lines in exploring mode; explicit `start_line`/`end_line`
  bypasses the cap
- `next_offset` field in overflow JSON for seamless pagination

#### Robustness & DX
- Recoverable errors (`RecoverableError`) return `isError: false` with a `hint` field —
  sibling parallel tool calls are not aborted when one tool returns an expected error
- Dynamic server instructions injected into the MCP `initialize` response so Claude
  sees guidance before the first tool call
- `system_prompt` field in `.codescout/project.toml` for project-specific guidance
- Auto-detect project root from the server's working directory on startup
- Configurable per-language LSP init timeout via `lsp_init_timeout_secs`
- `text_sweep` helper: after `rename_symbol`, scans for residual textual occurrences
  (comments, strings, docs) that LSP rename cannot reach
- JetBrains official `kotlin-lsp` replaces community `kotlin-language-server`
- TSX/JSX LSP support via `typescript-language-server`
- tree-sitter support for Java, Kotlin, and TSX
- E2E test fixture projects with TOML-driven data harness
- Windows support: path separators, home directory in security checks, cmd.exe shell

#### Security
- Path sandboxing: all reads/writes validated against project root
- Tool category access controls (read, write, git, index, shell) configurable per-project
- Platform-specific deny-list (SSH keys, `/etc/passwd`, Windows credential stores)

### Changed

- `read_file` now rejects source code files (`.rs`, `.py`, `.ts`, etc.) — forces use of
  symbol tools; pass `start_line`/`end_line` only on non-source files
- `onboarding` redesigned: produces richer project context and memory-creation guidance
- Tool count: 33 → 30 (consolidation of insert tools, removal of git_log/git_diff)
- Default embedding model: `ollama:mxbai-embed-large`

### Removed
- `git_log` tool — use `run_command` with `git log` for file history
- `git_diff` tool — use `run_command` with `git diff` for diffs
- `replace_content` tool — superseded by `replace_symbol` and `edit_lines`

### Fixed
- Ghost blank lines in `replace_symbol` and `insert_code` when replacement body contains
  a trailing newline (`.push(body)` → `.extend(body.lines())`)
- `write_lines` empty-output guard: no longer writes `"\n"` when result is empty
- 1-indexed line numbers in all symbol/AST tool outputs (`start_line`, `end_line`)
- Concurrent `semantic_search` deadlock when multiple calls hit a cold LSP simultaneously
- LSP thundering-herd race condition on cold start (watch-channel barrier)
- LSP deadlock in waiter-retry path and excessive lock hold during shutdown
- Graceful LSP shutdown prevents orphaned language server processes
- `search_pattern` returns `RecoverableError` for invalid regex (not a hard error)
- Char-safe truncation in drift snippets (prevented panic on multibyte Unicode)
- HTTP timeout wired through to embedding client
- Hidden directories (`.worktrees`, `.claude`) excluded from all file walkers
- `git_blame` reads committed content correctly; better error for dirty files
- `SecuritySection::default()` now enables write/git/indexing tools (was too restrictive)

---

## [0.1.0] — 2026-02-25

### Added

#### Core MCP server
- Rust MCP server (`rmcp` 0.1) with 29 tools across 8 categories
- Stdio and HTTP/SSE dual transport — stdio for Claude Code, HTTP for multi-session use
- Library + binary split (`src/lib.rs`) enabling integration tests and external use
- Release profile: `opt-level 3`, thin LTO, symbol stripping

#### File tools (3)
- `read_file` — read files with optional line range
- `list_dir` — directory listing, recursive mode
- `search_for_pattern` — regex search across project files

#### Workflow tools (3)
- `execute_shell_command` — run shell commands in project root
- `create_text_file` — create or overwrite files
- `find_file` — glob pattern file discovery

#### Symbol tools — LSP-backed (7)
- `get_symbols_overview` — hierarchical symbol tree for a file or directory
- `find_symbol` — workspace-wide symbol search by name pattern
- `find_referencing_symbols` — find all usages of a symbol
- `rename_symbol` — rename across the whole workspace
- `replace_symbol_body` — replace the body of a symbol
- `insert_before_symbol` / `insert_after_symbol` — precise code insertion
- JSON-RPC 2.0 LSP client with async stdio transport, 30s timeout, crash recovery
- Language server configs for 9 languages: Rust, Python, TypeScript/JS, Go, Java,
  Kotlin, C/C++, C#, Ruby

#### AST tools — tree-sitter offline (2)
- `list_functions` — extract all function/method signatures
- `extract_docstrings` — extract doc comments with associated symbol names
- **Rust** (`tree-sitter-rust`): functions, structs, enums, traits, impl methods,
  modules, constants — `///` and `//!` doc comments
- **Python** (`tree-sitter-python`): functions, classes, methods, decorated definitions
  — triple-quoted docstrings
- **Go** (`tree-sitter-go`): functions, methods with receiver type, structs, interfaces
  — `//` and `/* */` comments
- **TypeScript** (`tree-sitter-typescript`): functions, classes, interfaces, enums,
  type aliases, export statements — JSDoc `/** */`
- **TSX** (`tree-sitter-typescript` LANGUAGE_TSX): full JSX grammar — same extraction
  as TypeScript
- **Java** (`tree-sitter-java`): classes, interfaces, enums, records, methods,
  constructors, fields, enum constants — Javadoc `/** */`
- **Kotlin** (`tree-sitter-kotlin-ng`): classes, objects, functions, properties, enums,
  companion objects, type aliases, enum entries — KDoc `/** */`

#### Git tools (3)
- `git_blame` — per-line blame with commit SHA, author, timestamp
- `git_log` — file commit history
- `git_diff` — working tree or commit-range diff

#### Semantic search tools (3)
- `search_code` — vector similarity search over indexed codebase
- `index_project` — build/update embedding index (chunked, content-hashed)
- `index_status` — show index stats and coverage

#### Memory tools (4)
- `write_memory` — store named notes per project
- `read_memory` — retrieve a note by topic
- `list_memories` — list all stored topics
- `delete_memory` — remove a note

#### Config tools (2)
- `activate_project` — switch active project root
- `get_current_config` — show config and project root

#### Onboarding tools (2)
- `onboarding` — project discovery: detect languages, structure, create config
- `check_onboarding_performed` — check if onboarding has run

### Infrastructure
- `.mcp.json` — Claude Code MCP config for using codescout on its own source
- 141 tests: 136 unit + 5 end-to-end integration tests
- Integration tests cover: read→search→replace, AST analysis, memory+config roundtrip,
  git history creation, onboarding+explore


## [0.10.0] — 2026-05-01

### Breaking changes — tool surface compression (L3)

| Old name | New name |
|----------|----------|
| `find_symbol`, `list_symbols` | `symbols` |
| `find_references` | `references` |
| `goto_definition`, `hover` | `symbol_at(fields: ["def", "hover"])` |
| `list_dir`, `find_file` | `tree` |
| `activate_project`, `project_status` | `workspace(action: activate / status / list_projects)` |
| `list_libraries`, `register_library` | `library(action: list / register)` |
| `index_project`, `index_status` | `index(action: build / status)` |

Added: `call_graph` stub (implementation tracked in item A).

---
