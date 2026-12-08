---
kind: entry
status: open
title: 'concept-search detector: the regex_syntax veto fires on any regex character, so a natural-language grep with ? or . never scores'
created: 2026-12-08
entry_kind: bug
log:
- '2026-12-08 open created codescout:e34a79d8-9715-4b16-862a-ad1d3ab66118'
severity: low
status_since: 2026-12-08
anchors:
- src/concept_search/detect.rs sha256:89ce21f13190d012837b12acd9548484651334b62a79b6fa65612ca37bc441ab
---

**What happens:** `detect` (`src/concept_search/detect.rs`, `REGEX_CHARS`) vetoes a pattern as `regex_syntax` when it contains any of `\ ^ $ . * + ? ( ) [ ] { }`. It does not read the pattern as a regex; one character is enough. Checked with the real detector (`codescout concept-replay`, DETECTOR_VERSION 3, scope project): `where is the index built?` is vetoed `regex_syntax`, score 0.0, while `index the main|has no index|never been indexed` scores 0.8 and passes. So a phrase that ends in `?` or `.`, or starts with `(?i)`, is treated as code, and a symbol alternation such as `approve_write|ApproveWrite|resolve_write_or_capture\(` is stopped before the number of `|` can count.

**Operator hypothesis (decided 2026-12-08):** a grep with many `|` alternatives of symbol names is often a concept check ("where is feature X implemented"), though not always, and the veto for those should be relaxed. Add a weighted signal for a long alternation, and relax `regex_syntax` where the regex characters are only trailing punctuation (`?`, `.`) or a lone `(?i)` prefix.

**Evidence so far:** in this project's `usage.db`, 248 decisions of detector v3: 192 vetoed by scope (101 `scope_file`, 73 `scope_glob`), 28 by `regex_syntax`, 2 scored (both 0.5, below THRESHOLD). The 73 `scope_glob` greps are almost all known-symbol lookups, so the glob veto loses nothing there. Two measurements were started from the existing probe (`simulate`): (1) the long-alternation rule, (2) the share of `regex_syntax` vetoes that are prose with only `?` or `.`; each reports non-self precision against the base rate. Their reports are the input to this work; do not change the veto before reading them.

**Fix direction:** (a) measure first, with the probe's laws (non-self wins, base rate, Wilson interval, n stated); (b) if the data supports it, strip trailing `?`/`.` and a lone `(?i)` before the regex check, and add an `alternation` signal (>= N alternatives, N from the data); (c) bump `DETECTOR_VERSION` (now 3), update the spec table, add a test per rule that fails without it; (d) keep real regex (`\b`, `\s+`, `.*`, groups, `fn\s+`) vetoed. Done in a separate session.
