---
anchors:
- src/markdown/prompt_markers.rs#scan sha256:a63a76ca4fb2857865206fe5fa030f0369c5f9a04168aae9814ba7cb9600b779
- src/markdown/prompt_markers.rs#segment_text sha256:723d8d16df83e19dfb7c0c7b0b272be623bacbff3ca78e3cf07b01d1f8f9a950
- src/cli/boxes/templates.rs#verb_stem sha256:f2cc41bae3bc99382069e3cdaa70b2cd72009f07fef77164a851e47feeeb5e58
- src/cli/boxes/script_index.rs#scripts_in sha256:a2b1de6578fa31df404b3d614ac0067cb1aae2e69467a305eddd2ee2fe6a41d2
- src/librarian/lifecycle/relations.rs#rel_of_label sha256:32c4e627a60d7b5865083b526001dcafe8e48e7c318d5817c2349ed06d9d2c41
---

# Prompt Engineering Graph Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** A collection `context-engineering/architecture` whose `fragment` and `feature` entries form a graph over the prompt segments, with the verbs `graph`, `neighbors`, `path`, `compose` and `check`, made from a repo-local template and seeded with two real surfaces.

**Architecture:** Each node is a box entry; each edge is a relation line (`**Part of:**`, `**Provides:**`, `**Requires:**`, `**Conflicts with:**`) that the derived index already reads. The verbs are Python scripts of the collection; they read the graph by repeated depth-1 `doc.get(include_links=True)` calls and share one helper module, `scripts/lib/promptgraph.py`. No Rust changes.

**Tech Stack:** Python 3 standard library (the `codescout py` environment declares no packages), `from codescout import doc`, `codescout.run`, `codescout.box.key()`; pytest for tests.

**Spec:** `docs/superpowers/specs/2026-12-13-prompt-engineering-graph-design.md`. Reconnaissance corrections: [[2026-12-13-prompt-engineering-graph-a-helper-module-beside-the-verbs]] and [[2026-12-13-prompt-engineering-graph-the-seed-s-done-condition-cannot]] (both in the `recon` box).

## Global Constraints

