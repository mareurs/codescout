---
kind: entry
status: open
title: 'Inventory of the 73 memory topics for P2: size, reads, citers, sidecars and target of each (2026-12-13)'
created: 2026-12-13
entry_kind: friction
log:
- '2026-12-13 open created codescout:fe51138d-4a63-442e-ae09-6ae7f64fed8d'
status_since: 2026-12-13
---

**Valid:** dated 2026-12-13, at `experiments` after `e648f29a0`; a state, not a verdict.

**What this is:** the inventory that [[2026-12-13-inventory-the-73-memory-topics-for-p2-of-the-repo-memories]] asked for: one row for each of the 73 topics (`.history/` excluded). Read-only; no topic moved.

**Totals:**
- 73 topics, 576,763 B; 22 over 8 KB (11 under `research/`; the other 11 are `architecture`, `artifact-identity-state`, `claude-code-mcp-env`, `conventions`, `development-commands`, `eval-design`, `infra/friction-measurement`, `lsp-worktree-routing-state-20261118`, `test-design-discipline`, `tracker-lifecycle-parked-items`, `wine-windows-test-suite`). `research/` holds 242,440 B.
- Reads: 389 reads that name a topic since 2026-11-13 (the table starts 2026-11-14), plus 18 reads that name none. 8 topics hold 243 of the 389. 23 topics have no read; 13 of those have no citer either: `zz-probe-shared` and 12 under `research/` (the rows with `0/0` reads and `0/0/0/0/0/0` cites in the table).
- First line: 70 of 73 start with an H1 (the ADR said 69). The three without: `codex-hook-content-trust-20261107`, `onboarding`, `zz-probe-shared`. The H1 titles hold 4,573 characters.
- Sidecars: 32 `.anchors.toml`, all tracked; 31 hold anchors and `gotchas` holds a header only. The ADR says 19, so that figure is stale. 4 `.metadata.toml`, 1 tracked.
- Targets (proposals by rule, not rulings): 43 `RL` (all `research/*` except one), 18 `R`, 6 `S`, 4 `L`, 1 `M`, 1 `X`.

**Findings:**
- `gotchas` is already moved: its body is a stub that points to the box `laws` (since 2026-11-23). It still has 19 reads in 12 sessions and 9 files of `src/` that name it, so the stub earns its place. `MEMORY_ROWS` in `src/map/mod.rs` (`development-commands`, `gotchas`, `architecture`, `conventions`, `domain-glossary`, `project-overview`) names it; a move of these five must change the map in the same change.
- `onboarding` (88 B) is not dead: the onboarding flow writes it, its prompt tells the agent to delete it to run again, and the tests in `src/tools/run_command/tests.rs` check it. Its target is `S`.
- `research/python-script-runner-state-20261117` (17 KB, 11 reads) matches the `*-state` rule, so the table marks it `L`, not `RL`. `artifact-identity-state` (41 KB) is the largest topic that has both reads (47) and citers (32 docs); it is the first candidate for an index entry with children.
- `eval-design` (70 KB, 6 reads) is the largest topic and is cited by 41 box files. A move needs `box repoint` for them.
- Citers by class, in topics: 17 are cited by another topic, 28 by a box entry, 41 by a doc, 4 by `CLAUDE.md`, 10 by `src/` and 1 by the hooks. Docs and boxes can be repointed with `box repoint`; `src/` and the hooks need code.

**Columns:** `KB` (`!` = over 8 KB); `reads/sess` = reads since 2026-11-13 / sessions; `cites` = files per class (topics, boxes, docs, CLAUDE.md, src, hooks); `side` A = `.anchors.toml`, M = `.metadata.toml`; `to` = R reference box, RL research ledger, L stream box, S stays, M moved already, X delete.

