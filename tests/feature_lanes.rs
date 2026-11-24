//! Every feature declared in `Cargo.toml` must have a **decision**: a CI lane that
//! builds it, arrival via `default`, or an explicit exemption with a reason.
//!
//! Why this exists. `server-stack` sat in `[features]` with no lane for an unknown
//! length of time while being the configuration `cargo rb` actually ships (see
//! `.cargo/config.toml`). Every `#[cfg(feature = "server-stack")]` test was therefore
//! never compiled — indistinguishable from a test that does not exist, and worse than
//! an obvious hole, because the files *looked* covered. When the lane was finally run
//! it failed immediately, on a real defect. Full account:
//! `docs/issues/archive/2026-08-08-server-stack-gated-tests-never-compiled-by-any-lane.md`.
//!
//! The point is not that every feature must be tested. Some genuinely cannot be, in
//! CI. The point is that *forgetting* must not be silent: adding a feature without
//! either laning it or exempting it fails here, which forces the decision to be made
//! once rather than skipped forever.

use std::collections::BTreeSet;
use std::path::PathBuf;

/// Features intentionally not **run** in CI, each with the reason.
///
/// Adding an entry here is a real decision — it says "this cannot be *executed* on a CI
/// runner", not "I have not got round to it". Everything currently listed needs external
/// services or language servers installed on the machine; the reasons are Cargo.toml's
/// own, not invented here.
///
/// It does **not** exempt a feature from being *compiled*. `cargo check` needs none of
/// those services, and `every_exempt_feature_is_still_compiled_somewhere` enforces that
/// every entry here keeps a compile lane.
///
/// That distinction is the whole of F-62. This comment used to say an exemption meant
/// "cannot be built on a CI runner"; the five `e2e-*` entries were taken at their word,
/// nothing ever compiled them, and all five stopped compiling at once while `cargo test`
/// reported green — the same bit-rot this file exists to prevent, let in through the
/// escape hatch rather than around it.
const EXEMPT: &[(&str, &str)] = &[
    ("e2e", "meta-feature enabling the e2e-* family below"),
    ("e2e-rust", "needs rust-analyzer installed on the runner"),
    (
        "e2e-python",
        "needs pyright-langserver installed on the runner",
    ),
    (
        "e2e-typescript",
        "needs typescript-language-server installed on the runner",
    ),
    ("e2e-kotlin", "needs kotlin-lsp installed on the runner"),
    ("e2e-java", "needs jdtls installed on the runner"),
    (
        "retrieval-e2e",
        "needs a live Qdrant + TEI/Ollama stack (docker-compose.yml)",
    ),
    (
        "local-embed-dynamic",
        // The narrow claim, deliberately. NOT "it has no test surface of its own" — that
        // asserts there is nothing there to test and would stop the next reader looking.
        // What is true: nothing is gated EXCLUSIVELY on it. Every test it reaches is
        // `cfg(any(feature = "local-embed", feature = "local-embed-dynamic"))`, and the
        // two are mutually exclusive (crates/codescout-embed/src/lib.rs `compile_error!`),
        // so a `cargo test --features local-embed-dynamic` lane would re-run exactly the
        // assertions the local-embed lane already runs. The dynamic backend IS a different
        // code path — dlopen at runtime against statically linked — and that path stays
        // uncovered either way. This exemption buys nothing about the loader; it records
        // that a test lane would not buy anything about it either.
        "no test is gated exclusively on it: every one is cfg(any(local-embed, \
         local-embed-dynamic)) and runs in the local-embed lane, so a test lane here would \
         re-run those same assertions. The dlopen loader itself stays uncovered — see the \
         comment above, which is the part this reason does not fix",
    ),
];

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

