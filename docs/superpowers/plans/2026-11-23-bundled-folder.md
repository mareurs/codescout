# bundled/ Folder Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Move the 18 files the binary embeds from `scripts/` into a shipped top-level `bundled/` folder, run them from there in the repository too, and make the packaging gate catch the next miss.

**Architecture:** `bundled/` holds exactly the files that `include_str!` embeds from outside `src/` (except the shipped `docs/` exceptions). The binary embeds from it, and the repository's hooks, gate, tests and docs run and cite the same files. `scripts/` keeps only dev tools and stays excluded from the crate.

**Tech Stack:** Rust (`include_str!`, `cargo package`), bash, Python 3 (stdlib only), `scripts/repoint_files.py`.

**Spec:** `docs/superpowers/specs/2026-11-23-bundled-folder-design.md`

## Global Constraints

- Folder name: `bundled/` at the repository root. `Cargo.toml:34` `exclude` stays unchanged; `bundled/` is shipped because it is not listed.
- The 18 files, moved with `git mv`, names unchanged: attribute-red.py, claude_history.py, codex_history.py, file-provenance.py, fmt-mine.sh, fmt_paths.py, history_cache.py, inspect-observations.py, native_provenance.py, native_provenance_fence.py, native_provenance_history.py, native_provenance_policy.py, observation_contract.py, observation_store.py, operation_observations.py, provenance_records.py, session_context.py, write_targets.py.
- No forwarding stub and no second copy stays in `scripts/` (CLAUDE.md IRON LAW 1).
- Work in a linked worktree (`superpowers:using-git-worktrees`); targeted tests per commit (`scripts/with-slot.sh cargo nextest run …`); `./scripts/gate.sh` once at integration; land with `git merge --ff-only`.
- Out of scope: the `codescout-embed` version bump. A packaged build still shows its 6 `E0425`/`E0432` errors after this plan.
- Prose and commit messages in English; cite the fix by SHA and patch-id.

## Review Focus

1. **The commit that moves the files must pass its own hooks.** `scripts/publish-identity.py:9` runs `from session_context import …` and every git hook calls it through `scripts/publish-identity.sh`. Expect: the move commit's hooks run clean. Pinned in Task 2, Step 6.
2. **An agent types `./bundled/fmt-mine.sh` from habit.** Expect: the command fails with "No such file", and `is_foreground_formatter` no longer trusts the old string. Pinned in Task 2, Step 1.
3. **A local test run leaves `bundled/__pycache__/`.** Expect: the membership test ignores untracked files (it lists `git ls-files bundled/`), and `trusted_formatter::verify` still refuses a `__pycache__` beside the helpers, as it did in `scripts/`. Pinned in Task 4, Step 1.
4. **A 19th embedded file added later under `scripts/` or any other excluded path.** Expect: the gate goes red and names the site. Pinned in Task 1, Step 1, and Task 4, Step 1.
5. **A peer session edits a file that cites an old path while the repoint runs.** Expect: `repoint_files.py` skips and reports it, and the integration step repoints it after the peer commits. Pinned in Task 3, Step 4, and Task 5, Step 2.

---

### Task 1: The packaged-includes gate reads the `concat!` form

