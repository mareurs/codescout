---
anchors:
- src/util/path_security.rs#check_source_file_access sha256:e9fd3c8fd0c7018db2d70d93e430b32c0f39c0a6b3b0fb2980a0d51b3b10600f
- src/util/path_security.rs#segment_reads_project_source sha256:6209f74a973cc2e0635895cbad0d21ed2979e1c61a335e5f962104538e15fd18
- src/tools/core/types.rs#Tool/call_content sha256:19970f9a658dc18adf284894de694f539bd85c16d4c5a5a53e372678ad45e23d
- src/engines/path_delivery.rs#deliver_path sha256:f3d677d070f24b5b379db5cebc4a70b4e9df3c183bdea9bdfbac156c5aee14da
- src/engines/path_delivery.rs#path_facts sha256:72f3f95a0054ebc3c4f4665f3fe48d20ebd3bf3a6db0b1c00d61f6994f785918
- src/engines/emitters.rs#emit_anchored_entries sha256:db3ee12379b95ed033ce915673aa4eaa92e5834759e6ee92980c78195ed0f2af
- docs/boxes/context-engineering/composition/files/2026-12-13-iron-law-full-read-the-iron-laws-heading-and-law-1-no-full/iron-law-full-read.md sha256:1784785dbb31330e9ff9ba452f9a1a46175f89ec0cecf891bb06626053a5a128
---

# A shell read of project source delivers what a `read_file` of it delivers, and Iron Law 1 drops "(never cat/sed/awk)"

Status: implemented, 2026-12-14 (`8ba5da906`, merged in `644079b6d`; not released). Amended 2026-12-15: audit A-68 (`36189b5fa`) removed law 1 from the served text, so point 4 records the text of this design as it was, and the anchor above hashes the fragment as it stands now (the heading alone). The file bound of step 3 is 3 files per command (`SHELL_READ_FILES_DELIVERED`). Parser cost, measured on a debug build: 52 µs for `sed -n 1600,1629p src/tools/core/types.rs; echo ....; grep -n ... src/tools/core/types.rs`, 19 µs for `cargo test --lib -- foo 2>&1 | tail -20`. Source: hamsa A-65 (`docs/boxes/codescout/prompt-hamsa/2026-12-14-a-65-iron-law-1-carries-an-exemption-clause-that-code.md`), which holds the field counts and the code check this design rests on.

## Decision

`run_command` delivers the anchored context (the live box entries and the specs and plans that rest on a file) for each project source file that a shell reader in the command reads, through the same chokepoint a `read_file` uses. Iron Law 1 then drops its parenthesis `(never cat/sed/awk)`; the `NEVER full-read source` clause stays.

## Context

- **The rule does not hold in the field.** Since 2026-11-27 (the day after `f4d04ddac` made every source range readable), 60 of 197 Claude Code main sessions ran `sed -n N,Mp <source>` through `run_command`: 1,939 calls, plus 126 `cat <source>`, beside 7,122 `read_file` calls on source. Subagents, which do not get the served law, add 806 in 150 sessions.
- **Most of it is batching.** Of the 1,025 `sed` range calls outside the one session with 914: 16% are one range alone, 5% hold several ranges, and the rest put other commands in the same call (`grep -n` then `sed`, `echo` separators, a `cd .worktrees/...`). One `read_file` call reads one range of one file.
- **What a shell read loses is one thing.** Text: the same, neither numbers lines. Read tracking: no tool keeps one. Redaction: `run_command` redacts, `read_file` does not. Anchored context: the `anchored-entries` engine (`emit_anchored_entries`, `src/engines/emitters.rs`) and the other path engines run only for a call whose input has `path` (`named_path` in `Tool::call_content`, `src/tools/core/types.rs`), so a `sed` read never gets them. An `edit_code` or `edit_file` of the same file gets them later, once per agent.
- **The parser exists.** `check_source_file_access` (`src/util/path_security.rs`) already finds the project source a shell reader reads: the executed command in each segment (through `sudo`, `xargs`, groups, `env`), `cd` runs, heredocs, quoted paths, the in-project test (`segment_reads_project_source`). It runs only under `CODESCOUT_GUARDS=strict`, as a refusal, and returns a hint, not the paths.
- **The chokepoint exists.** `path_facts` and `deliver_path` (`src/engines/path_delivery.rs`) are the one delivery that the MCP path and the native-tool verb `codescout box at` share (spec `2026-12-08-native-tools-deliver-the-box-design.md`). Native `Bash` stays refused by the companion guard (`2026-12-14-native-tools-deliver-the-box-phase-2-design.md`, non-goals), so `run_command` is where agents read through the shell.

