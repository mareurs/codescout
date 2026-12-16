# Checked citations of another repository (`[[repo/key]]`)

Date: 2026-12-15. Status: design, for approval. Bug: `docs/boxes/quality/bugs/2026-12-14-a-box-entry-cannot-refer-to-a-file-or-an-entry-of-another.md` (option b, decided by the operator on 2026-12-15).

## Intent

A box entry cites an entry, a collection or a box of another repository as `[[repo/key]]` or `[[repo/key:TOKEN]]`. `box check` says whether the citation points at something that exists. The first use is the plan to bring the skills of `claude-plugins` next to the prompt text of this repository, with one graph and one drift check.

## What exists (read in the code, 2026-12-15)

- The grammar parses the form: `identity/grammar.rs` `Reference::{File, Entry}` carries `repo: Option<RepoName>`.
- The derived index stores one `edge` row of kind `cross_repo` per such citation, with `target_repo`, `target_key` and `target_token` as written (`derived/build.rs`). `Resolution::CrossRepo` does not look the key up (`identity/index.rs`), so the edge is neither resolved nor unresolved (`derived/query.rs` `UNRESOLVED_KINDS`).
- `link_scan` reports a `cross_repo` count as a finding class, and `doctor` at scope `umbrella` reads the derived index of each umbrella member through `open_fresh` (`doctor/population.rs`).
- `box check` reads no citation at all (`cli/boxes/check.rs`: no `cross_repo`, `unknown_key` or `citation`). This, and not a missing edge, is the gap of the bug.
- `open_fresh` (`derived/reader.rs:82`) brings an index up to date and builds a cold one (12 to 26 s). It writes the derived index of the repository it opens. No function opens an index without writing.
- The index records the repository name and the commit it was built at (`schema.rs` `checkout.repo_name`, `checkout.commit_sha`).

## Goals

- `box check` reports, for each citation of a repository other than this one in the live entries of the checked collection: ok (not listed), a finding, or a note.
- All three kinds of target work: an entry (by its key), a collection (by its readme key, the path joined by `-`, nested ones included) and a box (by its folder key). Each is a document with a key in the index of its repository. `[[repo/key:TOKEN]]` also needs the token in that document.
- Resolution is read-only: no write, no lock and no refresh in the other repository, its index included.

## Non-goals

- Anchors on a file of another repository, and a CLI form to read another repository (`--repo <name>`): deferred.
- Storing a resolved cross-repo edge. The index of this repository keeps the edge as written, so it does not depend on the state of another repository.
- Changing `doctor`, `link_scan` or the grammar.
- Any write into another repository (hold T-45).

## Approaches considered

1. Resolve at check time from the other repository's derived index, without writing (chosen by the operator).
2. The same, through `open_fresh`, as `doctor` does. It is current, but it writes the other repository's cache and may build a cold index for 12 to 26 s. Rejected by the operator: read-only.
3. Read the target's `docs/boxes/` files. It needs no index but repeats the rules of keys and tokens. Rejected: a second way to derive a key.

Alternative to resolving at check time: store the resolution in the index at build time. Rejected: it makes this index depend on another repository, and the digest of its inputs would have to include the other repository's state.

## Design

**The citations.** `box check` reads the text of each live entry of the checked collection (not archived, status class not terminal, as `ref_findings`) and takes the citations with `grammar::extract(text)`, as `outside_evidence` reads the same files. A citation is foreign when its `repo` is set and is not the name of this repository (`repo_name::read`). It needs no derived index of this repository, and it gives the line. A collection with no foreign citation reads no other repository.

**Reading a foreign index: `foreign::open(git_root)`** (new file `src/librarian/derived/foreign.rs`). It opens `<git_root>/.codescout/derived.db` through the URI `file:<path>?immutable=1` with `SQLITE_OPEN_READ_ONLY | SQLITE_OPEN_URI | SQLITE_OPEN_NO_MUTEX`. It does not call `schema::open` (that creates the file, switches it to WAL and may empty an index of an older schema) and does not use `mode=ro`. Probe of 2026-12-15, SQLite 3.55: `mode=ro` on a WAL index created `d.db-shm` and `d.db-wal` beside it and failed in a read-only directory; `immutable=1` created nothing, changed no file and worked in a read-only directory. `immutable=1` reads the main file only, so rows still in the WAL are not seen: the view can be older than the index, and its `checkout.commit_sha` says which commit it holds. A file that is absent, is not a regular file, has another `user_version` than `SCHEMA_VERSION`, or fails to read (a checkpoint in progress) is `NotServed` with a reason that names no path.

