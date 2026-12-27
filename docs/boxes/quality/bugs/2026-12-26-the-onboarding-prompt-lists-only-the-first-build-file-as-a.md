---
kind: entry
status: fixed
title: The onboarding prompt lists only the first build file as a key file, so a Makefile beside pyproject.toml is not named
closed: 2026-12-27
created: 2026-12-26
entry_kind: bug
log:
- '2026-12-26 open created codescout:59df1e7e-f75a-4a41-b086-16e868a5d3b5'
- '2026-12-27 open -> taken codescout:59df1e7e-f75a-4a41-b086-16e868a5d3b5'
- '2026-12-27 taken -> fixed codescout:59df1e7e-f75a-4a41-b086-16e868a5d3b5'
severity: low
status_since: 2026-12-27
---

**Symptom:** a real first run on 2026-12-26 (sample repository with `pyproject.toml` and a `Makefile`): "Key files to read:" named `README.md` and `pyproject.toml`, not the `Makefile`, which holds the test and lint commands that `development-commands` must record. The agent found it by itself. In the same run `Entry points: none`, although `pyproject.toml` declares `[project.scripts] wordcount`.

**Cause:** `gather_project_context` in `src/tools/onboarding.rs` stops at the first name of its `build_files` list, and `build_key_files` names that one. Entry points come from a list of candidate file names, not from the manifest.

**Fix idea:** name every build file of the list that exists.

## Closed

Fixed in `d3c5e7eaf` (merged into `experiments` at `51e98cafa`). The gathered data, the memory `onboarding` and the response name every build file of the list that exists. The entry points include the files behind `[project.scripts]` of `pyproject.toml`, at the root or under `src/`.

**Fix provenance**

- **SHA:** `d3c5e7eaffab1ff3c92afa6d579b0801d51ac046` (`experiments`)
- **patch-id:** `d9ad179ef0cc0cbb855ce7cea4e4679592e130dd`
