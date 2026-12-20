---
kind: entry
status: superseded
title: A bare `pytest` in prompt-engineering collects zero scenario tests, so every "repo baseline green" was silent about the eval code
closed: 2026-12-20
created: 2026-12-17
entry_kind: bug
log:
- '2026-12-17 open created codescout:28c74d07-82b2-4a16-82e4-2beddb82a7ad'
- '2026-12-20 open -> superseded codescout:054d2aa0-e1a8-4cc1-a84d-8027a7417525'
severity: low
status_since: 2026-12-20
---

## F-13 — A bare `pytest` in prompt-engineering collects zero scenario tests, so every "repo baseline green" was silent about the eval code

**Valid:** conditional — pyproject's `testpaths` stops excluding `scenarios/`

**Observed:** 2026-08-25, reconciling a test count that did not add up. Added 9 tests
to `scenarios/hidden-info/test_gates.py`; the repo total moved by 7. The arithmetic
was the tell.

**Expected:** the repo suite covers the scenario code, so "401 passed / 7 deselected"
is evidence the hidden-info checker and gate evaluator are green.

**Got (measured):** `pyproject.toml:36` sets `testpaths = ["tests"]`. A bare
`pytest` collected **408 of 408 node ids under `tests/`, and 0 under `scenarios/`** —
`grep -c '^scenarios/'` on the collect-only output returns zero. The 9 added tests
were not in that number at all, and the ±7 that made me look was unrelated drift in
`tests/`. Every "repo baseline green" figure recorded in this work stream is true,
and is a statement about a different body of code than the one being changed.

**Probable cause:** `testpaths` was set for the harness package before the scenario
suites existed; scenarios are run explicitly by their own tooling. Nothing warns.

**Severity:** med — no wrong code shipped from it, because the scenario suites were
also run directly every round. But it is a standing licence to believe a green number
about the wrong subject, in a repo whose entire job is measurement, and the number is
quoted in commit messages and reports.

**Workaround / correct invocation:**
`\.venv/bin/python -m pytest scenarios/hidden-info/` (300 passed at
`prompt-engineering:cea3fc4`). The `.venv` matters too: a bare `python3 -m pytest`
fails collection with `ModuleNotFoundError: No module named 'prompt_tdd'`, which at
least fails loudly.

**Fix idea:** add `scenarios` to `testpaths`, or state in `CLAUDE.md` that the repo
run excludes them. Not done here — changing collection scope mid-stream would move
every baseline figure at once, which is a change to make deliberately and alone.

**This is the T-13 shape.** *"Every signal was true of 25 lines"* — a trimmed
`cargo test` tail whose `test result: ok` was real and described a fraction of the
run. Here the signal is true of `tests/`. Same defect class, different substrate:
a count is only evidence once you know its denominator.

**Status:** mitigated

**Index row:** | F-13 | A bare `pytest` in prompt-engineering collects zero scenario tests | mitigated |

## Now

Re-checked 2026-12-17: `testpaths = ["tests"]` is unchanged in prompt-engineering `pyproject.toml`, and `addopts` now adds `--import-mode=importlib`. The condition "testpaths stops excluding scenarios/" is not met, so the entry stays valid. See F-19 for the combined-run failure.

**Promoted from:** [[2026-08-25-a-bare-pytest-in-prompt-engineering-collects-zero-scenario]]

## Closed

Moved on 2026-12-20 to the prompt-engineering repository, where the code it describes lives (a bare pytest collects no scenario test (pyproject.toml testpaths)). Its quality/bugs box there holds the entry with the same text, severity and status notes, and from now on it is the entry to read and to update. This is not a defect of codescout code, so nothing is left to do here. The entry was promoted into this box on 2026-12-17 from a work-stream log of the prompt-surface measurement, which keeps its history.