**Finding the repository.** A repository is named by the `name` of its `.codescout/repo.toml` (`repo_name::read`). A repository with no committed `repo.toml` is named `repo` by the index (`repo_name_of`), so it cannot be cited. For a name `R`, in order:
1. the members of the umbrella of this checkout (`current_project::resolve` gives the umbrella name; `WorkspaceConfig.umbrellas` gives its members) whose name is `R`;
2. any other checkout named `R` under the scan folders (`scan_roots_for`: the folder that holds this repository, each `[[roots]]` path, the folder that holds each umbrella member), through a new `checkouts::find_named`. `checkouts::scan` is not used: it compares root commits with this repository and finds clones of it.
A checkout is found when it holds `.codescout/project.toml` or is a git root with a `.codescout/repo.toml`. A linked worktree maps to its main checkout (`current_project::linked_checkout`), and a citing linked worktree scans from its main checkout. The first umbrella member whose index is served answers. The scan runs only when no umbrella member is served (a member that is found and not served still lets it run, so a served clone elsewhere can answer); its checkouts come after the members. With none served, the answer is `NotServed` for the first candidate. A scan that was bounded only by the depth limit and found nothing is exhaustive (`NoRepo`); a scan stopped by its directory limit or its deadline with nothing found is a `NotServed` note.

**`foreign::lookup(index, key, token)`** returns `Found`, `NoKey`, `AmbiguousKey` (the `problem` table holds a `duplicate_key` for the key, or two `document` rows carry it), `NoToken`, `AmbiguousToken`. It reads `document."key"` and, for a token, `entry(rel_path, token)`. A token `[[repo/key:TOKEN]]` resolves as at home: the document that holds the key, or any document whose `owner_key` is that key; two or more candidates are `AmbiguousToken`. A box, a collection and an entry are each a `document` with a key.

**Freshness.** An index older than the repository can miss a key made since. `NoKey`, `NoToken`, `AmbiguousKey` and `AmbiguousToken` are a finding only when `checkout.commit_sha` equals the `HEAD` of that checkout (a read of the ref, no write; `Verdict` carries `at`, `head` and `current`, for the ambiguous answers too, so a collision that the target fixed after its index was built is no finding). Otherwise they are a note that names both commits (`HEAD is unreadable` when the ref cannot be read). A missing or ambiguous answer is confirmed by a second read. A key of a file the other repository has written and not committed is not seen; the finding says "at commit <sha>".

**In `box check`** (`cli/boxes/check.rs`): a new `Findings.cross_repo: Vec<String>` (a finding, in `is_empty`, in the text and in both JSON objects, as `layout`). Notes go to `Findings.notes` and do not change the exit code.
- finding: the repository named in no umbrella member and no scan folder (`NoRepo`); a key or token that the index at `HEAD` does not hold; a key or token that two documents hold in an index at `HEAD`. One line: `<entry path>:<line>: [[repo/key]] <what>`; an identical line (one citation written twice on a line) is printed once.
- note, one line per repository: `NotServed`, and a missing or ambiguous answer in an index older than `HEAD`. Text: `N citations of <repo> not checked: <reason>`.

**The workspace file.** The CLI reads the path the server reads (`LibrarianEnv::workspace_from_env`: `LIBRARIAN_WORKSPACE`, an empty value being the empty path, which no file answers), else `workspace::default_config_path()`, through `workspace::load`. It never calls `librarian::load_workspace_config` (that may create the default file). A file that exists and cannot be read, or an explicit path with no file, gives an empty configuration and a note; an absent default file gives no note, because a machine with no umbrella is normal.

## Constraints

- Agent-facing text states the current behaviour only, with no history.
- One resolve and one `foreign::open` per repository per check, not per citation, plus a second read for each missing or ambiguous answer.
- `box check` makes no network call and takes no lock outside this repository.

## Costs against the iron law

- Simplicity (A): a second opener (`foreign::open`) beside `open_fresh`. Worth it: the first read-only open, and the named scenario is that a check must not change another repository.
- Token economy (D): a note is one line per repository.
- Lenient (F): a repository that is not served is a note, not a refusal.
