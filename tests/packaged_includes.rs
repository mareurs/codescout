//! Every `include_str!` path that escapes a package's `src/` must survive `cargo package`.
//!
//! `Cargo.toml`'s `exclude` list strips `docs/` wholesale from the published tarball and
//! re-includes individual files by gitignore-style negation. A new
//! `include_str!("../docs/…")` therefore compiles and tests perfectly against the WORKING
//! TREE — where `docs/` is fully present — and breaks only inside the tarball that
//! `cargo package` / `cargo publish` build. The four documented gate commands all build
//! from the working tree, so they are blind to this by construction, not by omission.
//!
//! This has already shipped twice: `F-14` (`src/server.rs`), then `src/operator_rules/
//! corpus.rs:16` reintroduced the identical defect during Operator Rules Phase 2 — caught
//! only by a reviewer running `cargo package --list` by hand. F-14's write-up predicted
//! the recurrence in writing and the prediction held on the very next escaping site.
//!
//! **The oracle is cargo itself.** This test shells out to `cargo package --list` rather
//! than reimplementing `exclude`'s gitignore matching. A second implementation of one
//! operation is how the original defect class survives — it would agree with itself and
//! disagree with the tool that actually builds the tarball.
//!
//! Cost: `cargo package --list` does not build. Measured 0.21s per package, which is why
//! this is a test rather than a CI job — a CI-only gate runs on push, and this repo has
//! sat 119 commits ahead of origin for two days.
//!
//! Mutation-verified 2026-08-30, and the matrix is the result rather than the green tick:
//!
//! | mutation | gate | control |
//! |---|---|---|
//! | drop `"!docs/trackers/operator-rules.md"` from `exclude` (the defect that shipped) | **FAILS**, naming site, target and fix | passes |
//! | break `MARKER` so the scan finds nothing | **passes — vacuously** | **FAILS** |
//!
//! Read the second row before deleting `the_scan_actually_finds_the_known_escaping_sites`
//! as ceremony. With an empty population the gate is green over nothing, and the control is
//! the only thing standing between that and a false all-clear.

use std::collections::BTreeSet;
use std::path::{Component, Path, PathBuf};
use std::process::Command;

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

/// (package name, package root) for every publishable package in the workspace.
fn packages() -> Vec<(String, PathBuf)> {
    let root = repo_root();
    let mut out = vec![("codescout".to_string(), root.clone())];
    if let Ok(entries) = std::fs::read_dir(root.join("crates")) {
        for e in entries.flatten() {
            let p = e.path();
            if p.join("Cargo.toml").is_file() {
                if let Some(name) = p.file_name().and_then(|n| n.to_str()) {
                    out.push((name.to_string(), p.clone()));
                }
            }
        }
    }
    out.sort();
    out
}

fn rs_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for e in entries.flatten() {
        let p = e.path();
        if p.is_dir() {
            rs_files(&p, out);
        } else if p.extension().and_then(|x| x.to_str()) == Some("rs") {
            out.push(p);
        }
    }
}

/// The argument of one `include_str!` call, as far as this scan can read it.
#[derive(Debug, PartialEq, Eq)]
enum IncludeTarget {
    /// `include_str!("../docs/x.md")`: relative to the file holding the macro.
    RelativeToFile(String),
    /// `include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/scripts/x.py"))`: relative to
    /// the package root. Carries the path with its leading `/` stripped.
    RelativeToManifest(String),
    /// Any other argument form. Carries the raw argument text.
    Unreadable(String),
}