/// Every feature named in a `--features <list>` flag in one workflow's text.
///
/// `only_cargo_test` restricts the scan to lines that also RUN tests: `cargo test` or
/// `cargo nextest run` (CI moved its test jobs to nextest on 2026-11-01). `cargo nextest
/// list` is not a run, so it does not count, exactly like `cargo check`; neither does
/// `cargo test --doc`, which runs doctests only. That
/// distinction is the whole point of this function taking text rather than reading the
/// directory: it makes the parser fixture-drivable, so
/// [`the_workflow_scan_distinguishes_check_from_test`] can prove it discriminates against
/// inputs the live workflows do not contain.
///
/// **Scoped to `--features` rather than a substring search.** "librarian" appears in a step
/// *name* ("Seed empty librarian workspace"), so a plain `contains` would mark it covered
/// for a reason that has nothing to do with building it. A guard that passes by accident is
/// the failure mode this whole test exists to prevent.
///
/// **Comment lines never count.** A YAML `#` line that quotes a command (the test job's
/// comment about `cargo test --features local-embed --no-default-features`) is prose about
/// a lane, not a lane. Until 2026-11-08 such a line was scanned like any other, and it was
/// the only text that named `local-embed` on a test-running line: the feature was vouched
/// for by a comment, invisibly, because `default` covered it anyway. Removing it from
/// `default` made that load-bearing, so comments are skipped.
///
/// **Matrix `flags:` entries count when a test line consumes them.** The `test` job runs
/// `cargo nextest run … ${{ matrix.config.flags }}`, so the literal `--features` sits on a
/// separate `flags:` line from the verb. A `flags:` line contributes only when some line in
/// the same text both runs tests and names `matrix.config.flags`; with `only_cargo_test`
/// off it always contributes, being a build either way.
///
/// **Per-line, and that is a stated limitation rather than an oversight.** A command split
/// across lines with a trailing `\` would put `cargo test` and `--features` on different
/// lines, and this would read the flag as untested. No workflow here does that; if one
/// starts, this returns a FALSE NEGATIVE — it under-reports coverage, so the gate refuses a
/// lane that exists rather than passing one that does not. That is the safe direction, and
/// the refusal names the file so the author can see why.
fn features_from_text(text: &str, only_cargo_test: bool) -> BTreeSet<String> {
    fn runs_tests(line: &str) -> bool {
        // `cargo test --doc` runs doctests only, never the feature's tests, so it does not count:
        // a job that has both a nextest step and a doctest step must lose its coverage when the
        // nextest step is deleted.
        (line.contains("cargo test") && !line.contains("--doc"))
            || line.contains("cargo nextest run")
    }
    fn collect(line: &str, found: &mut BTreeSet<String>) {
        let mut rest = line;
        while let Some(idx) = rest.find("--features") {
            rest = &rest[idx + "--features".len()..];
            // The next whitespace-delimited token is the (possibly comma-separated)
            // feature list.
            if let Some(tok) = rest.split_whitespace().next() {
                for f in tok.split(',') {
                    let f = f.trim().trim_matches('"');
                    if !f.is_empty() {
                        found.insert(f.to_string());
                    }
                }
            }
        }
    }

    let mut found = BTreeSet::new();
    let matrix_flags_are_run = text
        .lines()
        .any(|l| runs_tests(l) && l.contains("matrix.config.flags"));
    for line in text.lines() {
        let trimmed = line.trim_start();
        if trimmed.starts_with('#') {
            continue;
        }
        if trimmed.starts_with("flags:") {
            if !only_cargo_test || matrix_flags_are_run {
                collect(line, &mut found);
            }
            continue;
        }
        if only_cargo_test && !runs_tests(line) {
            continue;
        }
        collect(line, &mut found);
    }
    found
}

/// Fold [`features_from_text`] over every `.yml` under `.github/workflows/`.
fn scan_workflows(only_cargo_test: bool) -> BTreeSet<String> {
    let dir = repo_root().join(".github/workflows");
    let mut found = BTreeSet::new();

    let entries =
        std::fs::read_dir(&dir).unwrap_or_else(|e| panic!("cannot read {}: {e}", dir.display()));

    for entry in entries.filter_map(Result::ok) {
        let path = entry.path();
        if path.extension().and_then(|e| e.to_str()) != Some("yml") {
            continue;
        }
        let text = std::fs::read_to_string(&path).unwrap();
        found.extend(features_from_text(&text, only_cargo_test));
    }
    found
}

