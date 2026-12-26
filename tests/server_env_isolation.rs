//! Guards against tests constructing `CodeScoutServer` with the real process environment.
//!
//! `CodeScoutServer::from_parts` and `CodeScoutServer::new` read `ServerEnv::from_env()`, which
//! resolves the real per-user state directory (`~/.local/state/codescout/servers/`,
//! `guide_hints/`, `guide_rearm/`) and publishes a live rendezvous slot for the test process.
//! A live server's sweep then treats the test slot as a dead server and moves it to `ended.log`.
//! See `docs/boxes/quality/bugs/2026-12-25-tests-locked-and-readonly-tests-build-a-server-with-the-real.md`
//! and `docs/conventions/test-env-isolation.md`.
//!
//! **Why a source scan rather than `#[cfg(not(test))]`.** `run_with_options` in `src/server.rs`
//! calls `CodeScoutServer::from_parts` from the library crate, which is compiled with `cfg(test)`
//! during `cargo test --lib`, and integration tests under `tests/` link against the `not(test)`
//! library. One workspace-wide source scan covers unit tests, inline tests inside `src/server.rs`,
//! and integration tests under `tests/` with a single mechanism.
//!
//! **Why the needles are assembled with `concat!`.** A scanner looking for a token cannot spell
//! that token literally without matching itself (`CLAUDE.md` § *Parsers Over a Namespace*).

use std::path::{Path, PathBuf};

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

/// Roots to scan, relative to the repo. Explicit rather than a root walk so `.worktrees/` is
/// never scanned (same reason as `tests/env_mutation_isolation.rs` and `tests/safety_comments.rs`).
const ROOTS: [&str; 3] = ["src", "crates", "tests"];

/// The one production file allowed to call `CodeScoutServer::from_parts`, and the exact number
/// of production call sites it holds (the `"stdio"` and `"http"` transport arms of
/// `run_with_options`). Pinning the exact count prevents a new `#[cfg(test)]` helper placed above
/// `mod tests` from hiding behind a file-level allowlist, and doubles as a non-vacuity check.
const SERVER_FILE: &str = "src/server.rs";
const EXPECTED_PROD_SITES: usize = 2;

/// Minimum `CodeScoutServer::from_parts_with_env(` calls expected across `src/`, as a second
/// non-vacuity control that the walk and needle still see real server tests.
const MIN_ISOLATED_CALLS: usize = 25;

fn forbidden_needles() -> [String; 2] {
    [
        concat!("CodeScoutServer::", "from_parts(").to_string(),
        concat!("CodeScoutServer::", "new(").to_string(),
    ]
}

fn self_needles() -> [String; 2] {
    [
        concat!("Self::", "from_parts(").to_string(),
        concat!("Self::", "new(").to_string(),
    ]
}

fn isolated_needle() -> String {
    concat!("CodeScoutServer::", "from_parts_with_env(").to_string()
}

fn rust_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if entry.file_name() == "target" {
            continue;
        }
        if path.is_dir() {
            rust_files(&path, out);
        } else if path.extension().is_some_and(|e| e == "rs") {
            out.push(path);
        }
    }
}

/// 0-indexed line where `src/server.rs`'s inline test section starts: the first `#[cfg(test)]`
/// directly preceding a `mod` declaration.
fn first_cfg_test_mod_line(lines: &[&str]) -> Option<usize> {
    let mut saw_cfg_test = false;
    let mut cfg_line = 0;
    for (i, line) in lines.iter().enumerate() {
        let t = line.trim_start();
        if t.is_empty() || t.starts_with("//") {
            continue;
        }
        if t.starts_with("#[") {
            if t == "#[cfg(test)]" {
                if !saw_cfg_test {
                    cfg_line = i;
                }
                saw_cfg_test = true;
            }
            continue;
        }
        if saw_cfg_test {
            let after_pub = t.strip_prefix("pub").map_or(t, |r| {
                let r = r.trim_start();
                if r.starts_with('(') {
                    r.split_once(')').map_or(r, |(_, rest)| rest).trim_start()
                } else {
                    r
                }
            });
            if after_pub.starts_with("mod ") {
                return Some(cfg_line);
            }
            saw_cfg_test = false;
        }
    }
    None
}

/// Scan one file's source and return `(production_sites, offending_sites)` as 1-indexed lines.
///
/// Only `SERVER_FILE` before its first `#[cfg(test)] mod` may contain `CodeScoutServer::from_parts(`;
/// every other occurrence of `CodeScoutServer::from_parts(` or `CodeScoutServer::new(` (and any
/// `Self::from_parts(` or `Self::new(` inside `SERVER_FILE`'s test section) is an offender.
fn scan_source(rel: &str, text: &str) -> (Vec<usize>, Vec<usize>) {
    let needles = forbidden_needles();
    let self_calls = self_needles();
    let lines: Vec<&str> = text.lines().collect();
    let is_server_file = rel == SERVER_FILE;
    let test_start = if is_server_file {
        first_cfg_test_mod_line(&lines).unwrap_or(lines.len())
    } else {
        0
    };

    let mut prod = Vec::new();
    let mut offenders = Vec::new();
    for (i, line) in lines.iter().enumerate() {
        if line.trim_start().starts_with("//") {
            continue;
        }
        let hits_from_parts = line.contains(needles[0].as_str());
        let hits_new = line.contains(needles[1].as_str());
        let hits_self_in_tests = is_server_file
            && i >= test_start
            && self_calls.iter().any(|n| line.contains(n.as_str()));

        if is_server_file && i < test_start {
            if hits_from_parts {
                prod.push(i + 1);
            }
            if hits_new {
                offenders.push(i + 1);
            }
        } else if hits_from_parts || hits_new || hits_self_in_tests {
            offenders.push(i + 1);
        }
    }
    (prod, offenders)
}