- No change in Rust, no new core verb, no change to `doc graph` (spec § Non-goals).
- No copy of prompt text in the box: an entry describes and links; `compose` reads the text at the anchor (spec § Anti-goals).
- Relation labels, exactly: `**Part of:**` (`part_of`), `**Provides:**` (`provides`), `**Requires:**` (`requires`), `**Conflicts with:**` (`conflicts_with`). A declaring line starts at column 0; its targets may continue on the next lines until a blank line (`src/librarian/lifecycle/relations.rs`).
- Edge output, one per line: `<src key> --<rel>--> <dst key>`. A node is named by its key, and once per output by its title.
- Exit codes: 0 answered, 1 findings (`compose`, `check` only), 2 `NOT DONE — <reason>` (bad arguments, unknown key, `doc` failure). A negative result names the start key, the direction, the rels and the depth it walked.
- Default rels of `graph`, `neighbors`, `path`: the four above. `--rel <rel>` repeats and replaces the default; `--rel any` walks every edge.
- Readme frontmatter, exactly: `box: knowledge`, `collection: prompt-engineering`, `lifetime: ledger`, `singleton: false`, `key_style: dated`, `commit: new-entries`, `entry_kinds: [fragment, feature]`, `anchored_kinds: [fragment]`, `judged_kinds: [fragment]`, `shared_anchor_kinds: [fragment]`, statuses `current: open`, `superseded: terminal`, `dropped: terminal`, `initial_status: current`. The readme body stays at or under 3,000 bytes (the core check's `limit`).
- Folder layout: verbs at `scripts/<verb>.py`, each with `scripts/tests/test_<verb>.py`; the helper at `scripts/lib/promptgraph.py` (a `.py` file directly in `scripts/` is a verb, and `-P` keeps a verb's own folder off `sys.path`). The shared test fake at `scripts/tests/conftest.py`. The helper has no test file of its own: each helper function is tested from the test file of the verb that uses it.
- Each verb puts `Path(__file__).resolve().parent / "lib"` first on `sys.path`, then imports `promptgraph`. Each test's loader pops `promptgraph` and `codescout` from `sys.modules` before it loads a verb, because the template's tests and the collection's copies run in one pytest process.
- Each verb's module docstring starts with a one-line description (the box lists it), and the file ends with `if __name__ == "__main__": sys.exit(main())`. `main(argv=None) -> int` takes the arguments after the verb name. Model: `docs/boxes/codescout/recon/scripts/lessons.py` and its test.
- Files are read relative to `os.environ.get("CODESCOUT_PROJECT", ".")`.
- English for every text. Commit by path in the shared checkout; never push. `./scripts/gate.sh` before completion.

## Review Focus

1. A `Requires` cycle reaches `compose`: it must stop, print the cycle, and exit 1 with no composed text (Task 3, `test_a_requires_cycle_is_a_finding_and_composes_nothing`).
2. A walk with `--rel any` over the repository graph: it must stop after reading 200 entries and say so, not run for minutes (Task 2, `test_a_walk_stops_at_the_entry_budget_and_says_so`).
3. A word that matches several entries by title: refuse and name the candidates; never pick one silently (Task 1, `test_an_ambiguous_word_is_refused_with_its_candidates`).
4. Marker edge cases where a Python parser could differ from `src/markdown/prompt_markers.rs`: an indented marker is a marker, an inline quote is not, a body holding `<!--` is not, CRLF lines, a last segment with no final newline (Task 3, `test_segment_text_follows_the_rust_rules`).
5. A fragment whose segment is gone from its file: `compose` prints the anchor and `segment not found`, still composes the rest, and exits 1 (Task 3, `test_a_gone_segment_is_named_and_the_rest_composes`).

---

### Task 1: Template, helper core and the `graph` verb

**Files:**
- Create: `.codescout/box/templates/prompt-engineering/readme.md`
- Create: `.codescout/box/templates/prompt-engineering/scripts/lib/promptgraph.py`
- Create: `.codescout/box/templates/prompt-engineering/scripts/graph.py`
- Create: `.codescout/box/templates/prompt-engineering/scripts/tests/conftest.py`
- Test: `.codescout/box/templates/prompt-engineering/scripts/tests/test_graph.py`

**Interfaces:**
- Produces, in `promptgraph`:
  - `REFUSAL = "NOT DONE — "`, `DEFAULT_RELS = ("part_of", "provides", "requires", "conflicts_with")`, `ENTRY_BUDGET = 200`.
  - `class Refused(Exception)`: its text is the reason; a verb prints `REFUSAL + str(e)` and returns 2.
  - `@dataclass(frozen=True) class Edge: src: str; rel: str; dst: str`.
  - `@dataclass class Node: key: str; title: str; kind: str; status: str; anchors: list[str]; out: list[Edge]; inc: list[Edge]`. `kind` is `extra.entry_kind` (empty for a document that is no entry); `anchors` is `extra.anchors`.
  - `class Graph(get=None)`: `get(key) -> dict` defaults to `doc.get(id=key, include_links=True, links_direction="both")`. `node(key) -> Node` caches, counts reads in `self.reads`, and maps a `codescout.CodescoutError` that names no document to `Refused(f"no document has the key `{key}`")`. `edges(key, direction, rels) -> list[Edge]`, `direction` in `{"in", "out", "both"}`, `rels` a set or `None` for any.
  - `resolve(word, box_key, graph) -> str`: an exact key wins; else the live entries of `box_key` whose key or title holds `word` (case ignored); one hit is the key; none or several raise `Refused`, naming what was searched or up to five candidates.
  - `live_entries(box_key) -> list[dict]`: the `entries` of `codescout.run("box", box_key, "list", "--json")` with status `current`.
  - `parse(args, spec) -> argparse.Namespace`: an `argparse.ArgumentParser` subclass whose `error()` raises `Refused`.
  - `render(edges, graph) -> list[str]`: the edge lines, then a blank line and `<key>: <title>` once per node, in order of first appearance.
  - `rels_of(values) -> set | None`: `None` for `["any"]`, the set of the values, or `set(DEFAULT_RELS)` when empty.
- Produces, in `conftest.py`: a fixture `fake` that installs a `codescout` module in `sys.modules` with `doc.get(**kw)` answered from a dict `{key: answer}` it holds, `run(*argv)` answered from a dict keyed by argv, `box.key()` returning `"context-engineering/architecture"`, and `CodescoutError`; a helper `node(key, title, kind, out=[(rel, dst)], inc=[(rel, src)], status="current", anchors=[])` that builds a `doc.get` answer in the shape of a real one (`links.outgoing` / `links.incoming` items with `key` and `rel`, `extra.entry_kind`, `extra.anchors`); a helper `load(name)` that pops `promptgraph` and `codescout`' cached modules as the Global Constraints say and loads `scripts/<name>.py` by path.

- [ ] **Step 1: Write the readme.** Frontmatter as in Global Constraints. Body, modelled on `.codescout/box/templates/context-map/readme.md`: what a fragment is (one segment of a prompt file, anchored `--anchor path.md#@segment`, or a Rust const anchored `path#symbol`; one rule or one block that is copied or dropped as a unit), what a feature is (a capability a prompt can have; the title names it, a one-line body says how a reader can tell a prompt has it, no anchor), the four relation labels with what each means (`Part of` targets a `context-engineering/context-map` surface entry), that the text stays at the anchor, the anchor rules from the context-map readme, and the verbs in one line each. Check: `wc -c` of the body (after the frontmatter) is at most 3,000.

- [ ] **Step 2: Write the failing tests** in `test_graph.py`:
  - `test_graph_of_a_key_prints_its_edges_in_both_directions_then_titles`: node `f` with out `provides→x` and in `requires←g`; `main(["f"])` returns 0 and prints `f --provides--> x`, `g --requires--> f`, a blank line, then `f: <title>`, `x: <title>`, `g: <title>`.
  - `test_graph_without_a_key_prints_every_out_edge_of_the_live_entries_once`: `box list --json` answers two live entries and one `dropped`; each edge appears once; the dropped entry's edges do not.
  - `test_a_prose_citation_is_not_walked_unless_asked`: a `cites` edge is absent by default and present with `--rel any`.
  - `test_no_edges_names_what_was_searched`: prints `no edges of f (direction both, rels conflicts_with,part_of,provides,requires, depth 1)` and returns 0.
  - `test_an_unknown_key_is_refused`: `doc.get` raises `CodescoutError("no committed or working-tree document of this checkout has the key `zz`")`; returns 2 and prints a line starting with `NOT DONE — `.
  - `test_an_ambiguous_word_is_refused_with_its_candidates`: two live entries whose titles hold `verify`; `main(["verify"])` returns 2 and names both keys.
  - `test_a_word_that_matches_one_title_is_resolved_and_said`: prints one first line `graph of <key> (matched "verify")`.
  - `test_graph_writes_nothing`: the fake has no write method, and `run` records only `list --json` calls.

- [ ] **Step 3: Run them to verify they fail.** Run: `python3 -m pytest -q --import-mode=importlib .codescout/box/templates/prompt-engineering/scripts/tests/test_graph.py`. Expected: FAIL (no `graph.py`).

- [ ] **Step 4: Implement `promptgraph` (the Interfaces above) and `graph.py`** with `main(argv=None) -> int`: `graph [<key>] [--rel R]...`. With a key: the edges of that node in both directions. Without: the out-edges of every live entry of `codescout.box.key()`. Rel values sort in the negative line.

- [ ] **Step 5: Run the tests to verify they pass.** Same command. Expected: all pass.

- [ ] **Step 6: Commit.**
  ```bash
  git add -- .codescout/box/templates/prompt-engineering/readme.md .codescout/box/templates/prompt-engineering/scripts/lib/promptgraph.py .codescout/box/templates/prompt-engineering/scripts/graph.py .codescout/box/templates/prompt-engineering/scripts/tests/conftest.py .codescout/box/templates/prompt-engineering/scripts/tests/test_graph.py
  git commit -m "feat(box): prompt-engineering template with the graph verb" -- <the same paths>
  ```

### Task 2: The `neighbors` and `path` verbs

**Files:**
- Modify: `.codescout/box/templates/prompt-engineering/scripts/lib/promptgraph.py`
- Create: `.codescout/box/templates/prompt-engineering/scripts/neighbors.py`, `.../scripts/path.py`
- Test: `.../scripts/tests/test_neighbors.py`, `.../scripts/tests/test_path.py`

**Interfaces:**
- Consumes: Task 1's `Graph`, `Edge`, `resolve`, `parse`, `render`, `rels_of`, `Refused`, `ENTRY_BUDGET`.
- Produces, in `promptgraph`:
  - `walk(graph, start, direction, rels, depth) -> tuple[list[Edge], bool]`: breadth-first; each edge once, in visit order; the bool is `True` when the walk stopped because `graph.reads` reached `ENTRY_BUDGET`.
  - `shortest_path(graph, a, b, rels, depth) -> tuple[list[tuple[Edge, str]] | None, bool]`: breadth-first over edges in both directions; each hop carries `"out"` or `"in"`, the direction it was crossed; `[]` when `a == b`; the bool as in `walk`.

- [ ] **Step 1: Write the failing tests.**
  - `test_neighbors.py`:
    - `test_neighbors_walks_out_by_depth`: chain `a→b→c→d`; `["a", "--out", "--depth", "2"]` prints the edges `a→b`, `b→c` and not `c→d`.
    - `test_neighbors_in_follows_incoming_edges`: `["d", "--in", "--depth", "3"]` prints all three.
    - `test_neighbors_default_is_both_directions_depth_1`.
    - `test_a_cycle_is_walked_once`: `a→b→a`; each edge printed once; returns 0.
    - `test_rel_filters_the_walk`: `--rel provides` keeps only `provides` edges.
    - `test_a_walk_stops_at_the_entry_budget_and_says_so`: a generated tree with fan-out 10 (1,111 nodes to depth 3) and `--rel any --depth 3`; `graph.reads` ends at 200; the last line is `stopped after reading 200 entries; narrow --rel or --depth`; returns 0.
    - `test_depth_outside_1_to_5_is_refused`: `--depth 0` and `--depth 6` return 2.
  - `test_path.py`:
    - `test_path_prints_each_hop_with_its_direction`: edges `f1 --provides--> X` and `f2 --provides--> X`; `path f1 f2` prints `f1 --provides--> X`, then `X <--provides-- f2`. An `"out"` hop prints `<from> --<rel>--> <to>`; an `"in"` hop prints `<from> <--<rel>-- <to>`, so every line reads along the path.
    - `test_path_is_shortest`: two routes of 2 and 3 hops; the 2-hop route is printed.
    - `test_same_key_is_a_zero_hop_path`: prints `f1 is f1 (0 hops)`; returns 0.
    - `test_no_path_names_what_was_searched`: prints `no path between a and z within 6 hops (rels conflicts_with,part_of,provides,requires, both directions)`; returns 0.
    - `test_depth_outside_1_to_10_is_refused`.

- [ ] **Step 2: Run them to verify they fail.** Run: `python3 -m pytest -q --import-mode=importlib .codescout/box/templates/prompt-engineering/scripts/tests/test_neighbors.py .codescout/box/templates/prompt-engineering/scripts/tests/test_path.py`. Expected: FAIL.

- [ ] **Step 3: Implement `walk`, `shortest_path`, `neighbors.py` and `path.py`.** `neighbors <key> [--in|--out|--both] [--rel R]... [--depth N]`, default `--both`, depth 1, range 1..5. `path <from> <to> [--rel R]... [--depth N]`, default 6, range 1..10. Both resolve their keys with `resolve`.

- [ ] **Step 4: Run the tests to verify they pass.** Same command. Expected: all pass, and Task 1's tests still pass.

- [ ] **Step 5: Commit** the four new files and `promptgraph.py`, by path: `feat(box): neighbors and path verbs of the prompt-engineering template`.

### Task 3: Segment text and the `compose` verb

**Files:**
- Modify: `.codescout/box/templates/prompt-engineering/scripts/lib/promptgraph.py`
- Create: `.../scripts/compose.py`
- Test: `.../scripts/tests/test_compose.py`

**Interfaces:**
- Consumes: Task 1's `Graph`, `resolve`, `live_entries`, `Refused`.
- Produces, in `promptgraph`:
  - `segment_text(text, name) -> str`: the port of `scan` and `segment_text` in `src/markdown/prompt_markers.rs`. Lines split on `\n` with the newline kept (never `splitlines`); a marker is a line whose `strip()`ed text is `<!-- @end -->`, or starts with `<!-- @surface ` or `<!-- @seg ` and ends with ` -->` with a body that holds no `<!--`. A segment runs from the line after its `@seg` line to the line before the next marker, or to the end. Raises `SegmentNotFound` or `SegmentAmbiguous(lines)` (1-indexed marker lines).
  - `split_anchor(anchor) -> tuple[str, str | None]`: `"path#@seg sha256:…"` gives `("path", "@seg")`; a whole-file anchor gives `("path", None)`.
  - `drifted(box_key) -> set[str]`: the repo-relative entry paths that `codescout.run("box", box_key, "check", "--json")` lists in `suspect` with a reason holding `anchor ` and `changed` or `gone`.

- [ ] **Step 1: Write the failing tests** in `test_compose.py`, with fragment files written under `tmp_path` and `CODESCOUT_PROJECT` set to it:
  - `test_segment_text_follows_the_rust_rules`: an indented `  <!-- @seg b -->` is a marker; ``a line that quotes `<!-- @seg x -->` inline`` is not; `<!-- @seg c <!-- d -->` is not; `\r\n` lines keep their `\r\n` in the text; a last segment with no final newline is returned whole; a name on two marker lines raises `SegmentAmbiguous([1, 5])`.
  - `test_compose_prints_one_fragment_per_feature_with_anchor_and_text`: features `F1`, `F2` provided by `a`, `b`; output holds `== a — src/p.md#@sa`, then the text of `sa`, then the same for `b`; returns 0.
  - `test_requires_are_added_before_the_fragment_that_needs_them`: `a` requires `r`; `r`'s block comes before `a`'s.
  - `test_a_fragment_that_gives_two_asked_features_is_printed_once`.
  - `test_the_provider_in_most_surfaces_wins_and_the_others_are_named`: `F` provided by `a` (part_of 2 surfaces) and `b` (1); `a` is printed; a line `F: a (also: b)` names the choice.
  - `test_a_tie_goes_to_the_shorter_text_then_the_lower_key`: equal surface counts; the fragment with the shorter segment text wins; with equal lengths, the lower key.
  - `test_a_conflict_prints_both_and_the_features_that_pulled_them_and_no_text`: `a` conflicts with `b`; output names both and `F1`, `F2`; no `== ` line; returns 1.
  - `test_a_missing_feature_is_named_and_the_rest_composes`: returns 1; output holds `missing: no live fragment provides F9` and the block of the other feature.
  - `test_a_requires_cycle_is_a_finding_and_composes_nothing`: `a` requires `b` requires `a`; prints `requires cycle: a -> b -> a`; returns 1; no `== ` line.
  - `test_a_drifted_fragment_is_printed_and_marked`: the fake `check --json` lists `a`'s path in `suspect` with `anchor src/p.md#@sa changed`; the block header ends with `DRIFTED — re-read and reaffirm`; returns 1.
  - `test_a_gone_segment_is_named_and_the_rest_composes`: `b`'s segment is absent from its file; its block says `segment not found`; `a` composes; returns 1.
  - `test_a_symbol_anchor_prints_where_to_read_it`: anchor `src/x.rs#CONST`; the block says `read it with symbols(name="CONST", path="src/x.rs", include_body=true)`.
  - `test_a_non_live_fragment_is_not_chosen`: the only provider is `dropped`; the feature is missing.

- [ ] **Step 2: Run them to verify they fail.** Run: `python3 -m pytest -q --import-mode=importlib .codescout/box/templates/prompt-engineering/scripts/tests/test_compose.py`. Expected: FAIL.

- [ ] **Step 3: Implement `segment_text`, `split_anchor`, `drifted` and `compose.py`** with `main(argv=None) -> int`: `compose <feature>...` (each word through `resolve`). The steps are spec § The verbs, `compose`, 1–5, with this tie rule: most `part_of` edges, then the shorter segment text (a non-segment anchor counts as longest), then the lower key. Output: a first line `compose: <n> features -> <m> fragments`, one `<feature>: <fragment> (also: …)` line per feature, then one block per fragment, `== <key> — <anchor target>[  DRIFTED — re-read and reaffirm]`, followed by its text. The order is the depth-first post-order over `requires` from each chosen fragment, in the order of the asked features, each fragment once. `drifted` runs once per call, and only when at least one fragment is chosen.

- [ ] **Step 4: Run the tests to verify they pass.** Same command. Expected: all pass; Tasks 1–2 still pass.

- [ ] **Step 5: Commit** `compose.py`, `test_compose.py` and `promptgraph.py` by path: `feat(box): compose verb of the prompt-engineering template`.

### Task 4: The `check` verb

**Files:**
- Create: `.codescout/box/templates/prompt-engineering/scripts/check.py`
- Test: `.../scripts/tests/test_check.py`

**Interfaces:**
- Consumes: Task 1's `Graph`, `live_entries`, `Refused`.
- Produces: `check.py` with `main(argv=None) -> int`, run by the core after its own check. One line per finding, `<key>: <what is wrong>`; exit 0 none, 1 findings, 2 refused.

- [ ] **Step 1: Write the failing tests** in `test_check.py`:
  - `test_a_fragment_with_no_provides_is_a_finding`: `f: provides no feature; add a **Provides:** line`.
  - `test_a_feature_no_live_fragment_provides_is_a_finding`: the only provider is `dropped`; `F: no live fragment provides it`.
  - `test_a_requires_cycle_is_one_finding`: `a → b → a` gives one line `a: requires cycle a -> b -> a` (reported once, at the lowest key of the cycle).
  - `test_a_requires_or_conflicts_target_that_is_not_a_fragment_is_a_finding`: `a: requires F, which is a feature, not a fragment`, and the same with `conflicts with`.
  - `test_a_clean_collection_has_no_findings`: prints nothing; returns 0.
  - `test_check_takes_no_arguments`: returns 2.

- [ ] **Step 2: Run them to verify they fail.** Run: `python3 -m pytest -q --import-mode=importlib .codescout/box/templates/prompt-engineering/scripts/tests/test_check.py`. Expected: FAIL.

- [ ] **Step 3: Implement `check.py`.** It reads the live entries once and one `Graph.node` per entry.

- [ ] **Step 4: Run all template tests.** Run: `python3 -m pytest -q --import-mode=importlib .codescout/box/templates/prompt-engineering/scripts/tests/`. Expected: all pass.

- [ ] **Step 5: Verify the template is a valid bundle.** Run `codescout box new` (the list of templates) and check that `prompt-engineering` is listed with no refusal and the verbs `check`, `compose`, `graph`, `neighbors`, `path`.

- [ ] **Step 6: Commit** `check.py` and `test_check.py` by path: `feat(box): check verb of the prompt-engineering template`.

### Task 5: Make the collection and seed it

**Files:**
- Create (by `codescout box new`): `docs/boxes/context-engineering/architecture/` (readme and the copy of `scripts/`)
- Create (by `codescout box context-engineering/architecture add`): the feature and fragment entries
- Test: `tests/test_prompt_engineering_copies.py`

**Interfaces:**
- Consumes: the template of Tasks 1–4.
- Produces: the live collection; the context-map surface keys it links to are `2026-12-13-every-mcp-client-reads-server-instructions-in-the-system` (the `server_instructions` slice) and `2026-12-13-a-session-reads-the-text-of-its-opening-guide-whole-short-or` (the three opening variants; one entry, three anchors).

- [ ] **Step 1: Write the failing test** `tests/test_prompt_engineering_copies.py`, `test_the_collection_scripts_match_the_template`: every file under `.codescout/box/templates/prompt-engineering/scripts/` (except `__pycache__`) has a byte-identical twin under `docs/boxes/context-engineering/architecture/scripts/`, and the reverse. Run: `python3 -m pytest -q tests/test_prompt_engineering_copies.py`. Expected: FAIL (no collection).

- [ ] **Step 2: Make the collection.** Run: `codescout box new prompt-engineering context-engineering/architecture --title "Prompt engineering graph"`, then the commit lines it prints. Run the test again. Expected: PASS.

- [ ] **Step 3: Write the features.** One `feature` entry per capability below, title naming it, one-line body saying how a reader can tell. The minimum set, from the texts as they are on 2026-12-13:
  - "The prompt tells the agent to verify against the code, never to assume": provided by `bootstrap-verify-at-the-bytes` and `bootstrap-subagent-verify`.
  - "The prompt has the agent load the project's memories before it explores": `bootstrap-read-memory-topics`, `bootstrap-reminder`.
  - "The prompt has the agent run reconnaissance before a contract change": `bootstrap-reconnaissance`, `bootstrap-reminder`.
  - "The prompt routes tracking work to codescout box": `bootstrap-box-tracking`, `bootstrap-subagent-orientation`, `deeper-guidance-box`.
  - One feature per Iron Law of `server_instructions` and one for the navigation quickref; the rest by the readme's size rule.

- [ ] **Step 4: Write the fragments.** One `fragment` entry per segment of the `server_instructions` surface (16 segments, from `server-intro` to `deeper-guidance-scribe`) and of the three opening variants (9 segments), each with `--anchor <file>#@<segment>`, a `**Holds:**` line, `**Part of:**` the surface key above, and `**Provides:**` its features. Read each segment before writing its entry. Do not anchor `src/prompts/guides/iron-laws-detail.md`: no agent reads it at run time (recon entry in the header).

- [ ] **Step 5: Verify the seed.** Run each and check the output:
  - `codescout box context-engineering/architecture check`: `no findings.`, and no line from `check.py`.
  - `codescout box context-engineering/architecture neighbors <verify feature key> --depth 2`: both providing fragments (depth 1, incoming `provides`), and through their outgoing `part_of` the opening-guide surface entry (depth 2).
  - `codescout box context-engineering/architecture compose <verify feature> <tracking feature>`: exit 0; two `<feature>: <fragment> (also: …)` lines; blocks whose text a reader can compare with `src/prompts/guides/project-activation-bootstrap-subagent.md`.
  - `codescout box context-engineering/architecture path <bootstrap-reminder fragment> <bootstrap-subagent-verify fragment>`: a chain through the opening-guide surface entry.
  - `codescout box context-engineering/architecture graph`: every edge once, ending with the titles block.
  Paste each output into the task report.

- [ ] **Step 6: Commit** the test file and any file `box new` or `add` left uncommitted, by path. Entries commit themselves (`commit: new-entries`).

---

## Rulings in this plan (the spec left them open or the code corrected them)

- The helper module lives in `scripts/lib/`, and its tests live in the verb test files (recon entry, first link in the header).
- The seed drops `iron-laws-detail` and restates its done-condition on the real texts (recon entry, second link).
- A `compose` tie goes to the shorter segment text, then the lower key. Shorter text spends fewer tokens, and it lets the subagent's short fragments win over the long guide's.
- Traversal verbs exit 0 on a negative result; only `compose` and `check` exit 1.
- `neighbors` defaults to both directions; depth range 1..5. `path` defaults to 6 hops, range 1..10. Every walk stops after 200 `doc.get` reads (about 140 ms each, measured on 2026-12-13).
- A verb word is a key or a fragment of a key or title of this collection, as the core verbs take an `<entry>`.