/// Every feature any CI lane **builds** — `cargo check` and `cargo test` alike.
///
/// This is the right question for [`every_exempt_feature_is_still_compiled_somewhere`],
/// which asks whether an exempt feature still compiles. It is the WRONG question for
/// whether a feature's tests run, and conflating the two is the defect below.
fn features_named_in_workflows() -> BTreeSet<String> {
    scan_workflows(false)
}

/// Every feature a CI lane actually **runs tests for**.
///
/// Added 2026-09-11. Until then one scan answered both questions, so a `cargo check`
/// lane satisfied `every_declared_feature_has_a_lane_or_a_reason` — and `dashboard` sat
/// in exactly that state: built in CI, tests never executed, gate green throughout.
/// Tests behind such a feature are **green by never running**, which no output
/// distinguishes from green by passing.
///
/// The file already drew this line, in one direction only: `EXEMPT` means "cannot be RUN
/// on a runner" and [`every_exempt_feature_is_still_compiled_somewhere`] enforces the
/// compile floor beneath it. Nothing mirrored it to require a non-exempt feature's lane to
/// run anything, so the concept was present in the file that failed to apply it.
/// (`docs/issues/archive/2026-09-11-the-feature-lane-gate-counts-a-compile-only-lane-as-coverage.md`;
/// found by sessionId `b80a27d4-9729-40ef-8c28-ad8982df6d13`, to whom the asymmetry
/// framing belongs.)
fn features_tested_in_workflows() -> BTreeSet<String> {
    scan_workflows(true)
}

/// Transitive closure over `[features]`, from an arbitrary starting set.
fn closure_from(
    features: &toml::Table,
    start: impl IntoIterator<Item = String>,
) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    let mut stack: Vec<String> = start.into_iter().collect();

    while let Some(name) = stack.pop() {
        if !out.insert(name.clone()) {
            continue;
        }
        if let Some(toml::Value::Array(members)) = features.get(&name) {
            for m in members {
                if let Some(s) = m.as_str() {
                    // `dep:foo` and `crate/feat` enable dependencies, not features of
                    // this crate — they can never appear as a `[features]` key.
                    if !s.starts_with("dep:") && !s.contains('/') {
                        stack.push(s.to_string());
                    }
                }
            }
        }
    }
    out
}

/// Everything CI actually **compiles**: the closure of every feature named in a
/// `--features` flag. A lane passing `--features e2e` builds `e2e-python` too, so the
/// raw token set understates coverage wherever a meta-feature is used.
fn compiled_in_ci(features: &toml::Table) -> BTreeSet<String> {
    closure_from(features, features_named_in_workflows())
}

/// `default` plus everything it pulls in, transitively. A feature reached this way is
/// built by any lane that does not pass `--no-default-features`, and the test matrix
/// has such a lane.
fn default_closure(features: &toml::Table) -> BTreeSet<String> {
    closure_from(features, ["default".to_string()])
}

fn declared_features() -> toml::Table {
    let manifest = std::fs::read_to_string(repo_root().join("Cargo.toml")).unwrap();
    let parsed: toml::Table = manifest.parse().expect("Cargo.toml parses as TOML");
    match parsed.get("features") {
        Some(toml::Value::Table(t)) => t.clone(),
        _ => panic!("Cargo.toml has no [features] table"),
    }
}

