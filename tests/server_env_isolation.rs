//! Guards against tests constructing `CodeScoutServer` (or `ServerEnv`) with the real process
//! environment.
//!
//! `CodeScoutServer::from_parts`, `CodeScoutServer::new`, `peer::server::build_server_for`, and
//! `ServerEnv::from_env` resolve the real per-user state directory
//! (`~/.local/state/codescout/servers/`, `guide_hints/`, `guide_rearm/`) and publish a live
//! rendezvous slot for the test process. A live server's sweep then treats the test slot as a dead
//! server and moves it to `ended.log`. See
//! `docs/boxes/quality/bugs/2026-12-25-tests-locked-and-readonly-tests-build-a-server-with-the-real.md`
//! and `docs/conventions/test-env-isolation.md`.
//!
//! **Why a source scan rather than `#[cfg(not(test))]`.** `run_with_options` in `src/server.rs`
//! calls `CodeScoutServer::from_parts` from the library crate, which is compiled with `cfg(test)`
//! during `cargo test --lib`, and integration tests under `tests/` link against the `not(test)`
//! library. One workspace-wide source scan covers unit tests, inline tests inside `src/server.rs`
//! and `src/peer/server.rs`, and integration tests under `tests/` with a single mechanism.
//!
//! **Comment filtering is line-based (`//`-prefixed lines only).** A line whose first
//! non-whitespace characters are `//` (covering `//`, `///`, and `//!`) is skipped. String
//! literals and `/* ... */` block comments are not stripped, so a forbidden token appearing inside
//! a string literal or block comment fails loudly as a false positive rather than risking a silent
//! miss; spell such references without the trailing `(` or assemble them with `concat!`.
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

/// Production files allowed to hold real-env server constructors, and the exact counts of their
/// production sites above `#[cfg(test)] mod`. Pinning exact counts prevents a `#[cfg(test)]`
/// helper placed above `mod tests` from hiding behind a file-level allowlist, and doubles as a
/// non-vacuity check.
const SERVER_FILE: &str = "src/server.rs";
const PEER_SERVER_FILE: &str = "src/peer/server.rs";

/// `"stdio"` and `"http"` transport arms of `run_with_options` in `src/server.rs`.
const EXPECTED_SERVER_FROM_PARTS_PROD: usize = 2;
/// `CodeScoutServer::new` and `CodeScoutServer::from_parts` in `src/server.rs`.
const EXPECTED_SERVER_FROM_ENV_PROD: usize = 2;
/// `build_server_for` and `run` in `src/peer/server.rs`.
const EXPECTED_PEER_FROM_ENV_PROD: usize = 2;

/// Minimum `CodeScoutServer::from_parts_with_env(` calls expected across `src/`, as a second
/// non-vacuity control that the walk and needle still see real server tests.
const MIN_ISOLATED_CALLS: usize = 25;

fn from_parts_needle() -> String {
    concat!("CodeScoutServer::", "from_parts(").to_string()
}

fn new_needle() -> String {
    concat!("CodeScoutServer::", "new(").to_string()
}

fn self_from_parts_needle() -> String {
    concat!("Self::", "from_parts(").to_string()
}

fn self_new_needle() -> String {
    concat!("Self::", "new(").to_string()
}

fn self_new_empty_needle() -> String {
    concat!("Self::", "new()").to_string()
}

fn from_env_needle() -> String {
    concat!("ServerEnv::", "from_env(").to_string()
}

fn build_server_for_needle() -> String {
    concat!("build_server_", "for(").to_string()
}

fn build_server_for_def_needle() -> String {
    concat!("fn build_server_", "for(").to_string()
}

fn isolated_needle() -> String {
    concat!("CodeScoutServer::", "from_parts_with_env(").to_string()
}