/// Scan the workspace and return `(server_prod_lines, offenders, isolated_call_count)`.
fn scan_workspace() -> (Vec<usize>, Vec<(String, usize)>, usize) {
    let root = repo_root();
    let isolated = isolated_needle();
    let mut files = Vec::new();
    for r in ROOTS {
        rust_files(&root.join(r), &mut files);
    }
    files.sort();

    let mut prod_lines = Vec::new();
    let mut offenders = Vec::new();
    let mut isolated_count = 0usize;

    for file in &files {
        let Ok(text) = std::fs::read_to_string(file) else {
            continue;
        };
        let rel = file
            .strip_prefix(&root)
            .unwrap_or(file)
            .to_string_lossy()
            .replace('\\', "/");
        if rel.starts_with("src/") {
            isolated_count += text
                .lines()
                .filter(|l| !l.trim_start().starts_with("//") && l.contains(isolated.as_str()))
                .count();
        }
        let (prod, bad) = scan_source(&rel, &text);
        prod_lines.extend(prod);
        offenders.extend(bad.into_iter().map(|line| (rel.clone(), line)));
    }
    (prod_lines, offenders, isolated_count)
}

#[test]
fn no_test_constructs_codescout_server_with_the_real_environment() {
    let (prod_lines, offenders, _) = scan_workspace();

    assert!(
        offenders.is_empty(),
        "test or non-startup code constructs `CodeScoutServer` with the real process \
         environment:\n{}\n\n\
         `CodeScoutServer::from_parts` and `CodeScoutServer::new` call `ServerEnv::from_env()`, \
         which publishes a rendezvous slot in the operator's real `~/.local/state/codescout/servers/` \
         directory and reads real per-user state directories.\n\n\
         Use `CodeScoutServer::from_parts_with_env` (or `new_with_env`) with a tempdir-pinned \
         `test_support::test_env(...)` and `test_support::librarian_env(...)` instead. \
         See `docs/conventions/test-env-isolation.md` and \
         `docs/boxes/quality/bugs/2026-12-25-tests-locked-and-readonly-tests-build-a-server-with-the-real.md`.",
        offenders
            .iter()
            .map(|(f, l)| format!("  {f}:{l}"))
            .collect::<Vec<_>>()
            .join("\n")
    );

    assert_eq!(
        prod_lines.len(),
        EXPECTED_PROD_SITES,
        "{SERVER_FILE} has {} production `from_parts` call(s) at line(s) {prod_lines:?}, \
         expected {EXPECTED_PROD_SITES} (`stdio` and `http` in `run_with_options`). \
         If you added a test above `mod tests`, use `from_parts_with_env` with `test_env`; \
         if you added or removed a production transport in `run_with_options`, update \
         `EXPECTED_PROD_SITES` with the reason.",
        prod_lines.len()
    );
}

/// Non-vacuity control: an absence check passes over zero files or a stale needle. Verify both
/// the production `from_parts` calls and the isolated `from_parts_with_env` calls are still seen.
#[test]
fn the_server_env_isolation_scan_is_not_vacuous() {
    let (prod_lines, _, isolated_count) = scan_workspace();
    assert_eq!(
        prod_lines.len(),
        EXPECTED_PROD_SITES,
        "expected {EXPECTED_PROD_SITES} production call(s) in {SERVER_FILE}, saw {prod_lines:?} \
         — the scan may have gone blind"
    );
    assert!(
        isolated_count >= MIN_ISOLATED_CALLS,
        "expected at least {MIN_ISOLATED_CALLS} `from_parts_with_env(` calls under src/, saw \
         {isolated_count} — the scan may be looking at the wrong directory or spelling"
    );
}

/// Negative controls and positive twins on synthetic source, proving the scanner flags every
/// forbidden form and accepts isolated constructors and comments.
#[test]
fn the_scanner_flags_forbidden_calls_and_accepts_isolated_ones() {
    let bad_from_parts = format!(
        "fn t() {{\n    let _ = {}(agent, lsp, false);\n}}\n",
        forbidden_needles()[0]
    );
    assert_eq!(
        scan_source("src/server/locked_and_readonly_tests.rs", &bad_from_parts),
        (vec![], vec![2])
    );

    let bad_new = format!(
        "fn t() {{\n    let _ = {}(agent);\n}}\n",
        forbidden_needles()[1]
    );
    assert_eq!(
        scan_source("tests/some_integration.rs", &bad_new),
        (vec![], vec![2])
    );

    let server_src = format!(
        "async fn run() {{\n    let _ = {fp}a, l, d);\n}}\n\
         #[cfg(test)]\n\
         mod tests {{\n    fn bad() {{\n        let _ = {fp}a, l, false);\n        let _ = {sfp}a, l, false);\n        let _ = {sn}a);\n    }}\n    fn ok() {{\n        // {fp}comment)\n        let _ = {iso}a, l, false, env);\n    }}\n}}\n",
        fp = forbidden_needles()[0],
        sfp = self_needles()[0],
        sn = self_needles()[1],
        iso = isolated_needle(),
    );
    assert_eq!(
        scan_source(SERVER_FILE, &server_src),
        (vec![2], vec![7, 8, 9])
    );
}