/// Every `include_str!(…)` call, with the 1-based line of the macro.
///
/// Deliberately a whole-file scan, not line-based, so a macro split across lines is still
/// seen. Two argument forms are read: a string literal, and
/// `concat!(env!("CARGO_MANIFEST_DIR"), "/path")`. Any other argument (a `const`, another
/// `env!`, a longer `concat!`) is `Unreadable`, which reds the gate: a form this scan cannot
/// resolve must not drop out of the population, since an empty or shrunken population is a
/// green tick over nothing (see `the_scan_actually_finds_the_known_escaping_sites`).
fn include_str_literals(src: &str) -> Vec<(usize, IncludeTarget)> {
    const MARKER: &str = "include_str!";
    let mut out = Vec::new();
    let mut idx = 0usize;
    while let Some(hit) = src[idx..].find(MARKER) {
        let at = idx + hit;
        let after = &src[at + MARKER.len()..];
        idx = at + MARKER.len();
        let Some(open) = after.trim_start().strip_prefix('(') else {
            continue; // the marker named in prose, not called
        };
        if open.trim_start().starts_with('\\') {
            continue; // `include_str!(\"…` inside a string literal: text, not a call
        }
        let open_at = after.len() - open.len();
        let Some(close) = matching_paren(open) else {
            break;
        };
        let arg = open[..close].trim();
        let line = src[..at].bytes().filter(|b| *b == b'\n').count() + 1;
        let target = if let Some(lit) = string_literal(arg) {
            IncludeTarget::RelativeToFile(lit.to_string())
        } else if let Some(rel) = manifest_dir_concat(arg) {
            IncludeTarget::RelativeToManifest(rel.trim_start_matches('/').to_string())
        } else {
            IncludeTarget::Unreadable(arg.to_string())
        };
        out.push((line, target));
        idx = at + MARKER.len() + open_at + close + 1;
    }
    out
}

/// An `include_str!(concat!(env!("OUT_DIR"), …))` argument. `build.rs` writes that file into
/// `OUT_DIR` at build time, so it is never a file of the package and `cargo package` has
/// nothing to ship for it.
fn is_build_generated(raw: &str) -> bool {
    raw.replace(char::is_whitespace, "")
        .starts_with("concat!(env!(\"OUT_DIR\"),")
}

/// Byte offset of the `)` closing an already-opened paren in `s`, skipping string literals.
fn matching_paren(s: &str) -> Option<usize> {
    let mut depth = 1usize;
    let mut in_str = false;
    let mut escaped = false;
    for (i, c) in s.char_indices() {
        if in_str {
            match (escaped, c) {
                (true, _) => escaped = false,
                (false, '\\') => escaped = true,
                (false, '"') => in_str = false,
                _ => {}
            }
            continue;
        }
        match c {
            '"' => in_str = true,
            '(' => depth += 1,
            ')' => {
                depth -= 1;
                if depth == 0 {
                    return Some(i);
                }
            }
            _ => {}
        }
    }
    None
}

/// The contents of `s` when `s` is exactly one string literal (a trailing comma is allowed).
fn string_literal(s: &str) -> Option<&str> {
    let inner = s.strip_prefix('"')?;
    let end = inner.find('"')?;
    let rest = inner[end + 1..].trim();
    (rest.is_empty() || rest == ",").then_some(&inner[..end])
}

/// The path of `concat!(env!("CARGO_MANIFEST_DIR"), "/path")`, and only that shape.
fn manifest_dir_concat(arg: &str) -> Option<&str> {
    let body = arg.strip_prefix("concat!")?.trim_start();
    let body = body.strip_prefix('(')?.strip_suffix(')')?.trim();
    let body = body.strip_prefix("env!")?.trim_start();
    let body = body.strip_prefix('(')?.trim_start();
    let body = body.strip_prefix("\"CARGO_MANIFEST_DIR\"")?.trim_start();
    let body = body.strip_prefix(')')?.trim_start();
    let body = body.strip_prefix(',')?.trim_start();
    let path = string_literal(body)?;
    path.starts_with('/').then_some(path)
}

/// Resolve `rel` against `base`, collapsing `..` lexically (the file need not exist).
fn resolve(base: &Path, rel: &str) -> PathBuf {
    let mut out = base.to_path_buf();
    for c in Path::new(rel).components() {
        match c {
            Component::ParentDir => {
                out.pop();
            }
            Component::CurDir => {}
            other => out.push(other.as_os_str()),
        }
    }
    out
}

