---
id: '4939230c66390c0b'
kind: tracker
status: active
title: Passover — first tracker migration with migrating-trackers — 2026-11-17
tags:
- passover
topic: first-tracker-migration
time_scope: dated:2026-11-17
branch: experiments
origin_session_id: 000a4944-2708-444c-b0ee-840b14420094
---

# Passover — first tracker migration with migrating-trackers — 2026-11-17

## State

The `migrating-trackers` skill (codescout-companion, Plan L-E2) is released and loaded, and it works against the JSON that Plan L-E1 fixed (codescout `experiments` at `6ebe4091b` or later). Nobody has run it on a real tracker yet. This session finished Step 0.1 (binary check) and Step 1 (the candidate list). It wrote nothing to this repository. The next session starts at Step 2 (`inventory`).

## Next actions

1. Read this doc, then VERIFY: `git status --porcelain --untracked-files=all` in this repo, and `Skill("codescout-companion:migrating-trackers")` loads. If the skill is not listed, the session predates the reload: run `/reload-plugins` or restart cold.
2. Load the skill and follow it. It owns the loop: Pick, Inventory, Propose, Approve, Apply, Check, Review, Commit. One tracker per run.
3. First tracker proposed (the user rejected the 3-record `resume-artifact-chunk-grain-retrieval` as too small to be a good example): `docs/trackers/capability-proposals.md` (about 13 `PREFIX-N` headings). Alternative: `docs/trackers/skill-frictions.md` (about 23). Confirm the pick with the user (Step 1 stop point).
   - Reader check done 2026-11-17: no skill or hook in `claude-plugins` writes `capability-proposals` or `skill-frictions` by path. Mentions in `codescout/src` are doc-comment or test examples, not verified one by one: read the `inventory` `mentions` list.
   - EXCLUDED: `codescout-usage-frictions` (23). `buddy/skills/codescout-pika/SKILL.md:122` names it as a tracker the skill works with, so treat it as written by a skill until the skill text proves otherwise.
   - Not first: `observer-blindness` (28) is named in many `codescout` source and test files. `review-catches` (56) is larger.
4. Run `~/.cargo/bin/codescout trackers inventory docs/trackers/<name>.md --json --project <repo>` once; query the `@cmd_*` buffer with `jq`. The inventory lists every file that names the tracker: read that list for readers (code or skills) before you propose anything.
5. Draft the mapping into `$(git rev-parse --absolute-git-dir)/tracker-migration/<key>.toml`, show the one proposal screen, and wait for the user's reply.

## Working state

- Repo: `/home/marius/work/claude/codescout`, branch `experiments`, 773 commits ahead of `origin/experiments` (measured 2026-11-17). Never push.
- The working tree is NOT clean, and none of it belongs to this task: about 22 files are modified or staged by other sessions (`docs/issues/*`, `docs/research/*`, `docs/trackers/effort-steering/README.md`, `.codescout/memories/*`, `.codescout/audit/*.jsonl`). Commit by exact names only (skill Step 8). Never stage a directory or use a blanket flag. Leave those files alone.
- This passover file itself is new and untracked; it is not part of any migration commit.
- Binary: `~/.cargo/bin/codescout` is a symlink to `codescout/target/release/codescout`, built 2026-11-16 18:31, `0.15.0`. `trackers --help`, `apply --help` and `check --help` all answered (Step 0.1 passed). Three `src` commits landed after that build (`6478312d1`, `ef0448664`, `8eb218b6f`); the binary does not have them. This is not known to matter for migration.
- `codescout` is NOT on `PATH` (`which codescout` fails). Use the full path `~/.cargo/bin/codescout`.

## Anti-goals

- Do NOT migrate any `*-session-log` tracker, `reconnaissance-patterns`, or `tracker-hygiene-log`. The `reconnaissance` and `tracker-hygiene` skills write them by path (skill Step 0.2). Refuse and name the writer. That removes `bug-fix`, `artifact-identity`, `release-promotion`, `prompt-surface-*` and every other `*-session-log` from the candidate list.
- Do NOT migrate the trackers with 0 `PREFIX-N` headings (`fable-tuning-index`, `legibility-backlog`, and so on) in this first run. They need the `sections` or `whole` kinds, or a move-out by `doc(move)`.
- Do NOT read `docs/trackers/*` by hand to build the mapping, and do NOT retype record text. The commands move the records.
- Do NOT run `check` after the commit: it exits 2 by design.
- Do NOT answer for the user at an approval stop (Step 4 and Step 7). "Go on" is not approval of a part you did not show.

## Open threads

- Counts above come from `grep -cE '^#{2,3} [A-Za-z]+-[0-9]+ '` per file. They are a screen, not the inventory. `inventory` is the real count; trust it over this list.
- Catalog facts (skill Step 0.3): `apply` may refuse and name the identity cutover. Then follow Step 0.3 exactly (`cutover plan`, the user's word, `cutover export`). Not yet met in practice.
- Unsolved, unrelated: a creator of stray empty `.git` dirs in `/tmp` and `~/.cache/cc-tmp` (bug `3c5fa35d9d2754a7`).

## Pointers

- Skill: `codescout-companion/skills/migrating-trackers/SKILL.md` and its `references/mapping.md` and `references/recovery.md`, in `/home/marius/work/claude/claude-plugins`.
- Spec: `docs/superpowers/specs/2026-11-15-tracker-migration-design.md` (this repo).
- Plan: `docs/superpowers/plans/2026-11-16-migrating-trackers-skill-l-e2.md` (in `claude-plugins`).
- Release record: `claude-plugins` tracker `version-bump-checklist` (id `cc8cb9e23ab5cc67`).
- Origin session: `000a4944-2708-444c-b0ee-840b14420094` (transcript under `~/.claude-stef/projects/-home-marius-work-claude-claude-plugins/`).
