# Box verbs read the forms other verbs teach (FR-19)

**Status:** approved by the operator, 2026-12-18. **Friction:** [[2026-12-18-box-verbs-do-not-share-one-vocabulary-292-grammar-refusals]] (FR-19). **Amends:** [[2026-11-23-a-box-verb-does-what-the-agent-meant-and-says-what-it]].

## Intent

An agent learns the form of one `codescout box` verb and carries it to the next one. Today each verb refuses a word another verb takes, and each refusal costs a second inference. FR-19 measured 292 such refusals in 7 days over 22 projects (2026-12-11 to 2026-12-18 UTC): `--text` form 119, no such verb 47, status word 39, not a key 33, kind missing 29, not a flag 25. More tracker migrations are coming in consumer projects, and they lean on these verbs.

The ADR above already says a verb that can tell what the agent meant does it and says so in one `note:` line. It kept three cases refused on purpose: `--text` without field and source, a flag the verb has not in a write, a status that fits none. The usage data now shows the first and third cost the most, and in the cases below the reading is deterministic. This design amends the ADR for those cases only.

## Goals

Each repair below answers the call, writes what the agent meant, and prints one `note:` line (or a `notes` entry under `--json`) that names the form it read and the form to use next time. Exit codes keep their contract (0 done, 2 refused and nothing written, 1 failure after a write).

