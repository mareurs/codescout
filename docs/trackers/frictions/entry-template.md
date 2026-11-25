---
kind: tracker
status: active
title: "Frictions — entry template and vocabularies"
tags:
  - frictions
  - template
---

# Frictions — entry template and vocabularies

This tracker holds the template of a friction entry and the vocabularies of its fields. The rules for entries and the verbs are in [the frictions ledger](../../boxes/quality/frictions/readme.md). This file has no entry prefix, so you can edit it directly.

## Vocabularies

**Kind:** `wrong-guidance` · `misleading-output` · `gate-too-strict` · `gate-too-loose` ·
`param-confusion` · `missing-capability` · `silent-failure` · `discoverability` ·
`hint-ineffective` · `latency` · `other`.

**Status:** the statuses are declared in the frontmatter of [the frictions ledger](../../boxes/quality/frictions/readme.md),
and its "Statuses and severity" section says what most of them mean. `fixed-verified` is a terminal
status declared only in the frontmatter: a fix shipped and a re-measurement by
`scripts/friction-probe.py` shows it, with the commit SHA (rule 4 of "Rules for entries" in the
readme). An entry that a fix closes straight from `inbox` has no `FR-N`, and `check` does not ask for one; it asks for one on `open` and `fixing`.

**Severity** (anchored on recovery cost, not on volume): `low` — recovers in one call;
`med` — needs two or more calls, or routes around the tool; `high` — silent wrong result,
lost work, or no recovery.

## Known tags

A tag says where a friction happened. `system` marks a friction that does not come from a codescout tool: a script of this repository's harness, a missing OS package, a broken Python environment. For such an entry, `tool` names the script or the binary (`bundled/fmt-mine.sh`, `python3`), and the admission bar is the same: the command, its exit code and the end of its output.

A tag needs no registration: `note --tag <t>` files an entry with any tag of the right shape, lowercase words joined by hyphens. To keep a new tag, add a bullet here. `check` reports two tags that differ only in spelling, and a tag used once that is not listed here.

- `system` — anything outside a codescout tool: harness scripts, OS packages, the Python environment
- `harness-script` — a script this repository ships, such as `scripts/gate.sh`, `scripts/with-slot.sh` or `bundled/fmt-mine.sh`
- `os-package` — a missing or wrong OS package
- `python-env` — the Python interpreter or its packages
- `edit-tools` — the edit tools: `edit_file`, `edit_code` and the shell routes agents take around them
- `usage-db` — the usage database and the skills or agents that read it

## Template for new entries

**Observed:** what happened, in one or two sentences: the tool, the call, the result, and what you expected instead.

**Query:** the SQL or script that produced each number (rule 1 of "Rules for entries"). An `inbox` entry may leave this label and the next three out. `codescout box frictions admit` refuses until all four are present.

**Window:** the UTC period of the data.

**Corpus:** which rows, and how many. `usage.db` records MCP calls only, so every rate is partial.

**Recovery sample:** at least five rows, and what the next calls were (rule 2 of "Rules for entries"): fixed on the next call, needed two or more calls, routed around, or abandoned. One `- ` line per row, at least five lines:

- row <id>: <what the next calls were>