/// Every `include_str!` call in every package's `src/`, as `(site "file:line", package,
/// package root, file, target)`.
fn include_sites() -> Vec<(String, String, PathBuf, PathBuf, IncludeTarget)> {
    let root = repo_root();
    let mut found = Vec::new();
    for (pkg, pkg_root) in packages() {
        let mut files = Vec::new();
        rs_files(&pkg_root.join("src"), &mut files);
        for file in files {
            let Ok(text) = std::fs::read_to_string(&file) else {
                continue;
            };
            for (line, target) in include_str_literals(&text) {
                let site = format!(
                    "{}:{line}",
                    file.strip_prefix(&root).unwrap_or(&file).display()
                );
                found.push((site, pkg.clone(), pkg_root.clone(), file.clone(), target));
            }
        }
    }
    found
}

/// Sites whose `include_str!` argument this scan cannot resolve: `(site, raw argument)`.
/// A `build.rs`-generated `OUT_DIR` file is not one of them (see `is_build_generated`).
fn unreadable_sites() -> Vec<(String, String)> {
    let mut found: Vec<(String, String)> = include_sites()
        .into_iter()
        .filter_map(|(site, _, _, _, target)| match target {
            IncludeTarget::Unreadable(raw) if !is_build_generated(&raw) => Some((site, raw)),
            _ => None,
        })
        .collect();
    found.sort();
    found
}

/// Sites whose `include_str!` target resolves outside the package's `src/`.
///
/// Returns `(site "file:line", package, package-relative target)`. An `Unreadable` site has
/// no target and is not here; `unreadable_sites` reports it.
fn escaping_sites() -> Vec<(String, String, String)> {
    let mut found = Vec::new();
    for (site, pkg, pkg_root, file, target) in include_sites() {
        let src_dir = pkg_root.join("src");
        let target = match target {
            IncludeTarget::RelativeToFile(rel) => resolve(file.parent().unwrap(), &rel),
            IncludeTarget::RelativeToManifest(rel) => resolve(&pkg_root, &rel),
            IncludeTarget::Unreadable(_) => continue,
        };
        if target.starts_with(&src_dir) {
            continue; // stays inside src/ — src/ is never excluded
        }
        // Forward slashes, because the oracle speaks them. This string is matched
        // against `cargo package --list`, which emits `docs/PROGRESSIVE_…` on every
        // platform, while `Path::display()` is native — so on Windows this produced
        // `docs\PROGRESSIVE_…` and NOTHING matched: both tests failed there while
        // passing on Linux and macOS (CI run 33435797552).
        //
        // The failure had been latent since this test landed. `cargo test`
        // fail-fasts across test binaries, and the lib target was already failing
        // on the Windows lanes, so this binary never ran until that was fixed.
        let pkg_rel = target
            .strip_prefix(&pkg_root)
            .map(|p| p.to_string_lossy().replace('\\', "/"))
            .unwrap_or_else(|_| format!("OUTSIDE-PACKAGE:{}", target.display()));
        found.push((site, pkg, pkg_rel));
    }
    found.sort();
    found
}

/// What `cargo package` would actually ship for `pkg`. `Err(cause)` if cargo could not answer,
/// carrying cargo's own stderr — previously collapsed to `None`, discarding the one artifact
/// that would have named why (`docs/issues/archive/2026-09-02-a-gate-reports-it-could-not-run-and-discards-why.md`).
fn packaged_files(pkg: &str) -> Result<BTreeSet<String>, String> {
    let cargo = std::env::var("CARGO").unwrap_or_else(|_| "cargo".to_string());
    let out = Command::new(&cargo)
        .args(["package", "--list", "--allow-dirty", "--offline", "-p", pkg])
        .current_dir(repo_root())
        .output()
        .map_err(|e| format!("failed to spawn `{cargo}`: {e}"))?;
    if !out.status.success() {
        let stderr = String::from_utf8_lossy(&out.stderr).trim().to_string();
        return Err(if stderr.is_empty() {
            format!("exited {} with no stderr", out.status)
        } else {
            stderr
        });
    }
    Ok(String::from_utf8_lossy(&out.stdout)
        .lines()
        .map(|l| l.trim().replace('\\', "/"))
        .filter(|l| !l.is_empty())
        .collect())
}