**Root topics**
|topic|KB|reads/sess|cites T/B/D/C/S/H|side|H1|to|
|-|-|-|-|-|-|-|
|albert-feedback-state|7.1|14/7|0/1/3/0/0/0|A||L|
|architecture|11.4!|46/22|1/4/38/0/7/0|AM||S|
|artifact-identity-state|41.4!|47/21|0/7/32/0/1/0|AM||L|
|bug-triage-2026-10-27|7.9|0/0|0/0/3/0/0/0|||R|
|bug-triage-2026-11-09|5.8|2/2|0/0/1/0/0/0|A||R|
|bug-wave-lessons-20261126|3.1|4/3|0/0/0/0/0/0|A||R|
|cargo-test-lib-skips-integration|2.1|0/0|0/0/4/0/0/0|||R|
|catalog-sql-hazards|5.1|7/6|1/1/8/0/0/0|AM||R|
|claude-code-mcp-env|16.4!|10/8|0/1/9/0/2/0|A||R|
|codex-hook-content-trust-20261107|2.2|2/2|1/0/1/0/0/0||no-H1|R|
|conventions|12.7!|38/18|0/5/21/1/12/0|A||S|
|development-commands|11.3!|38/17|1/3/10/1/3/0|A||S|
|domain-glossary|4.1|3/3|0/0/1/0/1/0|A||S|
|eval-design|70.0!|6/3|0/41/1/0/0/0|A||R|
|fable-tuning|2.0|0/0|0/0/1/0/0/0|A||R|
|gotchas|1.2|19/12|1/10/41/1/9/0|A||M|
|kotlin-lsp-rogue-investigation|1.3|1/1|0/1/1/0/0/0|A||R|
|language-patterns|2.1|0/0|0/0/10/0/1/0|||R|
|lsp-worktree-routing-state-20261118|26.3!|9/5|0/2/1/0/0/0|||L|
|onboarding|0.1|1/1|0/0/8/0/2/0||no-H1|S|
|project-overview|2.6|6/6|0/1/2/0/1/0|AM||S|
|reconnaissance|7.2|0/0|1/1/10/0/0/0|A||R|
|rust-analyzer-watcher-symlink-fanout|3.5|1/1|0/1/0/0/0/0|A||R|
|test-design-discipline|23.5!|4/4|0/2/5/0/0/0|A||R|
|tracker-lifecycle-parked-items|13.6!|16/14|0/3/5/0/0/0|A||R|
|wine-windows-test-suite|15.3!|9/6|0/0/2/0/0/0|||R|
|zz-probe-shared|0.4|0/0|0/0/0/0/0/0||no-H1|X|

