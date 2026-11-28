---
id: 5606ab6e35618aea
kind: bug
status: fixed
title: 'BUG: run_command passes the command to `sh -c` verbatim, so backticks in a commit message are substituted — and the diagnostic names the wrong cause'
owners:
- marius
tags:
- run_command
- shell
- misleading-error
- commit-workflow
- repair-and-continue
closed: 2026-08-19
opened: 2026-08-16
owner: marius
related:
- '2026-05-19-run-command-eval-backtick-eof.md'
- '2026-08-19-run-command-rewrites-pipes-inside-heredoc-content.md'
severity: medium
---

# BUG: `run_command` passes the command to `sh -c` verbatim, so backticks in a quoted commit message are substituted — and the diagnostic names the wrong cause

## Summary

`run_command` wraps its input as `sh -c "$cmd"` (`src/platform/unix.rs:65`). A command of
the shape `git commit -m "…"` whose message contains backticks — the normal shape of a
commit message in this repo, where the house style cites symbols and paths in backticks —
has those backticks evaluated as **command substitution** before `git` ever runs.

The failure does not say so. It surfaces as three unrelated shell errors and a fourth,
actively misleading one.

## Symptom (Effect)

Observed 2026-08-16 while committing the `GF-N` tracker. The command was a normal
conventional-commit message citing `is_unbounded_lhs`, `UNBOUNDED_PREFIXES` and
`self.call(...).await?` in backticks:

```
exit_code: 126
Usage: grep [OPTION]... PATTERNS [FILE]...
Try 'grep --help' for more information.
sh: command substitution: line 1: syntax error near unexpected token `...'
sh: line 1: `self.call(...).await?'
sh: line 1: ?: command not found
sh: line 1: /usr/bin/git: Argument list too long
```

Four errors, none of which is *"your commit message contained backticks and the shell
substituted them."* The reader must reconstruct that from `sh: command substitution:`
buried in the middle.

**The last line is the actively harmful one.** `Argument list too long` is a plausible,
self-consistent explanation on its own — the message *was* long — and acting on it means
shortening the commit body, which fixes nothing and loses content. That is the
misleading-diagnostic class this repo already treats as a defect in its own right (cf.
`docs/issues/archive/2026-06-04-edit-file-old-string-miss-no-closest-match.md`: a bare
"not found" is a defect *because the tool holds the information needed to help*).

## Reproduction

```bash
run_command(command: 'git commit -m "fix: teach `my_fn` the new shape"')
```

The backticked `my_fn` is executed as a command. With unbalanced backticks the shell
reports `unexpected EOF while looking for matching \``; with balanced ones it silently
substitutes, which is worse — the commit may succeed with a mangled message.

Minimal, non-mutating probe:

```bash
run_command(command: 'echo "a `date` b"')      # substitutes
run_command(command: "echo 'a \`date\` b'")    # literal
```

## Environment

- Linux, `sh -c` wrapper (`src/platform/unix.rs:65`)
- codescout MCP server, release build, any client
- Reproduced live during commit of `92fee6a5`

## Root cause

Two independent contributors:

1. **No shape analysis on the command string.** `run_command` hands the string to the
   shell unexamined. Backticks inside a `-m` / `--message` argument are, in practice,
   never intended as substitution — but nothing looks.
2. **The house style manufactures the trap.** This project's commit convention (memory
   `conventions`) asks for symbol and path citations, and effectively every commit in the
   repo uses backticks for them. The single most common multi-line `run_command` in this
   workflow is the one most likely to contain the hazard.

`shell_tokens` already exists in `src/util/path_security.rs` and is used by
`is_unbounded_lhs` to reason about command shape — the substrate for detection is present
and already trusted for gating decisions.

## Evidence

- Live failure above, exit 126, during this session.
- `docs/issues/archive/2026-05-19-run-command-eval-backtick-eof.md` § Hypotheses tried #4
  is still **deferred**: *"an earlier `run_command` call wrapped its command in a way that
  bash saw an unbalanced backtick … need to identify the originating call."* This incident
  is a live instance of that mechanism, though not necessarily the one that produced the
  buffer bytes in that report (that error string contained `eval:`, which codescout's
  wrapper never emits — so treat the link as plausible, not established).