## Design

1. **One parser, two consumers.** Split the source-read detection out of `check_source_file_access` into a function that returns the in-project source paths the command's readers read, relative to the project root, in command order, without duplicates. The strict gate refuses when it is not empty (its verdict and hint do not change); the delivery uses the paths. A reader fed by `xargs` names no path: the gate keeps refusing it, the delivery has nothing to deliver.
2. **The tool names the files it read.** `Tool::call_content` takes the files a call names from the tool, not from `input["path"]` directly: the default is the `path` field, as now; `RunCommand` answers with the paths from step 1. Two implementations, one question, so the method is justified (it is not a one-implementor interface).
3. **Each file goes through `path_facts` and `deliver_path`**, on the blocking pool, after a call that ran (a refused call delivers nothing, as now). The ledger keeps "once per agent" per entry. A command that reads several files gets each file's blocks; the existing per-answer budgets (`ANCHORED_SHOWN`, `DOCS_BLOCK_MAX`) bound each file, and the builder bounds the number of files delivered in one answer, the rest arriving on the next call that names them, as an entry not shown does now.
4. **The text.** Law 1 becomes `NEVER full-read source → symbols(path) overview, symbols(name=..., include_body=true) bodies. Line-range read_file is right for imports/glue.` (the parenthesis removed, about 20 bytes less). The composition fragment `iron-law-full-read.md` changes and is reaffirmed; `the_source_file_shell_block_is_described_as_a_strict_mode_gate` (`src/prompts/mod.rs`), which finds the served line by `cat/sed/awk`, moves to the guide paragraph that names the strict gate. `iron-laws-detail.md` keeps naming every blocked command (`iron_laws_detail_gate_names_every_blocked_command`).

## Alternatives considered

- **Rewrite the parenthesis as a routing line** (handover D4: `Imports, glue, any line range → read_file(...) in place of cat/sed/awk.`). Rejected: it addresses the 16% of single-range reads, asks for more calls on the rest (few turns), does not reach subagents, and fights a known shell pattern for a context block the code can deliver itself. A-64 measured the same shape: law 3's text held on what it named, and the code fix closed what text could not.
- **`read_file` takes several ranges.** Rejected: it covers the 5% of pure multi-range reads and none of the `grep -n` then `sed` calls, and adds a second mode to `read_file` (simplicity: one method per job).
- **Turn the strict source gate on by default.** Rejected: it reverses the 2026-11-22 `Permissive` decision, costs a refusal and a retry per batched read, and keeps the agent from the pattern it reaches for.
- **Keep the law and measure it (A-65 as filed).** Deferred, not rejected: a single-range instrument measures 16% of the field shape. After this design ships, the field count is the measurement.

## Consequences

- **Now easier:** the shape agents already use is complete; a subagent's shell read gets the same context as the main session's (the delivery is code, not prompt); law 1 is shorter.
- **Now harder:** every `run_command` runs the source-read parser (today only under strict); its cost per call must be measured before release (it tokenizes, and stats candidate paths). A command naming many files multiplies path lookups, hence the file bound in step 3. The parser's known misses (`$FILE`, `bash -c`, `find -exec cat`) now mean a silent miss of advisory context instead of a missed refusal.
- **Unchanged:** the strict gate's verdicts and text; native `Bash` stays refused.

## Change scenarios absorbed

- A new shell reader (`bat`, `nl`) joins `SOURCE_ACCESS_COMMANDS`: the gate and the delivery both see it.
- A new kind of anchored context joins the path engines: every route that names a file, shell reads included, delivers it.
- A model or harness that does not read server instructions (subagents today): the delivery does not depend on the law text.

## Revisit when

- The field share of `sed`/`cat` source reads moves either way after release (`usage.db`, the A-65 count).
- The parser's per-call cost is not small next to a `run_command` round trip.
- Native `Bash` becomes allowed in a gated project: it then needs the same delivery through `codescout box at`.

## Confidence

Medium. High that the loss is the anchored context alone (checked in code and by one call each), and that the parser's cost per call is small (52 µs at most on a debug build, against a process spawn). Medium that the delivered context changes what agents do: the field count after release says.
