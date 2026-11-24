---
kind: entry
status: open
title: Box verbs hard-code their own box key, so a verb cannot run in a second box
created: 2026-11-24
entry_kind: bug
log:
- '2026-11-24 open created codescout:e92f6828-30de-424b-8042-683a37e13e68'
status_since: 2026-11-24
---

**Summary:** every own verb of a box names its box key as a literal, in code or in its help text, and none reads the key the runtime gives it. A verb cannot be reused in another box, or shipped once and used by many boxes, without an edit. This blocks the composable box part under discussion in [[2026-11-24-one-box-holds-several-ledgers-and-streams-runtime-takes]].

**Symptom:** `run_verb_with` sets `CODESCOUT_BOX_KEY`, `CODESCOUT_BOX_DIR` and `CODESCOUT_BOX_STATE` for each verb (`src/cli/boxes/run_verb.rs`, the `launch` call in `run_verb_with`). No box verb reads them: `grep -c CODESCOUT_BOX_` is 0 in all 14 verb files of codescout and claude-plugins.

**Reproduction:** at `65446cd9ad88db22d8756fbcb38a90977bf1e467`:

```bash
grep -l CODESCOUT_BOX_ .codescout/scripts/*/*.py   # only tests/test_measure.py
grep -n 'COLLECTION = ' .codescout/scripts/*/*.py
```

**Root cause:** the verbs were written for one box each. Two forms of binding, read line by line:

- In code (the verb acts on the wrong box or path if copied): `.codescout/scripts/frictions/note.py:40` `COLLECTION = "frictions"`; `.codescout/scripts/albert-feedback/file.py:32` `COLLECTION = "albert-feedback"`; `.codescout/scripts/adr/check.py:77` names `.codescout/scripts/adr/tests/test_check.py`.
- In help and refusal text only (`prog=`, usage lines, "run `codescout box frictions`"): `bugs/provenance.py`, `bugs/import.py`, `residuals/measure-usage.py`, `frictions/admit.py`, `frictions/recent.py`, and the rest. Not every verb was read in full; the code-binding list may be incomplete.

**Evidence:** a literal-key count per verb file (a regex count, not a read of each hit): every one of the 14 files holds its key 2 to 9 times, and none holds `CODESCOUT_BOX_`. The four `frictions` verbs are byte-identical in codescout and claude-plugins (`cmp`), with the key `frictions` in both.

**Fix:** a verb reads its key, folder and state from `CODESCOUT_BOX_KEY`, `CODESCOUT_BOX_DIR` and `CODESCOUT_BOX_STATE`, and builds its help and refusal text from the key. A test runs one verb under two keys. Not started.

**Tests added:** none yet.

**Resume:** decide with the box-part design whether the fix is per verb or a helper in the `codescout` Python module that every verb uses.