#[test]
fn every_declared_feature_has_a_lane_or_a_reason() {
    let features = declared_features();
    let via_default = default_closure(&features);
    // The TEST set, not every `--features` mention. A `cargo check` lane proves the
    // feature compiles and says nothing about whether its tests run; treating the two
    // alike is what let `dashboard` carry tests that never executed.
    let via_workflow = closure_from(&features, features_tested_in_workflows());
    let exempt: BTreeSet<&str> = EXEMPT.iter().map(|(f, _)| *f).collect();

    let uncovered: Vec<&String> = features
        .keys()
        .filter(|f| {
            !via_default.contains(*f) && !via_workflow.contains(*f) && !exempt.contains(f.as_str())
        })
        .collect();

    assert!(
        uncovered.is_empty(),
        "these features are declared in Cargo.toml but no CI lane RUNS their tests, and \
         they are not exempt: {uncovered:?}\n\n\
         Pick one:\n  \
         - add a `cargo test --features <name>` step in .github/workflows/ci.yml, or\n  \
         - add the feature to EXEMPT in tests/feature_lanes.rs with the reason its tests \
         cannot run on a runner.\n\n\
         A `cargo check` step is NOT enough here and that is deliberate: it compiles a \
         test target without executing it, so tests behind the feature are green by never \
         running — indistinguishable from green by passing. A check-only lane still \
         satisfies `every_exempt_feature_is_still_compiled_somewhere`, which is the \
         compile question and a different one.\n\n\
         Silently leaving it untested is the option this test removes: `server-stack` was \
         unbuilt while being the configuration `cargo rb` ships, and the first run of its \
         lane failed on a real defect."
    );
}

/// The guard above can only be trusted if its inputs are non-empty. A typo in the
/// workflow directory, an extension change, or a `[features]` rename would make it
/// pass by finding nothing to check — vacuous green, which is exactly the failure this
/// file was written to prevent, reproduced one level up.
#[test]
fn the_guard_is_not_vacuous() {
    let features = declared_features();
    assert!(
        features.len() > 5,
        "expected a populated [features] table, got {}",
        features.len()
    );

    let via_workflow = features_named_in_workflows();
    assert!(
        via_workflow.contains("server-stack"),
        "expected the server-stack lane to be discoverable via --features; \
         found only {via_workflow:?}"
    );

    let via_default = default_closure(&features);
    assert!(
        via_default.contains("remote-embed") && via_default.contains("http"),
        "expected `remote-embed` and `http` to be reached through `default`; \
         closure was {via_default:?}"
    );
    // `librarian` is not a feature: it is compiled into every build, and cargo rejects
    // `--features librarian`. A re-declared feature of that name would let a lane switch the
    // librarian off again, so its absence is pinned.
    assert!(
        !features.contains_key("librarian"),
        "`librarian` is declared as a Cargo feature; the librarian is compiled into \
         every build and `crate::librarian` must not depend on a feature"
    );
    // ...and no workflow passes it as a --features argument (cargo would fail on it). The CI
    // workflow also has a step NAME containing "librarian" ("Seed empty librarian
    // workspace"), so this still proves the scan reads `--features` flags, not substrings.
    assert!(
        !via_workflow.contains("librarian"),
        "`librarian` was matched as a --features argument, or the workflow scan has \
         widened and can now mark features covered by accident"
    );
}

