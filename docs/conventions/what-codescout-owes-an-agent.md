# What codescout owes an agent

**Status:** proposed 2026-12-01, not yet ruled by the operator.

The IRON LAW in `CLAUDE.md` says how to design a surface. These rules say what the surface must achieve, in this order: quality of the result, then audit, then context. A rule that only repeats the IRON LAW or an ADR is a pointer here.

Figures marked *usage* come from `.codescout/usage.db` of this checkout, `client_name = 'claude-code'`, 2026-11-15 to 2026-12-01. That is one repository, and nobody separated headless runs from daily work. A rule with no figure says so.

## Quality of the result

**A change that claims better quality is measured on what it broke, on two model tiers.** Fix rate does not separate the arms: in the blast-radius eval every arm with tools fixed the bug, and the two Sonnet arms re-measured on 2026-08-27 (n=2 each) left 11 or 12 of 13 changed outputs unmentioned (`prompt-engineering`, `scenarios/blast-radius/RESULTS.md`). On easy tasks the pass rate is at its ceiling, and codescout cost 2.1 to 5.9 times the bare agent (memory `research/setup-ab-eval`). No run so far shows that codescout raises or lowers the pass rate.

**The goal comes before the tool.** In the same eval Sonnet with codescout reached 2.00 of 11 dependents with the plain prompt (n=4) and 7.67 with two sentences that asked for impact analysis (n=6). With native tools it was 2.25 and 6.67, so the sentence did the work and the toolkit added about one dependent, with overlapping runs. Earlier figures (1 and 9) were n=2 and did not survive. *Usage:* 140 of 155 actors called `symbols` before their first `edit_code`, and 27 of 155 (17%) called `references` or `call_graph`. A text that must change what an agent does goes where the agent reads it before its first step (`src/prompts/README.md`, rule 11). A hook advisory changed 1 of 11 and 3 of 10 runs (memory `research/hint-channel-authority`).

**An answer never looks like success when the lookup did not run.** See the ADR "A negative result names the scope it examined".

## Audit

**A stated number or tool set carries the command that reprints it.** Two memories stated a tool set that the live server contradicted on 2026-12-01 ([[2026-12-01-onboarding-refactor-two-memories-state-a-tool-set-that-the]]).

**A prompt line about behaviour is a claim, and a claim needs a check.** The tests guard tool names and headings. Four false lines about behaviour stayed in the onboarding prompt ([[2026-12-01-the-onboarding-prompt-states-facts-the-code-contradicts]]).

**Each call leaves a row, and a gap in the rows is reported as a gap.** *Usage:* 56,964 of 58,913 `run_command` rows (97%) hold the exit code. A rate quoted from `usage.db` names its window and its filter.

**codescout makes no choice that leaves the machine or costs money without an answer from the user.** The value it writes is the value it recommended, and both are local unless the user said otherwise.

## Context

**One fact, one carrier.** A hook, a guide and a response do not repeat `CLAUDE.md` or each other. See [[2026-11-26-injected-context-repeats-itself-memory-list-twice-custom]].

**Fixed cost is measured at the first turn.** The first turn held 7.4k tokens bare, 31k with codescout and 43k with the full setup, and every later turn reads it again (memory `research/setup-ab-audit-cs-usage-20261109`). A change to a resident surface states its bytes before and after.

**Cut the call that returns the most bytes first.** *Usage:* `read_file` returned 150 MB of the 335 MB of the ten largest tools. Rust sources were 67 MB of it, in 17,049 calls, although the first Iron Law sends them to `symbols`.

**A refusal does the job or hands over the exact next call.** Do not rank guards by how often they fire: the Iron Law guards fire most and recover best (memory `infra/friction-measurement`).

## Onboarding

**No tool waits for onboarding.** Verified 2026-12-01 on a fresh repository: all LSP tools were listed before `onboarding()`.

**The agent that talks to the user asks the questions, once; a subagent never waits for an answer.**

**A memory holds what the code and the docs do not say.** `language-patterns` holds general advice for each language, which a current model knows. *Usage*, actors with at least 20 calls: 42 of 107 main sessions (39%) and 14 of 182 subagents (8%) read a memory; 3 of the 107 read `architecture`. An earlier window gave 63.8% and 8.9% ([[2026-11-23-baseline-memories-are-read-by-name-at-session-start-and]]). The topics read most hold the state of a work stream. Nobody measured whether a read changed a result.

**The answer to "is this project onboarded" is one line.**

**The map comes from the repository, not from a file onboarding wrote.** The server renders a map of memory topics and box collections into the persistent instructions; onboarding writes only `development-commands` and `gotchas`, with a config that never names a hosted, keyed or url option. Its value is not shown: in two pilots a fresh agent without it found 8 of 9 facts (`docs/evals/2026-12-01-onboarding-map-find-test-preregistration.md`). The workspace onboarding prompt still names the `force` parameter, which no tool has ([[2026-12-01-the-workspace-onboarding-prompt-names-the-removed-force]]).

## Generated text

**Decoration never displaces content.** In the 2,048-character instructions channel, an optional part appears only when it costs no other part its place. The first version of the map's collection names would have pushed the whole map out of the channel in 4 of 10 linked worktrees (arithmetic from the real names and paths, 2026-12-02).

**Generated output is checked on real data of more than one layout.** The map's rows matched three fixed collection names, so one measured project got no box row at all. Its size tests used short invented names and passed in a range real names never stay in.

**Repository text does not enter the system prompt unchecked.** Only validated slugs and fixed labels reach the map; no title, summary or readme text. No figure.
