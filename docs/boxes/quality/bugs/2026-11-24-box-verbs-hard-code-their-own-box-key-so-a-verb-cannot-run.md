---
kind: entry
status: open
title: Two box verbs hard-code their own box key in code, so they cannot run in a second box
created: 2026-11-24
entry_kind: bug
log:
- '2026-11-24 open created codescout:e92f6828-30de-424b-8042-683a37e13e68'
- '2026-11-24 edited:title codescout:e92f6828-30de-424b-8042-683a37e13e68'
status_since: 2026-11-24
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

**Fix:** the two verbs take the key from `codescout.box.key()`, and help and refusal text is built from the key. A test runs one verb under two keys. STATE 2026-11-25: the two code bindings are done (`note.py` and `albert-feedback/file.py` now pass `codescout.box.key()`, since `658f014a0`). Not done: help and refusal text still names the key literally (for example `prog="codescout box frictions note"` in `.codescout/box/scripts/quality/frictions/note.py`), and no test runs a verb under two keys.

**Tests added:** none yet.

**Resume:** convert `note.py:40` and `albert-feedback/file.py:32` to `codescout.box.key()`; the helper exists.