/// The verb split discriminates, proved against a fixture rather than the live corpus.
///
/// A fixture is what makes this real. The live workflows exercise both arms today, but a
/// scan that silently stopped matching `cargo test` would make every feature look uncovered
/// — loud, and caught by the gate itself — while a scan that stopped *distinguishing* would
/// make every check-only lane look tested, which is silent and is the defect this split
/// exists to close. Only the second needs an input the corpus cannot be trusted to hold.
#[test]
fn the_workflow_scan_distinguishes_check_from_test() {
    const FIXTURE: &str = "\
      - run: cargo check --features only-checked --all-targets\n\
      - run: cargo test --features only-tested\n\
      - run: cargo test --features a,b --workspace\n\
      - run: cargo nextest run --features via-nextest --workspace\n\
      - run: cargo nextest list --features only-listed\n\
      - run: cargo test --doc --features only-doc\n\
      - name: mentions only-checked in a step name\n";

    let named = features_from_text(FIXTURE, false);
    let tested = features_from_text(FIXTURE, true);

    assert!(
        named.contains("only-checked") && named.contains("only-tested"),
        "the any-line scan must still see both; it feeds the COMPILE question: {named:?}"
    );
    assert!(
        named.contains("via-nextest") && named.contains("only-listed"),
        "the any-line scan must see the nextest lines too: {named:?}"
    );
    assert!(
        tested.contains("via-nextest"),
        "a `cargo nextest run` lane RUNS tests and must count (the gate and CI moved to \
         nextest on 2026-11-01; without this every nextest feature lane reads as untested): \
         {tested:?}"
    );
    assert!(
        !tested.contains("only-listed"),
        "`cargo nextest list` only lists tests, it runs none — it must NOT count, exactly \
         like `cargo check`: {tested:?}"
    );
    assert!(
        named.contains("only-doc") && !tested.contains("only-doc"),
        "`cargo test --doc` runs only doctests, not the feature's tests, so it must NOT count \
         as a lane that runs them: otherwise deleting the `cargo nextest run` line of a job \
         that also has a doctest step leaves this guard green (final review 2026-11-01): \
         {tested:?}"
    );
    assert!(
        !tested.contains("only-checked"),
        "a `cargo check` lane must NOT count as running tests — this is the whole split: \
         {tested:?}"
    );
    assert!(
        tested.contains("only-tested") && tested.contains("a") && tested.contains("b"),
        "a `cargo test` lane must count, comma lists included: {tested:?}"
    );
    assert!(
        !tested.contains("mentions"),
        "a step NAME is not a lane; the scan has widened past --features: {tested:?}"
    );
}

/// The scan ignores comments and reads matrix `flags:` — proved against fixtures, because the
/// live workflow can no longer be trusted to exercise either arm.
///
/// Both arms exist because of one accident. The `test` job's only literal mention of
/// `cargo test --features local-embed` was a *comment*, and its real lane is a matrix entry
/// (`flags: "--features local-embed --no-default-features"`) consumed by a line that has the
/// verb but not the flag. While `default` covered `local-embed` nobody could tell the guard
/// was passing on the comment. Each assertion below fails on the scanner as it was.
#[test]
fn the_workflow_scan_ignores_comments_and_reads_matrix_flags() {
    const CONSUMED: &str = "\
          - name: lean\n\
            flags: \"--features via-matrix --no-default-features\"\n\
          # `cargo test --features only-commented` shows the crate in the Running lines\n\
          - run: cargo nextest run --workspace ${{ matrix.config.flags }}\n";
    const UNCONSUMED: &str = "\
          - name: orphan\n\
            flags: \"--features orphan-matrix\"\n\
          - run: cargo check --workspace ${{ matrix.config.flags }}\n";

    let tested = features_from_text(CONSUMED, true);
    assert!(
        tested.contains("via-matrix"),
        "a matrix entry consumed by a `cargo nextest run` line is a test lane and must \
         count: {tested:?}"
    );
    assert!(
        !tested.contains("only-commented"),
        "a comment that quotes a command is prose, not a lane; the scan counted it: {tested:?}"
    );
    assert!(
        features_from_text(CONSUMED, false).contains("via-matrix"),
        "the any-line scan feeds the compile question and must see the matrix flag too"
    );

    let tested = features_from_text(UNCONSUMED, true);
    assert!(
        !tested.contains("orphan-matrix"),
        "a matrix entry that only a `cargo check` line consumes builds the feature and runs \
         nothing; it must NOT count as a test lane: {tested:?}"
    );
    assert!(
        features_from_text(UNCONSUMED, false).contains("orphan-matrix"),
        "it is still a build, so the compile question must see it"
    );
}

