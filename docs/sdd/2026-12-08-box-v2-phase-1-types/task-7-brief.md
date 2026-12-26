### Task 7: Prompt surfaces, spec status, whole-repository check, gate

**Files:**
- Modify: the source of the `box` guide topic (find it: `grep -rn "box new" src/prompts src/tools/guide.rs src/cli/boxes/core.rs` and the `help` text of `new` in `src/cli/boxes/new.rs` `NEW_USAGE`), `docs/superpowers/specs/2026-12-08-box-v2-types-and-roles-design.md` (`**Status:**` line: `Phase 1 built; phases 2-5 open.`)
- Test: the prompt-surface tests that pin guide text (run the full suite)

- [ ] **Also:** in the spec's core-type table, make the natural verbs of `decision` read `accept, adopt, drop` and of `law` read `enforce, drop` (`supersede` and `reaffirm` are core verbs, kept by every type).

- [ ] **Step 2: Update the guide and `NEW_USAGE` text**

State, current situation only: a readme may name `type: <name>` (or `types: [..]`) in place of its type keys; the four core types and their natural verbs; `box new issues|adr|laws|residuals <box>/<collection>` makes a typed collection.

- [ ] **Step 3: Run the gate**

Run: `./scripts/gate.sh`
Expected: every stage passes.

- [ ] **Step 4: Compare `box check` of the base binary and the new binary over this same tree** (Review Focus 1)

Do NOT run `./scripts/rb.sh`: it would install an unmerged binary for every session on this machine. Build with `scripts/with-slot.sh cargo build --no-default-features` and run both binaries from the root of this worktree:

`<base binary> box check --json | jq -S . > before.json` and `<new binary> box check --json | jq -S . > after.json`, then `diff before.json after.json`. The base binary path is given in the dispatch.
Expected: no finding added.

- [ ] **Step 5: Commit** (pathspec: the guide file(s), `src/cli/boxes/new.rs`, the spec).

---

## Not in this plan (later phases of the spec)

- Moving consumers off the `DECISION_KIND` literal to type traits (phase 2).
- `box migrate --types`, local types in `.codescout/box/types/`, `extends`, type install from skill bundles, type `version` aliases for values (phase 3).
- Ledger-default `find`/`list`, result lines, ranking (phase 4).
- report-poc (phase 5).