#[test]
fn every_escaping_include_str_survives_cargo_package() {
    // A form the scan cannot read is a site it cannot check: that reds the gate, so the
    // population never shrinks silently.
    let unreadable = unreadable_sites();
    assert!(
        unreadable.is_empty(),
        "the scan cannot read these `include_str!` arguments, so it cannot tell whether they \
         survive `cargo package`:\n  {}\n\nUse a string literal or \
         `concat!(env!(\"CARGO_MANIFEST_DIR\"), \"/path\")`, or teach `include_str_literals` \
         the new form.",
        unreadable
            .iter()
            .map(|(site, raw)| format!("{site}  ->  {raw}"))
            .collect::<Vec<_>>()
            .join("\n  ")
    );

    let sites = escaping_sites();
    let mut missing = Vec::new();
    let mut unanswered = Vec::new();

    let mut pkgs: Vec<String> = sites.iter().map(|(_, p, _)| p.clone()).collect();
    pkgs.sort();
    pkgs.dedup();

    for pkg in pkgs {
        let shipped = match packaged_files(&pkg) {
            Ok(s) => s,
            Err(cause) => {
                unanswered.push(format!("{pkg}: {cause}"));
                continue;
            }
        };
        for (site, p, target) in sites.iter().filter(|(_, p, _)| *p == pkg) {
            if !shipped.contains(target.as_str()) {
                missing.push(format!("{site}  ->  {target}  (package `{p}`)"));
            }
        }
    }

    // A cargo that cannot answer must not read as a pass — that is the same false-green
    // the gate exists to remove.
    assert!(
        unanswered.is_empty(),
        "`cargo package --list` failed for:\n  {}\nThe gate could not be evaluated, which is \
         not the same as passing — re-run once cargo can list these packages.",
        unanswered.join("\n  ")
    );

    assert!(
        missing.is_empty(),
        "these `include_str!` targets escape `src/` and are NOT in the published package:\n  \
         {}\n\nThey compile here because the working tree has them; the tarball will not, so \
         `cargo publish` fails to build. Fix by re-including each file in `Cargo.toml`'s \
         `exclude` list with a leading `!` (the `\"!docs/PROGRESSIVE_DISCOVERABILITY.md\"` \
         pattern), immediately after the entry that strips its directory. Then confirm with \
         `cargo package --list --allow-dirty | grep '^docs/'`.",
        missing.join("\n  ")
    );
}

/// `docs/issues/archive/2026-09-02-a-gate-reports-it-could-not-run-and-discards-why.md`: a forced
/// `cargo package --list` failure must surface cargo's own stderr, not just an opaque `None`.
/// Forced with a package name that cannot exist in this workspace, rather than mocking the
/// process, so the assertion is against real cargo behavior.
#[test]
fn packaged_files_carries_cargos_stderr_on_failure() {
    let err = packaged_files("this-package-does-not-exist-in-the-workspace-8f3c1a")
        .expect_err("a nonexistent package must not resolve to a file list");
    assert!(
        !err.is_empty(),
        "the cause must be non-empty — an empty string is the same silence this bug reported"
    );
}