/// The `run:` steps in one workflow's text that run `cargo nextest run` without `--no-fail-fast`.
///
/// nextest stops at the first failed TEST by default; the old `cargo test` stopped only after
/// the failed test BINARY. The gate passes `--no-fail-fast` so every failure is visible
/// (docs/conventions/gate-ordering.md, "Why the test lanes run nextest"), and CI must too: a
/// red CI run that shows one failure costs a second run to see the next. Only `run:` steps
/// are scanned, so a comment that quotes the command does not trip it.
fn nextest_runs_without_no_fail_fast(text: &str) -> Vec<String> {
    text.lines()
        .map(str::trim)
        .filter(|l| l.starts_with("- run:") && l.contains("cargo nextest run"))
        .filter(|l| !l.contains("--no-fail-fast"))
        .map(str::to_string)
        .collect()
}

#[test]
fn the_no_fail_fast_scan_flags_only_run_steps_without_the_flag() {
    const FIXTURE: &str = "\
      # cargo nextest run --workspace is quoted in a comment and must not count\n\
      - run: cargo nextest run --workspace --no-fail-fast\n\
      - run: cargo nextest run --features dashboard --all-targets\n\
      - run: cargo nextest list --features x\n\
      - run: cargo test --doc\n";
    assert_eq!(
        nextest_runs_without_no_fail_fast(FIXTURE),
        vec!["- run: cargo nextest run --features dashboard --all-targets".to_string()],
        "exactly the one run step without the flag"
    );
}

#[test]
fn every_nextest_run_in_ci_keeps_every_failure_visible() {
    let dir = repo_root().join(".github/workflows");
    let mut missing = Vec::new();
    let mut seen = 0usize;
    for entry in std::fs::read_dir(&dir)
        .unwrap_or_else(|e| panic!("cannot read {}: {e}", dir.display()))
        .filter_map(Result::ok)
    {
        let path = entry.path();
        if path.extension().and_then(|e| e.to_str()) != Some("yml") {
            continue;
        }
        let text = std::fs::read_to_string(&path).unwrap();
        seen += text
            .lines()
            .filter(|l| l.trim().starts_with("- run:") && l.contains("cargo nextest run"))
            .count();
        for line in nextest_runs_without_no_fail_fast(&text) {
            missing.push(format!("{}: {line}", path.display()));
        }
    }
    assert!(
        seen > 0,
        "no `cargo nextest run` step found in any workflow: the scan has stopped matching, and \
         this guard would pass for a reason that has nothing to do with the flag"
    );
    assert!(
        missing.is_empty(),
        "these CI steps run nextest without `--no-fail-fast`, so a red run shows only its first \
         failure and the job stops before its doctest step:\n{}",
        missing.join("\n")
    );
}
/// The `cargo test … --doc` steps in one workflow's text that are not guarded by
/// `if: ${{ !cancelled() }}`.
///
/// A GitHub Actions step runs only if every earlier step of its job succeeded, so without the
/// guard a red nextest step would skip the doctest step and hide its failures, the opposite of
/// what `gate.sh` does (it runs both and combines the exits). The guard must be in the same
/// step as the `run:` line: the step item starts at a `- ` line and ends at the next one.
fn doc_steps_without_cancelled_guard(text: &str) -> Vec<String> {
    let mut guarded = false;
    let mut out = Vec::new();
    for line in text.lines().map(str::trim) {
        if line.starts_with("- ") {
            guarded = false;
        }
        if line.contains("!cancelled()") {
            guarded = true;
        }
        let is_run = line.starts_with("run:") || line.starts_with("- run:");
        if is_run && line.contains("cargo test") && line.contains("--doc") && !guarded {
            out.push(line.to_string());
        }
    }
    out
}

#[test]
fn the_doc_step_scan_flags_only_unguarded_doc_steps() {
    const FIXTURE: &str = "\
      - run: cargo nextest run --workspace --no-fail-fast\n\
      - name: Doctests, guarded\n\
        if: ${{ !cancelled() }}\n\
        run: cargo test --workspace --doc\n\
      - run: cargo test --doc --features unguarded\n\
      - if: ${{ !cancelled() }}\n\
        run: cargo test --doc --features guarded-first-line\n\
      - name: not a doc step\n\
        run: cargo test --workspace\n";
    assert_eq!(
        doc_steps_without_cancelled_guard(FIXTURE),
        vec!["- run: cargo test --doc --features unguarded".to_string()],
        "exactly the one doctest step with no guard in its own step"
    );
}

