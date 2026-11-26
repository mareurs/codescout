---
kind: entry
status: open
title: 'runtime/skills: a skill that keeps its own script, schema and results in the repository'
created: 2026-11-26
entry_kind: idea
log:
- '2026-11-26 open created codescout:4d587796-97c7-4017-a03b-fa6004d082db'
source: operator, session 4d587796, 2026-11-26
status_since: 2026-11-26
when: later
---

**Idea:** `runtime/skills` holds real skills with persistence: a skill folder that carries its recipe (brief, schema), its scripts and its run results, so a second run starts from the first.

**What exists today:** skills live in the companion plugin repository, `claude-plugins/codescout-companion/skills/<name>/`: a `SKILL.md`, helper scripts (`reconnaissance/recon_count.py`) and `references/`. What a skill produces goes to a box (recon, frictions) or to a scratchpad. `.codescout/harness.md` does not mention skills, and `.codescout/` has no skills folder.

**The case that prompted it (2026-11-26):** to judge the archived-chunks bug, one session
- extracted 136 `semantic_search` calls from about 14 GB of transcripts of four profiles (one script);
- split them into 8 shards and sent 8 Haiku agents with one classification schema;
- merged the answers and deduplicated by transcript file name and line (22 of the 136 were the same session copied into two profiles).

The pieces are kept in `docs/research/data/2026-11-26-semantic-search-archive-usage/`: `extract.py` (the extractor and the pipeline steps in its docstring), `brief.txt` (the agent brief), `out_0.json` to `out_7.json` (raw agent output), `classified.jsonl` (merged verdicts, metadata only) and `aggregate.py` (the statistics; it reproduces the numbers). The raw extract and the shards hold transcript text, so they stay out of the repository and must be rebuilt by `extract.py`. The next usage question (for example the empty results of mode `full`, 4 of 21 calls) must rebuild all of it. The agents' verdicts also needed a spot-check at the bytes.

**What is missing:** a repository place for such a skill with its persistence, and a way to re-run it incrementally (only the new transcripts). Also missing: how an agent finds it (progressive disclosure), and how it relates to `analyze-usage`, `reconnaissance` and the plugin skills.

**Questions for the brainstorm:**
- Is a skill a box (a folder that teaches its own use, with verbs) or a plain folder with a readme? Which one follows "one model and one method per job"?
- What persists: regenerable inputs, hand-checked verdicts, or only the recipe?
- Privacy: transcripts hold user content. Outputs should keep short evidence only; compare the redaction in `export-feedback`.
- Where does a run happen: in a session, in a fan-out of cheap agents, or in a codescout verb? What does one run cost?

**What would show it wrong:** if a second run of such an analysis is rare, the plugin repository plus a one-off scratchpad is enough.