/// The scan must actually find the sites we know exist.
///
/// Without this, a broken marker search, a wrong `CARGO_MANIFEST_DIR`, or a `src/` that
/// moved would yield "0 escaping sites, none missing" — a green tick over an empty
/// population, which is exactly the shape of the bug this file guards.
#[test]
fn the_scan_actually_finds_the_known_escaping_sites() {
    let sites = escaping_sites();
    assert!(
        !sites.is_empty(),
        "found no escaping `include_str!` at all — the scan is looking in the wrong place, \
         or `include_str_literals` no longer parses this codebase. Two sites existed when \
         this test was written (`src/server.rs`, `src/operator_rules/corpus.rs`). If the \
         last one was genuinely removed, delete this test with a note rather than letting \
         the gate above pass over nothing."
    );
    let targets: Vec<&str> = sites.iter().map(|(_, _, t)| t.as_str()).collect();
    assert!(
        targets.iter().any(|t| t.starts_with("docs/")),
        "expected at least one escaping target under docs/ — found {targets:?}"
    );
}

/// The escape test must discriminate, not just say yes.
///
/// `src/`-internal includes vastly outnumber escaping ones (50-odd across 12 files), so a
/// predicate that flagged everything would still make the gate above pass while turning
/// it into a slow no-op the first time an internal include was legitimately excluded.
#[test]
fn the_escape_detector_discriminates() {
    let src = repo_root().join("src");

    // Real shapes from this codebase: guides and schema live under src/ and never escape.
    assert!(resolve(&src.join("prompts"), "guides/librarian.md").starts_with(&src));
    assert!(resolve(&src.join("librarian/catalog"), "schema.sql").starts_with(&src));

    // The two real escaping shapes.
    assert!(!resolve(&src, "../docs/PROGRESSIVE_DISCOVERABILITY.md").starts_with(&src));
    assert!(!resolve(
        &src.join("operator_rules"),
        "../../docs/trackers/operator-rules.md"
    )
    .starts_with(&src));

    // And the parser reads both the single-line and the split-across-lines form. The line
    // reported is the MACRO's, not the literal's — that is the line the repo's own
    // citations use (`src/server.rs:1509`), and it is where a reader must edit.
    let one = include_str_literals(r#"const A: &str = include_str!("../docs/x.md");"#);
    assert_eq!(
        one,
        vec![(1, IncludeTarget::RelativeToFile("../docs/x.md".into()))]
    );
    let split = include_str_literals("const A: &str = include_str!(\n    \"../docs/y.md\"\n);");
    assert_eq!(
        split,
        vec![(1, IncludeTarget::RelativeToFile("../docs/y.md".into()))]
    );
}
#[test]
fn the_scan_reads_a_manifest_dir_concat_argument() {
    let src = "const A: &str = include_str!(concat!(\n    env!(\"CARGO_MANIFEST_DIR\"),\n    \"/scripts/x.py\"\n));\nconst B: &str = include_str!(\"../docs/y.md\");";
    let got = include_str_literals(src);
    assert_eq!(
        got,
        vec![
            (1, IncludeTarget::RelativeToManifest("scripts/x.py".into())),
            (5, IncludeTarget::RelativeToFile("../docs/y.md".into())),
        ]
    );
}

#[test]
fn a_concat_of_anything_but_the_manifest_dir_is_reported_not_skipped() {
    // A form the scan cannot resolve must red the gate, not vanish from the population.
    let got = include_str_literals("include_str!(concat!(env!(\"OUT_DIR\"), \"/x\"))");
    assert!(
        matches!(got.as_slice(), [(1, IncludeTarget::Unreadable(_))]),
        "{got:?}"
    );
}

#[test]
fn an_include_str_inside_a_string_literal_is_text_not_a_call() {
    let got = include_str_literals(r#"let s = "const P: &str = include_str!(\"./p.md\");";"#);
    assert_eq!(got, vec![]);
}

#[test]
fn a_build_generated_out_dir_include_is_not_a_package_file() {
    assert!(is_build_generated(
        "concat!(env!(\"OUT_DIR\"), \"/server_instructions.md\")"
    ));
    assert!(!is_build_generated(
        "concat!(env!(\"CARGO_MANIFEST_DIR\"), \"/x\")"
    ));
    assert!(!is_build_generated("SOME_CONST"));
}