**infra/**
|topic|KB|reads/sess|cites T/B/D/C/S/H|side|H1|to|
|-|-|-|-|-|-|-|
|friction-measurement|19.4!|8/6|0/1/7/0/0/2|A||R|
|headroom-trial-and-langfuse|7.3|0/0|0/0/1/0/0/0|A||R|

**research/**
|topic|KB|reads/sess|cites T/B/D/C/S/H|side|H1|to|
|-|-|-|-|-|-|-|
|agent-memory-frameworks|6.2|3/3|1/0/1/0/0/0|||RL|
|box-core-part-1-deferred-20261121|8.4!|6/5|0/0/3/0/0/0|||RL|
|cross-harness-session-messaging|9.9!|1/1|1/0/2/0/0/0|||RL|
|cs-hint-transcript-mining-20261107|6.8|1/1|0/0/0/0/0/0|||RL|
|cs-verified-product-path-20261106|3.8|0/0|0/0/0/0/0/0|A||RL|
|doctor-latency-20261109|5.3|0/0|1/0/2/0/0/0|||RL|
|ecc-codex-pilot-20261109|0.7|0/0|0/0/0/0/0/0|||RL|
|ecc-integration-20261109|4.4|0/0|0/0/0/0/0/0|||RL|
|effort-steering|0.5|5/3|0/0/0/0/0/0|||RL|
|gate-lean-tree-20261031|3.7|1/1|0/0/0/0/0/0|A||RL|
|gate-python-beside-rust-20261105|4.6|0/0|0/0/0/0/0/0|||RL|
|gate-ram-tier-calibration-20261101|3.0|3/3|1/1/0/0/0/0|A||RL|
|gate-speed-20261101|8.4!|1/1|0/0/5/0/0/0|A||RL|
|gate-tmpdir-tmpfs-20261105|2.9|1/1|0/0/0/0/0/0|||RL|
|harder-task-benchmarks-20261104|12.4!|25/25|1/1/0/0/0/0|||RL|
|hint-channel-authority|4.8|3/3|1/0/1/1/0/0|||RL|
|hint-channel-slices-20261105|10.1!|0/0|0/0/0/0/0/0|||RL|
|hint-classes-server-side-20261110|3.7|1/1|0/0/0/0/0/0|A||RL|
|hint-visibility-channels-20261109|11.2!|0/0|1/0/1/0/0/0|||RL|
|loadbearing-mcp-guidance|2.9|1/1|0/1/3/0/0/0|A||RL|
|lsp-cold-start-latency-20261110|3.6|1/1|0/2/2/0/0/0|A||RL|
|managed-agents-interfaces-20261115|8.4!|5/5|0/1/3/0/0/0|A||RL|
|python-script-runner-state-20261117|16.7!|11/8|0/2/5/0/0/0|||L|
|rtk-evaluation|4.6|0/0|0/0/1/0/0/0|A||RL|
|rust-toolchain-upgrade-20261105|6.5|0/0|0/1/3/0/0/0|||RL|
|sakana-fugu-integration|3.5|0/0|0/0/0/0/0/0|||RL|
|session-ask-fork-spike-20261115|2.6|2/2|0/1/0/0/0/0|||RL|
|session-bridge-git-hooks-generalization-20261117|15.7!|4/3|0/1/0/0/0/0|A||RL|
|session-notice-relevance-spike-20261115|3.2|4/4|1/1/0/0/0/0|||RL|
|setup-ab-audit-cs-usage-20261109|3.5|2/2|1/0/4/0/0/0|||RL|
|setup-ab-dense-model-missing-20261109|2.2|0/0|0/0/0/0/0/0|||RL|
|setup-ab-eval|4.7|3/3|2/0/2/0/0/0|||RL|
|setup-ab-eval-fresh-builder-pilot|5.0|3/3|0/0/0/0/0/0|||RL|
|setup-ab-eval-live-screen|8.8!|4/4|0/0/0/0/0/0|||RL|
|setup-ab-eval-token-files|1.7|0/0|0/0/0/0/0/0|||RL|
|setup-ab-fresh-batch2-20261106|1.9|0/0|0/0/0/0/0/0|||RL|
|setup-ab-fresh-corrections-batch1-20261107|1.2|0/0|0/0/0/0/0/0|||RL|
|setup-ab-fresh-onboarding-20261109|1.7|1/1|0/0/0/0/0/0|||RL|
|setup-ab-fresh-replay-20261107|2.1|0/0|0/0/0/0/0/0|||RL|
|setup-ab-fresh-v2-cs-registration-20261110|3.2|1/1|1/0/0/0/0/0|||RL|
|setup-ab-fresh-v2-cs-screen-results-20261111|3.4|2/2|0/0/0/0/0/0|||RL|
|setup-ab-fresh-v2-rep2-20261109|1.2|1/1|0/0/0/0/0/0|A||RL|
|setup-ab-fresh-v2-screen-20261109|1.3|0/0|0/0/0/0/0/0|||RL|
|wake-hook-promotion-20261110|16.4!|2/1|0/1/0/0/0/0|||RL|


**Limits (read before you quote a number):**
- A citation is a line where the name follows `memories/`, `topic=`, `memory ` or `[[`. A topic cited another way (a bare name in prose, a path built in code, a glob) is missed, and a hook that lists every topic is not counted. Read the counts as a lower bound.
- The five profile copies of the plugin (`~/.claude*/`) and the other worktrees are not scanned.
- The `to` column comes from name rules in the script (`*-state` to its stream, `research/` to a ledger, the six `MEMORY_ROWS` stay). It does not read content: rule-like topics such as `test-design-discipline` or `claude-code-mcp-env` may belong in `laws`, not `R`. The operator rules on a target before any move.
- Reads count `memory(action="read")` in `usage.db`. Its first memory row is 2026-11-14, so the window is 29 days.

**Re-run:** `python3 -I docs/boxes/knowledge-log/memory-architecture-session-log/files/2026-12-13-inventory-of-the-73-memory-topics-for-p2-size-reads-citers/inventory.py 30 --md` (the table; no flag prints the JSON). The read query alone: `select json_extract(input_json,'$.topic') t, count(*) from tool_calls where tool_name='memory' and json_extract(input_json,'$.action')='read' and called_at >= '2026-11-13' group by 1` on `./.codescout/usage.db`. Run it from the repo root; it scans `../claude-plugins/codescout-companion` too.
