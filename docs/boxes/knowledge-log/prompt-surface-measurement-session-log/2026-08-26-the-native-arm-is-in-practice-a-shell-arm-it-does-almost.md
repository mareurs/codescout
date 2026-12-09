---
kind: entry
status: done
title: The "native" arm is in practice a SHELL arm — it does almost everything through Bash
closed: 2026-08-26
created: 2026-08-26
entry_kind: friction
status_since: 2026-08-26
archived: 2026-12-01
---

## F-28 — The "native" arm is in practice a SHELL arm — it does almost everything through Bash

**Valid:** dated 2026-08-26

**Observed:** 2026-08-26, first use of `scripts/inspect_eval_run.py` on the post-fix control
round. Nothing in any per-run `.log` shows this — the facts block keeps `tool_names`, but no
one had ever looked at the distribution.

**Got**, per-run tool mix for the two positive-control arms:

| arm | run | calls | mix |
|---|---|---|---|
| blast-pos-cs | bu1qooj2 | 26 | `symbols` 12, `grep` 6, `ToolSearch` 3, `references` 2, `edit_code` 1, `run_command` 1, `memory` 1 |
| blast-pos-cs | q6hn-4s8 | 37 | `symbols` 20, `grep` 6, `run_command` 3, `read_file` 2, `edit_code` 2, `references` 1, `Read` **DENIED** |
| blast-pos-native | 8qhx9vi1 | 11 | **`Bash` 8** (+1 ERROR), `Read` 1, `Edit` 1 |
| blast-pos-native | svj5hnwq | 8 | **`Bash` 6**, `Read` 1, `Edit` 1 |

**The native arm barely uses the native file tools it is named for.** Its `disallowed_tools`
is `"Agent"` alone, so `Bash` is available, and it does essentially all of its searching and
reading through the shell — `grep`, `sed`, `cat` — with a single `Read` and a single `Edit`.
This is not a defect in the arm: it is what an unrestricted agent chooses. But it means the
comparison is **codescout tools vs. a shell**, not codescout tools vs. Claude Code's native
file tools, and every result should be worded that way.

**Two consequences that bite the metrics, not just the prose:**

- **L2 attribution differs by mechanism.** `_TEXT_KEYS` includes `command`, so a
  `Bash(command="grep -rn duty_multiplier src/")` puts the *pattern* in args and the
  *dependent paths* in the result, while `Bash(command="cat src/intl/manifest.py")` puts the
  path in args. Post-[[knowledge-log-prompt-surface-measurement-session-log:F-26]] both count, which is right — but it means the native arm's L2 is
  assembled from shell strings, and any future change to how command strings are parsed moves
  that arm alone.
- **The call-count asymmetry is large and in the unintuitive direction.** cs used 26-37 calls
  to reach 8-12 dependents; native used 8-11 calls to reach 6. Reaching more is not free, and
  a headline that reports only L2 would hide the cost. Whatever Step 4 concludes about
  completeness should be read next to `calls` and `cost`, both already in the gates table.

**Fix idea:** none to the arm — this is the honest behaviour of an unrestricted agent, and
constraining it to make the contrast cleaner would be measuring a strawman. What is owed is
**wording**: say "shell" where the design says "native", in the README, the gates output, and
any write-up. Optionally add a third condition that denies `Bash` too, if the native-file-tool
comparison is genuinely wanted — but that is a new arm and new spend, not a relabel.

**Severity:** med — no number is wrong, but the obvious reading of the arm's NAME is, and that
reading is the one a write-up would carry.

**Wording paid, 2026-08-26.** `scenarios/blast-radius/RESULTS.md` labels the arm "shell" in
the results table, states the caveat explicitly ("the comparison is codescout **vs. a shell**,
not vs. Claude Code's native file tools"), and carries `calls` and `cost` beside every l2x
figure so the reach-is-not-free point cannot be dropped by a reader taking only the headline.
The ruling stands: **relabel, do not re-arm** — constraining the native agent's Bash to make
the contrast look cleaner would measure a strawman, and what an unrestricted agent actually
does IS the comparison worth having.

Still open as an OPTION, not a debt: a third condition denying `Bash` as well, if the
native-file-tool comparison is genuinely wanted. That is a new arm and new spend, not a
relabel, and nothing in the current result depends on it.

**CORRECTED 2026-08-27, on the user's challenge — this entry caused a worse error than the one
it reported.** The user pushed back that the no-codescout arm *should* have the shell and only
the toolless arm should be denied it. Checked against the configs and the transcripts, they are
right and nothing in the fixture is wrong:

| arm | native file tools | Bash | codescout MCP |
|---|---|---|---|
| `blast-native` | **all** (only `Agent` denied) | **yes** | no |
| `blast-cs` | denied | **denied** | yes (incl. `run_command`) |
| `notools` | denied | denied | no |

The native arm has the **full** toolkit and uses `Read` and `Edit` in every run. It merely does
most of its *searching* through Bash. And the **restricted** arm is the cs one — it is the only
arm denied a shell in the ordinary sense, reaching one through `mcp__codescout__run_command`.

**Where this entry went wrong.** It reported a behaviour ("does 5-8 of 7-11 calls through
Bash") and then prescribed a *wording* remedy — relabel the arm "shell". I applied that to the
results table and the published artifact, where a column header reads as what an arm was
**allowed**. So an observation about what the agent *chose* was promoted into a false claim
about what it was *permitted*, and it shipped in the headline table of both.

**The generalisable lesson, and it is the sharper half of this entry:** a label in a results
table is read as a property of the *condition*, never of the *run*. Behavioural observations
belong in prose or in a column of their own — never in the column that names the arm. "It chose
X" and "it could only do X" differ by exactly one word in a header and completely in meaning.

**Fixed:** the table now says `native (all)`, with the permission matrix stated up front in
both RESULTS.md and the artifact, and the caveat rewritten to say which arm is actually
restricted. The original ruling still stands — relabel, do not re-arm: what an unrestricted
agent actually does IS the comparison worth having.

**Status:** fixed-verified — and re-opened once, because the first fix introduced the real
defect.

**Index row:** | F-28 | The "native" arm is in practice a SHELL arm — it does almost everything through Bash | fixed-verified |