fn rust_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let entries = std::fs::read_dir(dir)
        .unwrap_or_else(|e| panic!("failed to read directory {}: {e}", dir.display()));
    for entry in entries {
        let entry = entry.unwrap_or_else(|e| {
            panic!(
                "failed to read directory entry under {}: {e}",
                dir.display()
            )
        });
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

/// 0-indexed line where a file's inline test section starts: the first `#[cfg(test)]`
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

#[derive(Debug, Default, PartialEq, Eq)]
struct FileHits {
    /// 1-indexed production `CodeScoutServer::from_parts(` lines (allowed only in `SERVER_FILE`).
    server_from_parts_prod: Vec<usize>,
    /// 1-indexed production `ServerEnv::from_env(` lines (allowed only in `SERVER_FILE` and
    /// `PEER_SERVER_FILE` above their first `#[cfg(test)] mod`).
    env_from_env_prod: Vec<usize>,
    /// 1-indexed offending lines in this file.
    offenders: Vec<usize>,
}

/// Scan one file's source.
///
/// Rules:
/// - `CodeScoutServer::from_parts(`: allowed only in `SERVER_FILE` above its first `#[cfg(test)] mod`.
/// - `CodeScoutServer::new(`: forbidden everywhere.
/// - `Self::from_parts(`: forbidden anywhere in `SERVER_FILE` (including above `mod tests`, so a
///   `#[cfg(test)]` helper inside `impl CodeScoutServer` cannot bypass the guard).
/// - `Self::new(` with an argument (excluding 0-arg `Self::new()` so mock structs in `mod tests`
///   do not trigger false positives): forbidden anywhere in `SERVER_FILE`.
/// - `ServerEnv::from_env(`: allowed only in `SERVER_FILE` and `PEER_SERVER_FILE` above their
///   first `#[cfg(test)] mod`.
/// - `build_server_for(` (excluding its `fn build_server_for(` definition): forbidden everywhere.
fn scan_source(rel: &str, text: &str) -> FileHits {
    let from_parts = from_parts_needle();
    let server_new = new_needle();
    let self_from_parts = self_from_parts_needle();
    let self_new = self_new_needle();
    let self_new_empty = self_new_empty_needle();
    let from_env = from_env_needle();
    let build_server_for = build_server_for_needle();
    let build_server_for_def = build_server_for_def_needle();

    let lines: Vec<&str> = text.lines().collect();
    let is_server_file = rel == SERVER_FILE;
    let is_peer_server_file = rel == PEER_SERVER_FILE;
    let test_start = if is_server_file || is_peer_server_file {
        first_cfg_test_mod_line(&lines).unwrap_or(lines.len())
    } else {
        0
    };

    let mut hits = FileHits::default();
    for (i, line) in lines.iter().enumerate() {
        if line.trim_start().starts_with("//") {
            continue;
        }
        let in_prod_section = (is_server_file || is_peer_server_file) && i < test_start;

        let hits_from_parts = line.contains(from_parts.as_str());
        let hits_new = line.contains(server_new.as_str());
        let hits_self_from_parts = is_server_file && line.contains(self_from_parts.as_str());
        let hits_self_new_with_arg = is_server_file
            && line.contains(self_new.as_str())
            && !line.contains(self_new_empty.as_str());
        let hits_from_env = line.contains(from_env.as_str());
        let hits_build_server_for = line.contains(build_server_for.as_str())
            && !line.contains(build_server_for_def.as_str());

        let mut line_offends =
            hits_new || hits_self_from_parts || hits_self_new_with_arg || hits_build_server_for;

        if hits_from_parts {
            if is_server_file && in_prod_section {
                hits.server_from_parts_prod.push(i + 1);
            } else {
                line_offends = true;
            }
        }

        if hits_from_env {
            if in_prod_section {
                hits.env_from_env_prod.push(i + 1);
            } else {
                line_offends = true;
            }
        }

        if line_offends {
            hits.offenders.push(i + 1);
        }
    }
    hits
}

struct WorkspaceScan {
    server_from_parts_prod: Vec<usize>,
    server_from_env_prod: Vec<usize>,
    peer_from_env_prod: Vec<usize>,
    offenders: Vec<(String, usize)>,
    isolated_count: usize,
}

fn scan_workspace() -> WorkspaceScan {
    let root = repo_root();
    let isolated = isolated_needle();
    let mut files = Vec::new();
    for r in ROOTS {
        rust_files(&root.join(r), &mut files);
    }
    files.sort();

    let mut scan = WorkspaceScan {
        server_from_parts_prod: Vec::new(),
        server_from_env_prod: Vec::new(),
        peer_from_env_prod: Vec::new(),
        offenders: Vec::new(),
        isolated_count: 0,
    };

    for file in &files {
        let text = std::fs::read_to_string(file)
            .unwrap_or_else(|e| panic!("failed to read {}: {e}", file.display()));
        let rel = file
            .strip_prefix(&root)
            .unwrap_or(file)
            .to_string_lossy()
            .replace('\\', "/");
        if rel.starts_with("src/") {
            scan.isolated_count += text
                .lines()
                .filter(|l| !l.trim_start().starts_with("//") && l.contains(isolated.as_str()))
                .count();
        }
        let hits = scan_source(&rel, &text);
        if rel == SERVER_FILE {
            scan.server_from_parts_prod
                .extend(hits.server_from_parts_prod);
            scan.server_from_env_prod.extend(hits.env_from_env_prod);
        } else if rel == PEER_SERVER_FILE {
            scan.peer_from_env_prod.extend(hits.env_from_env_prod);
        }
        scan.offenders
            .extend(hits.offenders.into_iter().map(|line| (rel.clone(), line)));
    }
    scan
}

#[test]
fn no_test_constructs_codescout_server_with_the_real_environment() {
    let scan = scan_workspace();

    assert!(
        scan.offenders.is_empty(),
        "test or non-startup code constructs `CodeScoutServer` or `ServerEnv` with the real \
         process environment:\n{}\n\n\
         `CodeScoutServer::from_parts`, `CodeScoutServer::new`, `peer::server::build_server_for`, \
         and `ServerEnv::from_env` resolve the operator's real `~/.local/state/codescout/` \
         directories and publish a rendezvous slot in `servers/`.\n\n\
         Use `CodeScoutServer::from_parts_with_env` / `new_with_env` / `build_server_for_with_env` \
         with a tempdir-pinned `test_support::test_env(...)` and `test_support::librarian_env(...)` \
         instead. See `docs/conventions/test-env-isolation.md` and \
         `docs/boxes/quality/bugs/2026-12-25-tests-locked-and-readonly-tests-build-a-server-with-the-real.md`.",
        scan.offenders
            .iter()
            .map(|(f, l)| format!("  {f}:{l}"))
            .collect::<Vec<_>>()
            .join("\n")
    );

    assert_eq!(
        scan.server_from_parts_prod.len(),
        EXPECTED_SERVER_FROM_PARTS_PROD,
        "{SERVER_FILE} has {} production `from_parts` call(s) at line(s) {:?}, \
         expected {EXPECTED_SERVER_FROM_PARTS_PROD} (`stdio` and `http` in `run_with_options`). \
         If you added a test above `mod tests`, use `from_parts_with_env` with `test_env`; \
         if you added or removed a production transport in `run_with_options`, update \
         `EXPECTED_SERVER_FROM_PARTS_PROD` with the reason.",
        scan.server_from_parts_prod.len(),
        scan.server_from_parts_prod
    );

    assert_eq!(
        scan.server_from_env_prod.len(),
        EXPECTED_SERVER_FROM_ENV_PROD,
        "{SERVER_FILE} has {} production `ServerEnv::from_env` call(s) at line(s) {:?}, \
         expected {EXPECTED_SERVER_FROM_ENV_PROD} (`CodeScoutServer::new` and `from_parts`).",
        scan.server_from_env_prod.len(),
        scan.server_from_env_prod
    );

    assert_eq!(
        scan.peer_from_env_prod.len(),
        EXPECTED_PEER_FROM_ENV_PROD,
        "{PEER_SERVER_FILE} has {} production `ServerEnv::from_env` call(s) at line(s) {:?}, \
         expected {EXPECTED_PEER_FROM_ENV_PROD} (`build_server_for` and `run`).",
        scan.peer_from_env_prod.len(),
        scan.peer_from_env_prod
    );
}

/// Non-vacuity control: an absence check passes over zero files or a stale needle. Verify the
/// production edge sites and the isolated `from_parts_with_env` calls are still seen.
#[test]
fn the_server_env_isolation_scan_is_not_vacuous() {
    let scan = scan_workspace();
    assert_eq!(
        scan.server_from_parts_prod.len(),
        EXPECTED_SERVER_FROM_PARTS_PROD,
        "expected {EXPECTED_SERVER_FROM_PARTS_PROD} production `from_parts` call(s) in \
         {SERVER_FILE}, saw {:?} — the scan may have gone blind",
        scan.server_from_parts_prod
    );
    assert_eq!(
        scan.server_from_env_prod.len(),
        EXPECTED_SERVER_FROM_ENV_PROD,
        "expected {EXPECTED_SERVER_FROM_ENV_PROD} production `from_env` call(s) in \
         {SERVER_FILE}, saw {:?} — the scan may have gone blind",
        scan.server_from_env_prod
    );
    assert_eq!(
        scan.peer_from_env_prod.len(),
        EXPECTED_PEER_FROM_ENV_PROD,
        "expected {EXPECTED_PEER_FROM_ENV_PROD} production `from_env` call(s) in \
         {PEER_SERVER_FILE}, saw {:?} — the scan may have gone blind",
        scan.peer_from_env_prod
    );
    assert!(
        scan.isolated_count >= MIN_ISOLATED_CALLS,
        "expected at least {MIN_ISOLATED_CALLS} `from_parts_with_env(` calls under src/, saw {} \
         — the scan may be looking at the wrong directory or spelling",
        scan.isolated_count
    );
}

/// Negative controls and positive twins on synthetic source, proving the scanner flags every
/// forbidden form and accepts isolated constructors, 0-arg mock constructors, and comments.
#[test]
fn the_scanner_flags_forbidden_calls_and_accepts_isolated_ones() {
    let fp = from_parts_needle();
    let sn = new_needle();
    let sfp = self_from_parts_needle();
    let self_n = self_new_needle();
    let self_n_empty = self_new_empty_needle();
    let fe = from_env_needle();
    let bsf = build_server_for_needle();
    let bsf_def = build_server_for_def_needle();
    let iso = isolated_needle();

    let bad_from_parts = format!("fn t() {{\n    let _ = {fp}agent, lsp, false);\n}}\n");
    assert_eq!(
        scan_source("src/server/locked_and_readonly_tests.rs", &bad_from_parts),
        FileHits {
            offenders: vec![2],
            ..Default::default()
        }
    );

    let bad_new_and_env = format!(
        "fn t() {{\n    let _ = {sn}agent);\n    let _ = {fe});\n    let _ = {bsf}r, true);\n}}\n"
    );
    assert_eq!(
        scan_source("tests/some_integration.rs", &bad_new_and_env),
        FileHits {
            offenders: vec![2, 3, 4],
            ..Default::default()
        }
    );

    // `Self::from_parts(` and `Self::new(arg)` above `mod tests` must be flagged (closes a
    // `#[cfg(test)]` helper inside `impl CodeScoutServer`), while 0-arg `Self::new()` on a mock
    // struct in `mod tests` is accepted.
    let server_src = format!(
        "async fn run() {{\n\
         \x20   let _ = {fp}a, l, d);\n\
         \x20   let _ = {fe});\n\
         }}\n\
         impl CodeScoutServer {{\n\
         \x20   #[cfg(test)]\n\
         \x20   async fn sneaky_helper() {{ let _ = {sfp}a, l, false); }}\n\
         }}\n\
         #[cfg(test)]\n\
         mod tests {{\n\
         \x20   fn bad() {{\n\
         \x20       let _ = {fp}a, l, false);\n\
         \x20       let _ = {sfp}a, l, false);\n\
         \x20       let _ = {self_n}a);\n\
         \x20       let _ = {fe});\n\
         \x20   }}\n\
         \x20   fn ok() {{\n\
         \x20       // {fp}comment)\n\
         \x20       let _ = {self_n_empty};\n\
         \x20       let _ = {iso}a, l, false, env);\n\
         \x20   }}\n\
         }}\n"
    );
    assert_eq!(
        scan_source(SERVER_FILE, &server_src),
        FileHits {
            server_from_parts_prod: vec![2],
            env_from_env_prod: vec![3],
            offenders: vec![7, 12, 13, 14, 15],
        }
    );

    // In `src/peer/server.rs`, the `fn build_server_for(` definition and production `from_env(`
    // calls above `mod tests` are accepted; calls to `build_server_for(` or `from_env(` in tests
    // are flagged, while `build_server_for_with_env(` is accepted.
    let peer_src = format!(
        "pub async {bsf_def}r: &Path) {{\n\
         \x20   build_server_for_with_env(r, true, {fe})).await\n\
         }}\n\
         #[cfg(test)]\n\
         mod tests {{\n\
         \x20   fn bad() {{\n\
         \x20       let _ = {bsf}r, true);\n\
         \x20       let _ = {fe});\n\
         \x20   }}\n\
         \x20   fn ok() {{\n\
         \x20       let _ = build_server_for_with_env(r, true, env);\n\
         \x20   }}\n\
         }}\n"
    );
    assert_eq!(
        scan_source(PEER_SERVER_FILE, &peer_src),
        FileHits {
            server_from_parts_prod: vec![],
            env_from_env_prod: vec![2],
            offenders: vec![7, 8],
        }
    );
}
