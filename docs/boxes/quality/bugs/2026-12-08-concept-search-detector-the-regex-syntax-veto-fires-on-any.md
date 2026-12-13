---
kind: entry
status: wontfix
title: 'concept-search detector: the regex_syntax veto fires on any regex character, so a natural-language grep with ? or . never scores'
anchors:
- src/concept_search/detect.rs sha256:89ce21f13190d012837b12acd9548484651334b62a79b6fa65612ca37bc441ab
closed: 2026-12-13
created: 2026-12-08
entry_kind: bug
log:
- '2026-12-08 open created codescout:e34a79d8-9715-4b16-862a-ad1d3ab66118'
- '2026-12-13 open -> wontfix codescout:e6dfda01-f5d2-404f-97ef-a5fa26fb08c3'
severity: low
status_since: 2026-12-13
---

**What happens:** `detect` (`src/concept_search/detect.rs`, `REGEX_CHARS`) vetoes a pattern as `regex_syntax` when it contains any of `\ ^ $ . * + ? ( ) [ ] { }`. It does not read the pattern as a regex; one character is enough. Checked with the real detector (`codescout concept-replay`, DETECTOR_VERSION 3, scope project): `where is the index built?` is vetoed `regex_syntax`, score 0.0, while `index the main|has no index|never been indexed` scores 0.8 and passes. So a phrase that ends in `?` or `.`, or starts with `(?i)`, is treated as code, and a symbol alternation such as `approve_write|ApproveWrite|resolve_write_or_capture\(` is stopped before the number of `|` can count.

**Operator hypothesis (decided 2026-12-08):** a grep with many `|` alternatives of symbol names is often a concept check ("where is feature X implemented"), though not always, and the veto for those should be relaxed. Add a weighted signal for a long alternation, and relax `regex_syntax` where the regex characters are only trailing punctuation (`?`, `.`) or a lone `(?i)` prefix.

**Evidence so far:** in this project's `usage.db`, 248 decisions of detector v3: 192 vetoed by scope (101 `scope_file`, 73 `scope_glob`), 28 by `regex_syntax`, 2 scored (both 0.5, below THRESHOLD). The 73 `scope_glob` greps are almost all known-symbol lookups, so the glob veto loses nothing there. Two measurements were started from the existing probe (`simulate`): (1) the long-alternation rule, (2) the share of `regex_syntax` vetoes that are prose with only `?` or `.`; each reports non-self precision against the base rate. Their reports are the input to this work; do not change the veto before reading them.

**Fix direction:** (a) measure first, with the probe's laws (non-self wins, base rate, Wilson interval, n stated); (b) if the data supports it, strip trailing `?`/`.` and a lone `(?i)` before the regex check, and add an `alternation` signal (>= N alternatives, N from the data); (c) bump `DETECTOR_VERSION` (now 3), update the spec table, add a test per rule that fails without it; (d) keep real regex (`\b`, `\s+`, `.*`, groups, `fn\s+`) vetoed. Done in a separate session.

**Measured 2026-12-08 (both rules, probe replay with the real detector v3, 30-day window, non-self wins, Wilson 95%; reports were scratch files, the numbers are kept here):**

- **Long alternation (`|`), codescout, project and path scope.** Plain N>=3: 4.7% [1.3-15.5] (2/43). Light N>=3: 6.6% [3.8-11.1] (12/183). Light N>=5: 10.2% [4.4-21.8] (5/49). Base rates: any pipe-pattern grep 7.9% [6.7-9.2] (145/1837); vetoed non-pipe sample 10.1% [7.3-13.9]; the detector's own fired set at 0.6 is 7.8% [4.1-14.1] (9/116). Every interval contains the base. Precision does not rise with N. The rule overlaps the fired set by about 2%, so it would add searches, about 15 per day (plain N>=3), 57 (light N>=3), 110 with glob. Other projects (claude-plugins, backend-kotlin, eduplanner-ui): every interval contains its base, n 16-50. Of 25 random events most are lookups of names the agent already holds (`fn refusal_of|fn refused\b`), a few read as concept checks. **Result: the hypothesis is not supported. Drop the rule.**
- **`regex_syntax` overreach, codescout.** 6,165 of 65,012 greps are vetoed as regex_syntax. Class A (words plus a lone `(?i)` or `?`/`.`): n 21, 0 wins in 7 searched, 0% [0-35%]; 14 of 21 are vetoed again by `one_word`, `identifier`, `short_word` or `prose` once cleaned. Class B (words plus `\b`, `\s+`, anchors): n 69, 1 win in 38, 2.6% [0.5-13.5%]. Base rate 3.0% [1.8-4.9%]. Only 3 of 36,303 greps ended in `?` and a space: the overreach is real and rare. Class boundaries are the agent's own rules. **Result: measure more before relaxing; leave class B vetoed.**
- **Side finding:** the detector's fired set (7.8%) is not better than an arbitrary grep (8.9% population-weighted); this matches the Task 5 calibration (no separation) and is the open question for the live measure.

**Revised fix direction:** do not add the alternation signal and do not relax the veto on this data. If revisited: strip a lone `(?i)` and a `?`/`.` after a letter and score the cleaned pattern, keep every other veto, and re-measure with `live` data; try a signal other than the `|` count (a repeat grep with different names over the same files).

## Closed

Closed as wontfix on the measurement in this entry (2026-12-08, 30-day window, non-self wins, Wilson 95%). Long alternation: every interval contains the base rate (N>=3 plain 4.7% [1.3-15.5], light N>=5 10.2% [4.4-21.8], base 7.9%), so the rule adds searches without adding precision. `regex_syntax` class A (words plus a lone `(?i)` or `?`/`.`): 0 wins in 7 searched (0% [0-35%]), and 14 of 21 are vetoed again by another rule once cleaned. Class B stays vetoed. The overreach is real but rare (3 of 36,303 greps ended in `?` and a space), so no change to the veto or to `DETECTOR_VERSION`. Reopen only with `live` data and a signal other than the `|` count.
