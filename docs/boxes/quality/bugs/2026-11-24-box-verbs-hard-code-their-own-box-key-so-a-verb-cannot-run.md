---
kind: entry
status: fixed
title: Two box verbs hard-code their own box key in code, so they cannot run in a second box
closed: 2026-11-25
created: 2026-11-24
entry_kind: bug
log:
- '2026-11-24 open created codescout:e92f6828-30de-424b-8042-683a37e13e68'
- '2026-11-24 edited:title codescout:e92f6828-30de-424b-8042-683a37e13e68'
- '2026-11-25 open -> fixed codescout:e92f6828-30de-424b-8042-683a37e13e68'
status_since: 2026-11-25
---

**Summary:** two verbs name their own box key as a literal in code, and every own verb names it in its help text. Most verbs already find their box through `codescout.box.key()` and `codescout.box.dir()` (`src/cli/py/codescout.py:602-612`); the two that do not cannot run in a second box without an edit. A verb cannot be reused in another box, or shipped once and used by many boxes, without an edit. This blocks the composable box part under discussion in [[2026-11-24-one-box-holds-several-ledgers-and-streams-runtime-takes]].

**Symptom:** `run_verb_with` sets `CODESCOUT_BOX_KEY`, `CODESCOUT_BOX_DIR` and `CODESCOUT_BOX_STATE` for each verb (`src/cli/boxes/run_verb.rs`, the `launch` call in `run_verb_with`). Verbs read them through the helper `codescout.box`: 13 calls in `.codescout/scripts/` (`git grep -nE "box\.(key|dir|state_dir)\(" -- .codescout`). CORRECTION 2026-11-24: the first text of this entry said that no verb reads them. That came from `grep CODESCOUT_BOX_`, which cannot see a call through the helper; a builder-check review found it.

**Reproduction:** at `65446cd9ad88db22d8756fbcb38a90977bf1e467`:

```bash
grep -l CODESCOUT_BOX_ .codescout/scripts/*/*.py   # only tests/test_measure.py
grep -n 'COLLECTION = ' .codescout/scripts/*/*.py
```

**Root cause:** the verbs were written for one box each. Two forms of binding, read line by line:

- In code (the verb acts on the wrong box or path if copied): `.codescout/scripts/frictions/note.py:40` `COLLECTION = "frictions"`, used at line 467 for `doc.create`; `.codescout/scripts/albert-feedback/file.py:32` `COLLECTION = "albert-feedback"`, used at line 231. (`adr/check.py:77` names its own test file in an exclusion list; that is not a binding.)
- In help and refusal text only (`prog=`, usage lines, "run `codescout box frictions`"): `bugs/provenance.py`, `bugs/import.py`, `residuals/measure-usage.py`, `frictions/admit.py`, `frictions/recent.py`, and the rest. Not every verb was read in full; the code-binding list may be incomplete.

**Evidence:** a literal-key count per verb file (a regex count, not a read of each hit): every one of the 14 files holds its key 2 to 9 times, mostly in help text. The two code bindings above were read line by line. The four `frictions` verbs are byte-identical in codescout and claude-plugins (`cmp`), with the key `frictions` in both.

**Fix:** the two verbs take the key from `codescout.box.key()`, and help and refusal text is built from the key. A test runs one verb under two keys. DONE 2026-11-25: the two code bindings pass `codescout.box.key()` (`658f014a0`). Text built at run time names the address too (`be5ca35e7`): the refusals of `admit`, `import` and `provenance`, the command line that `measure-usage` writes into its entry, and the `prog` of `note`, `recent` and `measure-usage`. The module docstrings of the verbs stay literal on purpose: a verb file lives in the folder of its collection (`scripts/<box>/<collection>/`), and the core prints the docstring as text, so a copy to another collection edits the file anyway.

**Tests added:** one test per verb that runs it under a second address, `other/…`: `test_admit.py` (`test_admit_names_the_address_it_runs_under_in_the_unknown_key_refusal`, `…_in_the_clash_refusal`), `test_import.py` and `test_provenance.py` (`test_the_refusal_names_the_address_the_verb_runs_under`), `test_measure_usage.py` (`test_the_command_line_of_the_entry_names_the_address_the_verb_runs_under`). `note` already had `test_note_files_in_the_box_it_runs_in`. All five new tests failed before the change and pass after it. The `prog` of `note` and `recent` reaches no output (`Parser.error` drops it), so no test pins it.

**Resume:** none. Fixed in `658f014a0` and `be5ca35e7`.

## Fix provenance

- **SHA:** `658f014a05e571330286ad7d10d732083172009b` (`experiments`)
- **patch-id:** `1b279717e2cb1590019f2d5ee2c078bede96c272`
- **SHA:** `be5ca35e7ab4e18866ecd45c771185343b6cf829` (`experiments`)
- **patch-id:** `e93f6481296a982a548acf55ad5834918b19ed53`

## Closed

Both code bindings and the run-time text of the six verbs follow `codescout.box.key()`; five tests run a verb under a second address. Module docstrings stay literal, see **Fix**.