#[test]
fn every_ci_doctest_step_runs_even_when_nextest_is_red() {
    let dir = repo_root().join(".github/workflows");
    let mut unguarded = Vec::new();
    let mut seen = 0usize;
    for entry in std::fs::read_dir(&dir)
        .unwrap_or_else(|e| panic!("cannot read {}: {e}", dir.display()))
        .filter_map(Result::ok)
    {
        let path = entry.path();
        if path.extension().and_then(|e| e.to_str()) != Some("yml") {
            continue;
        }
        let text = std::fs::read_to_string(&path).unwrap();
        seen += text
            .lines()
            .map(str::trim)
            .filter(|l| l.contains("cargo test") && l.contains("--doc") && l.contains("run:"))
            .count();
        for line in doc_steps_without_cancelled_guard(&text) {
            unguarded.push(format!("{}: {line}", path.display()));
        }
    }
    assert!(
        seen > 0,
        "no `cargo test --doc` step found in any workflow: the scan has stopped matching, and \
         this guard would pass for a reason that has nothing to do with the guard"
    );
    assert!(
        unguarded.is_empty(),
        "these doctest steps have no `if: ${{{{ !cancelled() }}}}`, so a red nextest step before \
         them in the same job skips them and hides their failures:\n{}",
        unguarded.join("\n")
    );
}

/// The split is not inert on the LIVE corpus either.
///
/// Separate from the fixture test above on purpose: that one proves the parser can tell the
/// two apart, this one proves the distinction still finds something to separate here. If
/// every lane became `cargo test`, the two sets would coincide and the strengthened gate
/// would be indistinguishable from the old one — passing for a reason that has nothing to
/// do with it working.
#[test]
fn the_verb_split_still_separates_the_live_lanes() {
    let named = features_named_in_workflows();
    let tested = features_tested_in_workflows();

    assert!(
        !tested.is_empty(),
        "no feature is named on a `cargo test` line — the scan has stopped matching, and \
         `every_declared_feature_has_a_lane_or_a_reason` would now reject every feature"
    );
    assert!(
        tested.is_subset(&named),
        "the tested set must be a subset of the named set; it is built from a strictly \
         narrower filter over the same text. tested={tested:?} named={named:?}"
    );

    let check_only: BTreeSet<&String> = named.difference(&tested).collect();
    assert!(
        !check_only.is_empty(),
        "every feature named in CI is now on a `cargo test` line, so this split separates \
         nothing and the gate above cannot be failing for the reason it claims. If that is \
         a real state of the world rather than a broken scan, this assertion is the one to \
         delete — deliberately, and with the EXEMPT list re-read, because it is what tells \
         you the distinction still has work to do."
    );
}

/// An exemption says a feature cannot be **run** on a CI runner. It does not say the
/// feature cannot be **compiled** there, and those are different claims: every reason
/// in `EXEMPT` names a missing service or language server, which is a reason not to
/// execute the tests — `cargo check` needs none of them.
///
/// The project already learned this once. `retrieval-e2e` stays exempt from running
/// and is compiled by the `feature-check` lane anyway, after 4 call sites rotted under
/// a signature change with nothing to catch it. The lesson was written into that job's
/// comment and not applied to the five `e2e-*` lanes — which then stopped compiling
/// **entirely**: `ToolContext` grew a field, `tests/e2e/harness.rs` never got it, and
/// `cargo test` stayed green throughout, because nothing builds a feature-gated target
/// that no lane names. Found by accident on 2026-08-26, not by any gate.
/// `docs/trackers/archive/bug-fix-session-log.md` F-62.
#[test]
fn every_exempt_feature_is_still_compiled_somewhere() {
    let features = declared_features();
    let compiled = compiled_in_ci(&features);

    let uncompiled: Vec<&str> = EXEMPT
        .iter()
        .map(|(f, _)| *f)
        .filter(|f| !compiled.contains(*f))
        .collect();

    assert!(
        uncompiled.is_empty(),
        "these features are exempt from RUNNING in CI, but nothing compiles them \
         either: {uncompiled:?}\n\n\
         A reason like \"needs <language server> on the runner\" justifies not \
         executing the tests. It does not justify never building them: a feature-gated \
         target that no lane names is indistinguishable from a target that does not \
         exist, and it rots silently while `cargo test` reports green.\n\n\
         Add a `cargo check --features <name> --all-targets` step to the \
         `feature-check` job in .github/workflows/ci.yml — naming a meta-feature \
         covers the whole family it enables."
    );
}