1. **`--text` with one argument.** On a verb that has exactly one free-text field, `--text -` reads that field from stdin, and `--text <literal>` (one argument that is not `-`, and is not followed by a second non-flag argument) takes the literal as that field. Two readings, so still refused: a lone value that is a field name of any box verb (`body`, `reason`, `text`: the agent forgot the `-`), and a lone value that names an existing file (path or literal). `--text - <word>` is left as today. *(Builder check: the designer's call.)* The fields: `close` → `reason`; `now` → `text`; `reaffirm` → `reason`; `add` → `body`; scratch `add` → `body`; scratch `close` → `reason`. `promote` already takes `--text <other> <src>` as body with a note (`src/cli/boxes/promote.rs`, the `text.field != "body"` branch); it gets the one-argument forms too.
2. **A field name another verb uses, on a verb with one free-text field.** `close --text body -` (and scratch `close --text body -`) reads `body` as `reason`; `now --text reason -` reads it as `text`. In a JSON object, `close {"body": ...}` reads as `reason`.
3. **A declared status word given as the verb.** `codescout box <collection> <status> <entry> [--text reason -]` runs `close <entry> <status>` when `<status>` is a terminal status the collection declares and `<entry>` names a live entry. Scratch boxes: `done` and `dropped`.
4. **An entry key, or a read word, where the verb goes.** `codescout box <collection> <entry-key>` (a key of a live, terminal or archived entry of that collection) runs `show <entry-key>`. The read words `read`, `get`, `view`, `cat` followed by an entry run `show`. The words `readme` and `--readme` print the collection's readme (the view `codescout box <collection>` prints). Scratch boxes too.
5. **A declared field at the top level of an `edit` or `add` JSON object.** `edit <entry> '{"status":"x","revisit_by":"2027-03-17"}'` moves each top-level key that the collection declares as a field (and is not one of the verb's own keys) under `fields`. The reserved keys `revisit_by` and `revisit_when`, which no collection declares (`revisit_flag`, `src/cli/boxes/write.rs`), are read as their flags `--revisit_by` / `--revisit_when`. The same holds for the JSON object of `add` (refused today in `entry_of`, `src/cli/boxes/write.rs`). A top-level key that is neither stays refused. *(Builder check: the designer's call.)*
6. **`promote` without `--kind`.** When the target declares the source entry's kind, `promote` takes it. When it does not, the refusal stays (it lists the target's kinds).
7. **Status aliases a collection declares.** A collection readme may declare `status_aliases:` (a map from a word to one of its statuses, e.g. `done: fixed`, `wontfix: dropped`). `close` and `edit --status` read an alias as its status and note it; goal 3 reads an alias as the verb too (`box <collection> done <entry>` with `done: fixed` closes `fixed`). `check` refuses an alias that names no declared status, that shadows a declared status, or that shadows a verb of the collection's types; and (built 2026-12-19) one that is no status word the log can carry (empty, padded, an arrow, a newline) or that is a read or readme word of the verb slot (`read`, `get`, `view`, `cat`, `readme`, `--readme`), which the verb slot reads before a status. Only a collection readme declares aliases in this round; type files (`src/librarian/lifecycle/types/`) do not. No alias is built in: a collection without the map keeps today's refusal, which lists its statuses. *(Builder check: the designer's call.)*

## Non-goals

- A default kind for a kind-less `add` in a ledger with several kinds (the refusal lists them; the project rule that taught the kind-less form was fixed).
- Guessing a verb from a prefix, a case change or an edit distance (the ADR refuses that on purpose).
- Lone `edit --text -` (and `--text <other> <src>`). Explicit `edit --text body SOURCE` and `{"body": ...}` are now supported (amended 2026-12-20); lone `--text -` stays refused because `edit` has multiple text inputs (`old`, `new`, `body`).
- The script verbs of a box (`run_verb_with`) other than the cases in goals 3 and 4.
- New verbs (`lessons` on a recon box made from an older template is a template gap, not a grammar repair).

## Anti-goals

- A repair that writes the wrong field or the wrong status. Each repair must have one reading; when two readings fit, the verb refuses as today.
- A second way to do one job: the repaired forms are read, but help texts, guides and the notes keep teaching one form (`--text <field> -`).
- A note that is longer than the refusal it replaces.

## Constraints

- `src/cli/boxes/mod.rs` and its siblings change often (17 commits from other sessions since 2026-12-14): work in a linked worktree from `experiments`, small commits, merge often.
- Tests that pin a refusal for a repaired case are rewritten to pin the answer and the note (the ADR's Consequences say so). Each repaired case gets a test for the answer, the note text and the `--json` `notes` field; each case that stays refused gets a test that it still refuses.
- Where the refusals are made today: `text_arg` (`src/cli/boxes/write.rs`), the `--text` arm of the argument reader in `src/cli/boxes/write/rewrite.rs`, `change_of` (same file), `text_of` and `run_in` (`src/cli/boxes/scratch.rs`), `run_verb_with` (`src/cli/boxes/run_verb.rs`), `target_planned` (`src/cli/boxes/promote.rs`), `box_close_with` and `box_set_with_tags` (`src/memory/intent/boxes.rs`). `with_notes` (`src/cli/boxes/read.rs`) renders notes.
- A new readme key (`status_aliases`) must be read by the collection schema loader and checked by `check`; reserved field names (see the `revisit_when` problem of 2026-12-18) must not collide.

## Approaches

- **A. Repair at each refusal site (chosen).** Each site above learns its deterministic reading and pushes a note. Small, local changes that follow the ADR's existing pattern (`with_notes`, `take_last`, the promote body note). Cost: seven sites to touch; the cases stay spread over files. Goals 3 and 4 are verb rewrites, so they extend the existing pre-dispatch rewrite of natural verbs (`moved` → `natural::apply`, `src/cli/boxes/mod.rs`, `src/cli/boxes/natural.rs`) rather than `run_verb_with`, which runs late, outside the async write path: the answer, the card and the usage row then agree, as they do for `fix`. That extends one existing mechanism and is not approach B. Precedence: a collection script of the same name wins over goals 3 and 4 (a script is the collection's own word); this differs from natural verbs of a type, which win over scripts today, and stays that way for them. *(Builder check: the designer's call.)*
- **B. One normaliser before dispatch.** Rewrite argv into the canonical form before any verb runs. Lost: it needs each verb's grammar outside the verb, a second source of truth for the same rules.
- **C. Teach instead of repair.** Keep every refusal, fix the hook and guide texts that teach the forms. Lost: every slip still costs a turn; the operator chose to amend the ADR.

## Decided with the operator

- **The first alias map (operator, 2026-12-18).** One consumer collection produced 26 of the 39 status-word refusals: its statuses are `open`, `fixed`, `accepted`, `dropped`, `superseded`, and agents sent `done` (14), `wontfix` (6), `mitigated` (1). This work adds to that collection's readme `status_aliases: {done: fixed, wontfix: dropped, mitigated: accepted}`, after the binary that reads the key is installed there (an unknown readme key must not reach a binary that would refuse to load it). Other collections add their own maps.

## Left to the builder

- The order of the seven goals (by count, `--text` first is the natural start) and how many commits.
- The exact note wording, within the anti-goal on length.
- Whether the read words of goal 4 live in one constant shared by the core and scratch dispatchers.

## Done when

All seven goals hold with tests, `scripts/gate.sh` is green, the ADR's "Still refused" list is amended to match, and one week after the merge the FR-19 query is run again on the same 22 projects and its result is written into FR-19.