## Hypotheses tried

1. **Hypothesis:** the message really was too long (`Argument list too long`).
   **Test:** re-sent byte-identical content via `git commit -F <file>`.
   **Verdict:** rejected — committed cleanly as `92fee6a5`. The length was never the
   problem; the substitution expanded the argv.

## Fix

**The diagnostic half is implemented; the detection gate is deliberately not.** The bug
offered the gate as the main proposal and the diagnostic as a *"cheaper alternative worth
measuring first"* — that alternative is what shipped, because it needs no
false-positive estimate and closes the actively-harmful half on its own.

`substitution_diagnostic(command, stderr)` in `src/tools/run_command/output.rs` returns a
one-line cause when the shell reports a substitution failure. Three properties, each
chosen against a way this could have gone wrong:

- **Anchored on the shell's own marker** (`command substitution:` in stderr), not on
  command shape. A command that genuinely wanted substitution and got it emits no marker,
  so this cannot fire on working substitution — which is exactly the false-positive risk
  that made the gate need measuring first.
- **Only claims a cause it can point at.** The command must also contain a backtick or
  `$(`; the marker alone (from a nested script or alias) yields nothing, because naming a
  cause not visible in the caller's own string is a guess.
- **Disowns the misleading line.** When `Argument list too long` co-occurs, the message
  says it is a CONSEQUENCE, not the cause. That line is the actual damage in the reported
  incident: plausible, self-consistent, and wrong, and acting on it means shortening the
  commit body for no benefit.

No repair is attempted, per the bug's own reasoning and
`docs/boxes/knowledge/adr/2026-11-23-a-tool-repairs-an-input-with-one-correct-reading-runs-it-and.md` — a commit is a write, and a
write never has its target guessed.

**Attached so it actually arrives.** The value rides on `result["shell_cause"]`, computed
*before* the buffer/summarise branch (one arm moves `raw_stderr` into the response) and
attached on **both** exit paths, including the `buffer_only` early return. `format_run_command`
appends it after all branch logic, in the same position and for the same reason as
`timeout_hint`: `format_compact` is what `call_content` renders, and a field that function
does not read reaches nobody — the defect filed as
`docs/issues/archive/2026-08-17-allocate-outcome-frontmatter-max-dropped-at-the-mcp-boundary.md`
(fixed `4cdafd9a`, archived).

### The detection gate — added 2026-08-19, after the measurement

`commit_message_backtick_hazard(command)` in `src/util/path_security.rs`, beside
`is_unbounded_lhs` exactly as § Resume asked. Returns the backticked text the shell would
evaluate, or `None`. Wired at **step 2.6** of `run_command_inner` — with the other policy
gates, not ahead of them, because a command blocked for any other reason is blocked
whatever its message says, and answering "backtick" first would change what every other
refusal reads as. That is the ordering rule step 4.3 had to learn across two CI rounds.

Three decisions, each settled by the corpus measurement above rather than argued:

- **Heredoc bodies are stripped first**, reusing the existing `strip_heredoc_bodies`. 283
  of 291 protect their message this way; inspecting the raw string would reject them all.
- **Only the message-flag shape is examined** (`-m`, `-am`, `-a -m`, `--message`,
  `--message=`). Backticks in a commit message are never intended as substitution (0 of
  291), but elsewhere on a command line they may be, so the gate does not look there.
- **Single-quoted and backslash-escaped backticks are ignored.** Both are protections the
  shell honours, and the escaped form is already the corpus's manual workaround — flagging
  it would punish the fix.

The refusal is a `RecoverableError` naming the offending text and pointing at the safe
convention (quoted heredoc + `git commit -F`), which 97% of this repo's backtick-bearing
commits already use. `acknowledge_risk=true` bypasses it, as with every sibling gate. No
repair is attempted — a commit is a write, and a write never has its target guessed
(`docs/boxes/knowledge/adr/2026-11-23-a-tool-repairs-an-input-with-one-correct-reading-runs-it-and.md`).

**Status `fixed`.** The silent half is closed: a message whose backticks *parse* is now
refused before `git` runs instead of being mangled with no signal. Substitution itself is
unchanged elsewhere, deliberately — outside a commit message it may be what the caller
meant.
## Tests added