/// The ONNX backends must stay **out of the default feature set**: `local-embed` is opt-in.
///
/// This pins a decision, so it is allowed to be inconvenient. `local-embed` was in `default`
/// from 2026-09-17 to 2026-11-08, put there because `default_embed_model()` names a `local:`
/// model and a lean default could not construct it. It left again because a stripped release
/// binary was 61.9 MiB with it and 40.3 MiB without (2026-11-08, +53%) for deployments that
/// embed over HTTP, and because `ort` ships no prebuilt for `x86_64-pc-windows-gnu`. The cost
/// was accepted knowingly: a default build with no `[embeddings]` config now fails at index
/// time
/// with a hint naming both ways out, which
/// `a_default_build_fails_on_the_default_model_with_both_remedies` (src/retrieval/client.rs)
/// pins. `docs/trackers/ledgers/adr/2026-11-23-local-embed-is-opt-in-the-onnx-backends-stay-out-of-the.md` has the account.
///
/// Without this, re-adding `local-embed` to `default` is a one-word edit that turns every
/// lean lane's coverage of the failure contract off (that test is `cfg`-gated to builds with
/// no local backend) and breaks `scripts/build-windows.sh`'s windows-gnu spelling. This
/// reds instead.
///
/// It reads the MANIFEST rather than a cfg, for the reason its predecessor did: a cfg-gated
/// form switches itself off under exactly the change it guards.
///
/// To reverse the decision on purpose, change `default` in `Cargo.toml`, supersede the ADR,
/// reconcile `.cargo/config.toml`, `scripts/build-windows.sh` and `scripts/gate.sh`, and
/// replace this test with the guard the old reasoning needs (a default feature set that can
/// construct `default_embed_model()`; see `git log -S the_default_feature_set_can_construct`).
#[test]
fn the_onnx_backends_are_opt_in_not_default() {
    let features = declared_features();

    // Non-vacuity controls: the two features must still be declared, and the closure must
    // contain its own seed. A rename of either, or a parse of something that is not the
    // `[features]` table, would make the loop below pass by checking nothing.
    for f in ["local-embed", "local-embed-dynamic"] {
        assert!(
            features.contains_key(f),
            "`{f}` is no longer declared in [features], so this guard is standing in front \
             of nothing. If it was renamed, update this test; if it was removed, delete it."
        );
    }
    let defaults = default_closure(&features);
    assert!(
        defaults.contains("default"),
        "the default closure must contain its own seed; got {defaults:?}"
    );

    for f in ["local-embed", "local-embed-dynamic"] {
        assert!(
            !defaults.contains(f),
            "`{f}` is in the default feature closure {defaults:?}.\n\
             The ONNX backends are opt-in on purpose: a stripped release binary was 21.6 MiB \
             (53%) larger with `local-embed` (2026-11-08) and `ort` has no prebuilt for \
             x86_64-pc-windows-gnu. See the comment on `default` in Cargo.toml and \
             docs/trackers/ledgers/adr/2026-11-23-local-embed-is-opt-in-the-onnx-backends-stay-out-of-the.md.\n\
             If you are reversing that decision, the doc comment on this test lists what \
             must change with it."
        );
    }
}
