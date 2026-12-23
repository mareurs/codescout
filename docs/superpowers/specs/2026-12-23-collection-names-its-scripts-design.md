# A collection names the scripts its entries hold: design

Status: approved 2026-12-23. Sections 1 and 3 are built; section 2, the move of four scripts, waits in `runtime/residuals` until 2026-12-30. Size: small.

## Intent

An agent that opens a collection should see that it holds scripts, next to the data they read. Today `codescout box quality/probes` says `own verbs: none`, although 30 of its entries hold 43 scripts. No new verb and no new instruction.

## What the measurement said

Three read-only miners over Claude Code transcripts and `usage.db`, up to 2026-12-22 (counts are floors):

- About 23,000 `codescout box` commands: no agent typed `run`, `exec`, `script`, `scripts` or `ls` as a verb.
- Attached scripts: 57 run calls, 15 of them reuse by a session that did not write or move the script (8 sessions). One of 31 first tries failed, on a closed MCP connection. The usual form is `python3 <path>`.
- To learn what a collection offers, agents most often open it (853 of 2,248 first looks) or list its folder (744, which includes development work).
- 49 ad-hoc measuring scripts were judged: 1 rewrote an existing script, 11 overlapped in part.
- Not visible: an agent that needed a script and gave up.

So starting a script is not the problem. Seeing that it exists may be, and the evidence for that is weak. The change is sized to match.

## Design

### 1. One line in the open view

After the own verbs, when at least one entry of the collection holds a script:

```
own verbs: none
scripts: 43 in the files of 30 entries; `codescout box quality/probes show <entry>` prints their paths
```

- A script is a file under `files/<entry-key>/`, at any depth, with the extension `py`, `sh`, `ts`, `js`, `mjs` or `cjs`. Files in a `tests` or `__pycache__` folder do not count.
- `.hidden/` is not counted: it is outside git.
- Entries of every status count, because `show` prints the files of a closed entry too.
- No script: no line. Singular forms for 1.
- `--json` gets `"entry_scripts": {"count": 43, "entries": 30}`, absent when there is none. An added key keeps `READ_SCHEMA_VERSION`.
- The line appears where a collection is opened, not in the view of a box with several collections.

The code goes in `src/cli/boxes/script_index.rs`, which already knows the script extensions, and is called from `open_box` in `src/cli/boxes/open.rs`. The cost is about 100 bytes each time such a collection is opened; 15 collections have scripts today.

### 2. Four scripts move to the entry they serve

| Script in `scripts/` | Entry |
|---|---|
| `probe_law1_field_use.py` | `codescout/prompt-hamsa`, A-68 |
| `probe_law45_field_use.py` | `codescout/prompt-hamsa`, A-69 |
| `probe_claude_md_pointer_use.py` | `codescout/prompt-hamsa`, A-63 |
| `probe_buffer_query_use.py` | `runtime/residuals`, 2026-12-14 buffer-trim entry |

No code calls them, and none uses a path relative to itself. All four serve a measurement that is still open, with verdicts due from 2026-12-28 to 2026-12-30. They move together, in one commit, after those verdicts. The commit also changes the commands in the entries, in the 2026-12-15 handoff entry and in the usage line of each script. Until then this step is a residual with that date.

### 3. The rule for a new script

A script lives next to the data it reads. `scripts/` keeps what the gate, a hook, CI, a release, a build or another script calls. The test of a script is not a caller: it moves with the script. The readme of `quality/probes` gets that last sentence, since it already states the rest.

## Not in this change

- **`friction-probe.py` stays.** Agents find it where it is, and 98 files cite its path.
- **Entry key or `read` in the verb's place.** Already built on 2026-12-19: both answer as `show`. A fragment of a key there stays refused, by [[2026-11-23-a-box-verb-does-what-the-agent-meant-and-says-what-it]].
- **Verb arguments.** Seven repairs shipped on 2026-12-19 under FR-19; its re-measurement is due 2026-12-26.
- Scripts that look unused: a separate decision.

## Approaches

- **A. A core verb `run <entry>`**, as in `npm run`. Lost: no agent typed it, and running by path already works. It would add a sixteenth reserved verb and a second way to run a script.
- **B. The collection says that it has scripts.** Chosen by the operator on 2026-12-23, after the measurement. It uses the view that agents already open.
- **C. Each attached script becomes a verb of its collection.** Lost: dozens of verbs in `quality/probes`, and names that can collide with the core verbs.

## Done when

- Tests in `script_index.rs` cover: no script, one, several in one entry, a nested folder, a `tests` folder, a file that is no script, `.hidden/`.
- Tests of the open view cover the line, its absence, and the JSON key.
- `docs/conventions/box-harness-reference.md` (§ The files of an entry) states the line.
- The readme of `quality/probes` has the sentence about tests, and the residual for step 2 is filed.
- `codescout box quality/probes`, on the built binary, prints the counts that a `find` over its `files/` folder gives.

## Revisit when

An agent types `run` or `scripts` as a verb without having been told to, or a session writes again a script that an entry already holds.
