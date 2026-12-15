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

**`open_existing(git_root)`** (new, `derived/reader.rs`, beside `open_fresh`). It opens `<git_root>/.codescout/derived.db` read-only, takes no lock, never creates the file and never refreshes. It refuses a newer schema as `open_fresh` does. It returns the connection with `repo_name` and `commit_sha` of the `checkout` row. A missing file, a repository that has not opted in and a file it cannot read are three `NotServed` answers, each with a reason.

**Finding the repository.** For a name `R`, in order:
1. the members of the current umbrella whose repository name is `R`;
2. a checkout that `identity/checkouts.rs` `scan` finds by name.
A linked worktree of the same repository resolves to its main checkout. A candidate counts only when `checkout.repo_name` in its index equals `R`. The first candidate that is served answers.

**`foreign::lookup(roots, repo, key, token)`** (new, `derived/foreign.rs`) returns `Found`, `NoRepo` (no candidate), `NotServed(reason)`, `NoKey { at: commit }`, `AmbiguousKey`, `NoToken { at: commit }`. It reads the `document` rows for `key`, and the document's entry tokens for `token`.

**Freshness.** An index older than the repository's `HEAD` can miss a key made since. `NoKey` and `NoToken` are a finding only when `commit_sha` equals the `HEAD` of that checkout (a ref read, no write). Otherwise they are a note that names both commits. Uncommitted files of the other repository are not seen; the finding text says "at commit <sha>".

**In `box check`** (`cli/boxes/check.rs`), the citations come from the `cross_repo` edges of this repository's index whose citing document is in the checked collection (`query::cross_repo_cites`). Rows:
- finding: `NoRepo`, `NoKey`, `NoToken` at the same commit, `AmbiguousKey`. Text names the citation and the document that holds it. `NoRepo` says where it looked (umbrella, then beside this checkout).
- note, one line per repository, not per citation: `NotServed`, and `NoKey` or `NoToken` in an older index. Text: "N citations of <repo> not checked: <reason>".
A note does not change the exit status; a finding does, as the other `Findings` fields.

## Constraints

- Agent-facing text states the current behaviour only, with no history.
- One `open_existing` call per repository per check, not per citation.
- `box check` makes no network call and takes no lock outside this repository.

## Left to the builder (verify before use)

- How the CLI reads the umbrella: `doctor/scope.rs` `umbrella_member_roots` and `tools/scope.rs` `members_of` take a `ToolContext` or a `WorkspaceConfig`; `check.rs` has neither. Find the shortest loader of `workspace.toml` that the CLI already calls, and reuse it. Do not add a second loader.
- The `document` and entry-token tables a lookup reads (`derived/schema.rs`; `UndefinedToken` in `identity/index.rs` shows that tokens are indexed).
- Test fixtures: two git repositories with opted-in, built indexes (`derived/testkit.rs`), one a member of an umbrella, one found by `scan`.
- Update the bug 2026-12-14: its claim that a `[[repo/key]]` citation "writes no edge" is wrong (the index writes a `cross_repo` edge); the gap is that `box check` reads none.

## Costs against the iron law

- Simplicity (A): a second opener beside `open_fresh`. Worth it: the first read-only open, and the named scenario is that a check must not change another repository.
- Token economy (D): a note is one line per repository.
- Lenient (F): a repository that is not served is a note, not a refusal.