Nine tests. Seven pin the predicate in `src/util/path_security.rs`, two pin the wiring in
`src/tools/run_command/tests.rs` — because a value computed correctly and never reached is
this subsystem's own recorded failure mode
(`docs/issues/archive/2026-08-17-allocate-outcome-frontmatter-max-dropped-at-the-mcp-boundary.md`).

**Every fixture is a shape taken from `usage.db`, not invented** — including the exact
command that produced `da5176d5`.

Mutations applied and the **observed** result, not a coverage argument:

| # | Mutation | Observed |
|---|---|---|
| M1 | drop `strip_heredoc_bodies` | heredoc-body test FAILS |
| M2 | drop backslash-escape handling | escaped-backtick test FAILS |
| M3 | drop single-quote tracking | single-quoted test FAILS |
| M4 | drop the message-flag scope check | scope-control test FAILS |
| M5 | disable the step 2.6 call site | **both** wiring tests FAIL |

Zero survivors, and each of M1–M4 killed exactly one fixture, so every decision is
independently pinned rather than jointly.

**M5's failure output reproduced the historical defect live.** With the gate disabled the
acknowledge-risk fixture printed `git commit -m cites  here` — the double space where
`` `true` `` had been. That is `da5176d5`'s signature character-for-character, produced by
a test rather than inferred from one.

**One honest correction the mutations forced.** `commit_backtick_gate_ignores_a_quoted_heredoc_message`
SURVIVED M1: its fixture uses `-F`, so the scope test returns before stripping matters. Its
doc comment claimed to guard heredoc stripping and did not. Reworded to say what it
actually is — the `-F` scope control — with stripping pinned by its sibling.

Gate: fmt, clippy `--all-targets -D warnings`, `cargo test` 4256 passed / 45 ignored
(+9 from 4247).
## Workarounds

- `git commit -F <path>` with the message written via a quoted heredoc (`<<'EOF'`, quoted
  delimiter suppresses all expansion). This is what unblocked `92fee6a5`.
- Single-quote the whole `-m` argument.

## Corpus measurement — 2026-08-19 (the gate's pre-registered blocker, discharged)

Ran the measurement this file demanded before any gate could be designed: *"measure how
often a `git commit -m` in the corpus legitimately wants substitution (expected: never)"*.
Source: `.codescout/usage.db`, `tool_calls.input_json`, 9,790 `run_command` calls.

| Population | n |
|---|---:|
| `run_command` calls total | 9,790 |
| …containing `git commit` | 748 |
| …of those, containing a backtick | **291** |
| …of the 291, using a heredoc (`<<`) | 283 (97.3%) |
| …of the 291, using `commit -F` | 122 |
| …of the 291, in the exposed shape (`commit -m`, no heredoc) | **2** |
| …legitimately wanting substitution | **0** |

**The answer to the pre-registered question is "never", as expected** — zero of 291 wanted
substitution. Backtick contents are markdown citations: field names (`extra`, `kind`,
`id:`), tool names (`symbols`, `append_entry`), status values (`fixed`, `mitigated`), and
commands quoted as prose (`cargo rb`, `git status`).

**But the naive gate would still have been wrong, and this is the design finding.** The
risk is not false-positive *intent*, it is false-positive **exposure**: 283 of the 291 put
their backticks inside a heredoc, where the shell never evaluates them. A gate that refuses
"`git commit` containing a backtick" would reject 289 correct commands to catch 2. It must
fire only on a backtick in **shell-evaluated position** — outside single quotes, outside a
quoted heredoc, not backslash-escaped. `posix_tokenize` in `src/util/path_security.rs`
already does quote-aware tokenization and is already trusted for gating.

**The harm is confirmed in permanent history, not hypothetical.** Of the two exposed calls:

- One had its backticks **backslash-escaped** by the author (`` \` ``) — the workaround
  already in use, and evidence the trap is known.
- The other, `tool_calls.id` 31292, wrote `` per memory `conventions` § Environment-Agnostic
  Tuning `` and committed as `da5176d5`. That commit's message, line 35, reads:

  > model rather than a default, per memory  § Environment-Agnostic Tuning.

  **`conventions` is gone**, leaving the double space where the substitution returned empty.
  The shell ran `conventions`, found no such command, spliced in nothing. `outcome` was
  recorded `success` and no diagnostic fired, because none could: this is the silent-mangle
  half the *Fix* section names as the one the shipped diagnostic is blind to by
  construction. It is still in the history and cannot be corrected without a rewrite.

**Frequency, stated honestly:** 1 confirmed mangle in 9,790 calls. Low, and the reason is
that the house convention (heredoc to a file, then `commit -F`) is already immune — that
convention, not the tool, is what has been preventing this. The gate's value is that it
stops depending on every author knowing the convention, and its remedy hint writes itself,
because the safe pattern is already what 97% of the corpus does.
## Resume

**Nothing outstanding.** The diagnostic shipped first; the measurement discharged the
gate's blocker (§ *Corpus measurement*); the gate is built, wired and mutation-checked
(§ *Fix*, § *Tests added*).

One boundary worth knowing rather than fixing: the gate is scoped to the commit-message
shape, so a backtick the shell evaluates elsewhere on a command line is still evaluated —
which is correct, since there it may be deliberate. If that ever needs narrowing, the
measurement to run first is the same one: of the 103 backtick-bearing `run_command` calls
that are NOT `git commit`, how many wanted substitution.

Two notes for whoever takes it:

- It belongs beside `is_unbounded_lhs` in `src/util/path_security.rs`, not in a new module.
  `run_command`'s IL-3 gate already does this class of command-shape analysis, and
  `shell_tokens` is already trusted for gating decisions.
- The gate would catch the case this fix cannot: a message whose backticks **parse** as a
  command, so the shell substitutes successfully and silently mangles the commit body with
  no marker in stderr and no error at all. That is the more dangerous half and the
  diagnostic is blind to it by construction.
## References

- `src/platform/unix.rs:65` — the `sh -c "$cmd"` wrapper
- `src/util/path_security.rs` — `shell_tokens`, `is_unbounded_lhs`
- `docs/issues/archive/2026-05-19-run-command-eval-backtick-eof.md` — deferred hypothesis #4
- `docs/boxes/knowledge/adr/2026-11-23-a-tool-repairs-an-input-with-one-correct-reading-runs-it-and.md` — why not auto-repair
- `docs/trackers/archive/2026-08-16-iron-law-gate-firing-audit.md` — the sibling audit of `run_command` gate shape

## Fix provenance

This bug was closed in two commits, because the diagnostic shipped before the gate's
blocking measurement had been run.

**The diagnostic** — names the cause when substitution *fails*:

- **SHA:** `4c47760a` (`experiments`) — positional; does not survive a rebase of `experiments`.
- **patch-id:** `c078a8a7c18c0446ced9e2325c333b2bbd2c4a79` — content hash of the diff; survives rebase and cherry-pick.

**The detection gate** — closes the silent half, 2026-08-19:

- **SHA:** `26de395c` (`experiments`) — positional; does not survive a rebase of `experiments`.
- **patch-id:** `8e8636d21dd27f1b3860c519ba0f852c1c45cadc` — content hash of the diff; survives rebase and cherry-pick.

The first was recovered 2026-08-19 by pickaxe —
`git log -S 'substitution_diagnostic' -- src/tools/run_command/output.rs` — because the
*Fix* section recorded only "Fix SHA: this commit", which names nothing once the file is
read on its own. Same defect class as the three recovered in `c420e2df`; recorded here so
it is not a fourth.

If a SHA stops resolving, recover by patch-id. Use redirects, not pipes: Iron Law 3 blocks
an unbounded `git log -p` piped to a trimmer.

```
git log --all -p > /tmp/all.patch
git patch-id --stable < /tmp/all.patch > /tmp/patch-ids.txt
grep 8e8636d21dd2 /tmp/patch-ids.txt
```

Each hit is `<patch-id> <commit>`. Several hits mean the change exists on several branches
(cherry-pick) and any of them is the fix.

## Relations

**Relates:** [[2026-08-16-iron-law-gate-firing-audit]]