**Files:**
- Modify: `tests/packaged_includes.rs` (`include_str_literals`, L81-102; its doc comment's "Known blind spot")
- Test: `tests/packaged_includes.rs`

**Interfaces:**
- Produces: `include_str_literals(src: &str) -> Vec<(usize, IncludeTarget)>` where `enum IncludeTarget { RelativeToFile(String), RelativeToManifest(String), Unreadable(String) }`. `escaping_sites` resolves `RelativeToFile` against the file's parent (as now) and `RelativeToManifest` against the package root, stripping the leading `/`. `Unreadable` carries the raw argument text.

- [ ] **Step 1: Write the failing tests**

```rust
#[test]
fn the_scan_reads_a_manifest_dir_concat_argument() {
    let src = "const A: &str = include_str!(concat!(\n    env!(\"CARGO_MANIFEST_DIR\"),\n    \"/scripts/x.py\"\n));\nconst B: &str = include_str!(\"../docs/y.md\");";
    let got = include_str_literals(src);
    assert_eq!(got, vec![
        (1, IncludeTarget::RelativeToManifest("scripts/x.py".into())),
        (5, IncludeTarget::RelativeToFile("../docs/y.md".into())),
    ]);
}

#[test]
fn a_concat_of_anything_but_the_manifest_dir_is_reported_not_skipped() {
    // A form the scan cannot resolve must red the gate, not vanish from the population.
    let got = include_str_literals("include_str!(concat!(env!(\"OUT_DIR\"), \"/x\"))");
    assert!(matches!(got.as_slice(), [(1, IncludeTarget::Unreadable(_))]), "{got:?}");
}
```

`every_escaping_include_str_survives_cargo_package` fails on any `Unreadable` site, naming it.

- [ ] **Step 2: Run them to verify they fail**

Run: `scripts/with-slot.sh cargo nextest run --test packaged_includes`
Expected: compile error (`IncludeTarget` not defined).

- [ ] **Step 3: Implement the parser change and resolve both forms in `escaping_sites`**

Rewrite the doc comment: the blind spot line goes; state the two forms read and that any other form is `Unreadable` and reds the gate.

- [ ] **Step 4: Run the whole test binary**

Run: `scripts/with-slot.sh cargo nextest run --test packaged_includes`
Expected: the two new tests PASS; `every_escaping_include_str_survives_cargo_package` FAILS and lists the `scripts/…` sites of `src/tools/run_command/attribution.rs` and `src/tools/trusted_formatter.rs`. Copy the failure text into the commit message: it is the proof the gate now sees the defect.

- [ ] **Step 5: Commit**

```bash
git add tests/packaged_includes.rs
git commit -m "test(package): the packaged-includes gate reads concat!(env!(\"CARGO_MANIFEST_DIR\"), …) and reds on a form it cannot resolve"
```

### Task 2: Move the 18 files and every caller a commit depends on

**Files:**
- Move: the 18 files, `git mv scripts/<f> bundled/<f>`
- Modify: `src/tools/run_command/attribution.rs` (`EMBEDDED_SCRIPTS` L118-231; tests that read `scripts/`), `src/tools/trusted_formatter.rs` (`SCRIPTS`, `verify`: `root.join("scripts")` ×2 and the `directory == root.join("scripts")` check; `materialize_fixture`), `src/tools/provenance_fence_context.rs:31`, `src/server.rs:7322-7337`, `build.rs` (`DIRTY_SCOPE`: `"scripts"` → `"bundled"`), `bundled/fmt-mine.sh:35`, `scripts/gate.sh:160`, `scripts/git-safe-reset.sh:97`, `scripts/publish-identity.py`
- Test: `src/tools/trusted_formatter_tests.rs`, `src/tools/provenance_fence_context_tests.rs`, `src/tools/run_command/tests.rs`, `src/cli/boxes/write.rs`, `src/librarian/tools/doctor.rs`, `tests/committed_paths.rs` (each builds a `"scripts"` path to a moving file; found by `git grep -lnE '"scripts"'` intersected with the 18 names)

**Interfaces:**
- Consumes: Task 1's gate.
- Produces: the trusted formatter commands are exactly `"bash bundled/fmt-mine.sh"` and `"./bundled/fmt-mine.sh"`. Every later task cites `bundled/<f>`.

- [ ] **Step 1: Write the failing test**

In `src/tools/provenance_fence_context_tests.rs`:

```rust
#[test]
fn only_the_bundled_formatter_command_is_the_foreground_formatter() {
    for cmd in ["bash bundled/fmt-mine.sh", "./bundled/fmt-mine.sh"] {
        assert!(is_foreground_formatter("run_command", &json!({"command": cmd})), "{cmd}");
    }
    for cmd in ["bash bundled/fmt-mine.sh", "./bundled/fmt-mine.sh"] {
        assert!(!is_foreground_formatter("run_command", &json!({"command": cmd})), "{cmd}");
    }
}
```

- [ ] **Step 2: Run it to verify it fails**

Run: `scripts/with-slot.sh cargo nextest run -E 'test(only_the_bundled_formatter_command_is_the_foreground_formatter)'`
Expected: FAIL on `bash bundled/fmt-mine.sh`.

- [ ] **Step 3: `git mv` the 18 files; repoint every `include_str!` site and the paths in the Files list**

- `fmt-mine.sh`: the default becomes `${FMT_MINE_PROVENANCE:-$SCRIPT_DIR/file-provenance.py}`. Keep the override: tests inject a fixture through it.
- `scripts/gate.sh:160`: `"$SCRIPT_DIR/../bundled/session_context.py"`.
- `scripts/git-safe-reset.sh:97`: `$ROOT/bundled/file-provenance.py`.
- `scripts/publish-identity.py`: before the import, `sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "bundled"))`.
- `trusted_formatter::verify`: helpers and the shadowing scan read `root.join("bundled")`; the scan keeps `root` itself.
- Update the string literals in the six test files to `bundled/`.

- [ ] **Step 4: Run the targeted Rust tests**

Run: `scripts/with-slot.sh cargo nextest run --test packaged_includes --test committed_paths -E 'test(/trusted_formatter|provenance_fence_context|attribution|run_command::tests|boxes::write|doctor|provenance_probes_reference_only_real_tool_names/)'`
Expected: PASS, including `every_escaping_include_str_survives_cargo_package`.

- [ ] **Step 5: Prove the package ships the files**

Run: `cargo package --list --allow-dirty -p codescout | grep -c '^bundled/'`
Expected: `18`.

- [ ] **Step 6: Prove the hooks still resolve the identity**

Run: `python3 scripts/publish-identity.py >/dev/null; echo $?` and `bash bundled/fmt-mine.sh --check; echo $?`
Expected: `0` for both (the second exits 0 on a formatted tree).

- [ ] **Step 7: Commit**

```bash
git add -A bundled scripts src build.rs tests/committed_paths.rs
git commit -m "refactor(bundled): the 18 embedded files move to bundled/, which the package ships; the binary and the repository run them from there"
```

The commit's own hooks are the check for Review Focus 1. If a hook fails, stop and fix the caller; do not pass `--no-verify`.

### Task 3: Python tests and every literal citation

**Files:**
- Modify: the 18 Python tests that build `Path(__file__).resolve().parents[1] / "scripts"` for a moving file (`tests/test_codex_native_mcp_history.py`, `test_door_write_targets.py`, `test_harness_formatter.py`, `test_harness_history.py`, `test_harness_provenance.py`, `test_history_cache.py`, `test_native_provenance.py`, `test_native_provenance_fence.py`, `test_native_provenance_history.py`, `test_native_provenance_policy.py`, `test_observation_contract.py`, `test_operation_observations.py`, `test_pid_alive.py`, `test_policy_loop_speedup.py`, `test_python_runner.py`, `test_session_context.py`, `test_stock_observation_acceptance.py`, `test_write_targets_cache.py`)
- Modify: every tracked file `scripts/repoint_files.py` rewrites (about 150 files, 352 lines measured before the move), including `CLAUDE.md`, `src/prompts/mod.rs:3811` (`GATE`), `.codescout/system-prompt.md`, `.github/workflows/ci.yml`, `CONTRIBUTING.md`
- Create: `<scratchpad>/bundled-moves.json` (not committed)

**Interfaces:**
- Consumes: the paths of Task 2.

- [ ] **Step 1: Point each test at `bundled/`**

Name the constant `BUNDLED`. `test_python_runner.py` also names `gate.sh`, which stays in `scripts/`: change only the moving names there.

- [ ] **Step 2: Run the Python tests**

Run: `python3 -m pytest -q tests/test_codex_native_mcp_history.py tests/test_door_write_targets.py tests/test_harness_formatter.py tests/test_harness_history.py tests/test_harness_provenance.py tests/test_history_cache.py tests/test_native_provenance.py tests/test_native_provenance_fence.py tests/test_native_provenance_history.py tests/test_native_provenance_policy.py tests/test_observation_contract.py tests/test_operation_observations.py tests/test_pid_alive.py tests/test_policy_loop_speedup.py tests/test_python_runner.py tests/test_session_context.py tests/test_stock_observation_acceptance.py tests/test_write_targets_cache.py`
Expected: PASS.

- [ ] **Step 3: Dry-run the repoint**

`bundled-moves.json` is `{"moves": {"scripts/<f>": "bundled/<f>", …}, "ids": {}}` for the 18 files.
Run: `python3 scripts/repoint_files.py <scratchpad>/bundled-moves.json --exclude 'docs/evals/data/**' --exclude 'docs/research/data/**'`
Expected: a list of files; no rewrite of a bare module name (`session_context` alone) or of `scripts/gate.sh`. A file listed "for a hand edit" gets one.

- [ ] **Step 4: Apply, then re-grep**

Run the same command with `--apply`. Then: `git grep -nE 'scripts/(<the 18 names joined by |>)' -- ':!docs/evals/data' ':!docs/research/data' ':!.codescout/audit'`
Expected: only files the tool reported as skipped because a peer has them modified. List them for Task 5, Step 2.

Then the path builders the repoint cannot see: `git grep -lnE "[\"']scripts[\"']|/ *\"scripts\"" -- '*.py' '*.rs' '*.sh'`, and for each hit, check by reading whether it joins a moved file name. Expected: none left. (Before the move, this search found only the files listed in Task 2 and this task.)

- [ ] **Step 5: Run the checks that read the rewritten text**

Run: `scripts/with-slot.sh cargo nextest run -E 'test(/prompts::|claude_md_stays_within_its_byte_budget/)'` and `./target/release/codescout audit-doc-refs --no-emit-tracker --fail-on high --json --project .` (after `cargo build --release --bin codescout`)
Expected: PASS, and no `high` finding names `scripts/<moved file>`.

- [ ] **Step 6: Commit**

```bash
git add -u
git commit -m "docs(bundled): every citation of a moved file names bundled/; the Python tests import from bundled/"
```

### Task 4: The membership rule, in both directions

**Files:**
- Modify: `tests/packaged_includes.rs`

**Interfaces:**
- Consumes: `escaping_sites()` from Task 1.
- Produces: `fn membership_violations(embedded: &BTreeSet<String>, bundled: &BTreeSet<String>, shipped_exceptions: &[&str]) -> Vec<String>`. Each line names one file of `bundled/` that nothing embeds, or one escaping embed that is neither under `bundled/` nor a shipped exception.

- [ ] **Step 1: Write the failing tests**

```rust
#[test]
fn membership_flags_both_directions() {
    let embedded = set(["bundled/a.py", "scripts/b.py", "docs/PROGRESSIVE_DISCOVERABILITY.md"]);
    let bundled = set(["bundled/a.py", "bundled/orphan.py"]);
    let got = membership_violations(&embedded, &bundled, &["docs/PROGRESSIVE_DISCOVERABILITY.md"]);
    assert_eq!(got.len(), 2, "{got:?}");
    assert!(got.iter().any(|l| l.contains("bundled/orphan.py")), "{got:?}");
    assert!(got.iter().any(|l| l.contains("scripts/b.py")), "{got:?}");
}

#[test]
fn every_bundled_file_is_embedded_and_every_escaping_embed_is_bundled() {
    // `bundled` comes from `git ls-files bundled/`, so an untracked __pycache__ does not count.
    let got = membership_violations(&embedded_targets(), &tracked("bundled/"), SHIPPED_EXCEPTIONS);
    assert!(got.is_empty(), "{}", got.join("\n"));
}
```

`SHIPPED_EXCEPTIONS` holds the `!docs/…` entries of `Cargo.toml:34` (`docs/PROGRESSIVE_DISCOVERABILITY.md`, `docs/trackers/operator-rules.md`, `docs/issues/_TEMPLATE.md`), read from `Cargo.toml` so the two cannot drift. Test-only embeds (for example `tests/file-provenance.sh` in `src/server.rs`) count as embedded.

- [ ] **Step 2: Run them to verify they fail**

Run: `scripts/with-slot.sh cargo nextest run --test packaged_includes`
Expected: compile error (`membership_violations` not defined).

- [ ] **Step 3: Implement `membership_violations`, `embedded_targets`, `tracked` and the reading of `SHIPPED_EXCEPTIONS`**

- [ ] **Step 4: Run them**

Expected: PASS. Then a control: `touch bundled/orphan.py && git add -N bundled/orphan.py`, rerun, expect FAIL naming `bundled/orphan.py`, then `git rm --cached -q bundled/orphan.py && rm bundled/orphan.py`.

- [ ] **Step 5: Commit**

```bash
git add tests/packaged_includes.rs
git commit -m "test(bundled): bundled/ holds exactly the embedded files, and no embed escapes src/ to anything else"
```

### Task 5: Integration

- [ ] **Step 1: Rebase on `experiments` and run the gate**

Run: `git rebase experiments`, then `./scripts/gate.sh` with `run_in_background=true`.
Expected: green. A red that also fails on `experiments` without this branch is a known red: name its bug, do not fix it here.

- [ ] **Step 2: Repoint what peers held**

Rerun Task 3 Steps 3-4 in the shared checkout for the files reported as skipped, after their owners commit. Commit by exact path.

- [ ] **Step 3: Build the unpacked crate**

Run: `cargo package --no-verify --allow-dirty -p codescout`, unpack it into the scratchpad and run `cargo check --no-default-features` there.
Expected: exit 101 with 0 `couldn't read` lines and exactly the 6 `codescout_embed` errors of the out-of-scope bug.

- [ ] **Step 4: Land and tell the peers**

`git merge --ff-only` into `experiments`. Then `post_notice`: "scripts/<the 18 files> moved to bundled/; run ./bundled/fmt-mine.sh; scripts/gate.sh and the hooks are updated". Push only when asked.

- [ ] **Step 5: Close the bug**

`codescout box bugs provenance 2026-11-23-the-packaged-crate-does-not-compile-18-scripts-files-are <sha>` for the Task 2 commit, then `codescout box bugs close … fixed`. Name the tests added: Task 1 Step 1 and Task 4 Step 1.
