//! Build-time tasks for codescout.
//!
//! Two responsibilities, kept in one file because they share a `main`:
//!
//! 1. Bake the git SHA into the binary as `CODESCOUT_GIT_SHA`.
//! 2. Assemble every segmented prompt file (`prompt_assembly::PROMPT_SOURCES`):
//!    a segment whose body is `<!-- @box -->` takes its text from the box text
//!    files. Slice the assembled `src/prompts/source.md` (the single source of
//!    truth for the .md prompt surfaces) into one file per surface in
//!    `OUT_DIR`, and write every other assembled file, stripped of its `@seg`
//!    lines, to `OUT_DIR/prompts/`. The crate reads only those files
//!    (`SERVER_INSTRUCTIONS`, `assembled!` in `src/prompts/mod.rs`), keeping
//!    call-site semantics unchanged. The assembly, the slicing and the `@seg`
//!    stripping use the one marker parser, `src/markdown/prompt_markers.rs`, and
//!    the one assembly, `src/markdown/prompt_assembly.rs`: a build script can't
//!    depend on the crate it builds, so this file compiles those std-only
//!    modules by `#[path]` instead of keeping a copy. There is no second parser
//!    to drift, so no test of "two copies agree" is needed.

use std::path::PathBuf;

// build.rs uses a few items of the shared parser; the rest serve the crate.
#[allow(dead_code)]
#[path = "src/markdown/prompt_markers.rs"]
mod prompt_markers;

// The assembly of the segmented prompt files; it reaches the parser as `super::prompt_markers`.
#[allow(dead_code)]
#[path = "src/markdown/prompt_assembly.rs"]
mod prompt_assembly;

const SURFACES: &[&str] = &["server_instructions", "onboarding_prompt"];

fn main() {
    bake_git_sha();
    emit_prompt_surfaces();
}

/// Paths whose changes mark the build dirty: sources compiled into the executable.
/// A conservative input scope, not byte-equivalence of binaries.
const DIRTY_SCOPE: &[&str] = &[
    "src",
    "crates",
    "bundled",
    "build.rs",
    "Cargo.toml",
    "Cargo.lock",
    "docs/PROGRESSIVE_DISCOVERABILITY.md",
    "docs/trackers/operator-rules.md",
];

fn git_output(repo: &std::path::Path, args: &[&str]) -> Option<Vec<u8>> {
    std::process::Command::new("git")
        // A metadata read must not refresh the watched index and retrigger Cargo.
        .arg("--no-optional-locks")
        .arg("-C")
        .arg(repo)
        .args(args)
        // Cargo can inherit these from a caller operating in another repository.
        .env_remove("GIT_DIR")
        .env_remove("GIT_WORK_TREE")
        .env_remove("GIT_INDEX_FILE")
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| o.stdout)
}

fn bake_git_sha() {
    let repo = PathBuf::from(
        std::env::var_os("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR set by cargo"),
    );
    let sha = git_output(&repo, &["rev-parse", "--short", "HEAD"])
        .and_then(|s| String::from_utf8(s).ok())
        .map(|s| s.trim().to_string())
        .unwrap_or_else(|| "unknown".to_string());

    let sha_full = git_output(&repo, &["rev-parse", "HEAD"])
        .and_then(|s| String::from_utf8(s).ok())
        .map(|s| s.trim().to_string())
        .unwrap_or_else(|| "unknown".to_string());

    let mut status_args = vec!["status", "--porcelain", "--untracked-files=all", "--"];
    status_args.extend(DIRTY_SCOPE.iter().copied());
    let dirty = git_output(&repo, &status_args)
        .map(|o| if o.is_empty() { "0" } else { "1" })
        .unwrap_or("unknown");

    println!("cargo:rustc-env=CODESCOUT_GIT_SHA={sha}");
    println!("cargo:rustc-env=CODESCOUT_GIT_SHA_FULL={sha_full}");
    println!("cargo:rustc-env=CODESCOUT_GIT_DIRTY={dirty}");
    for path in DIRTY_SCOPE {
        println!("cargo:rerun-if-changed={path}");
    }
    watch_git_state(&repo);
}

/// Resolve where git keeps `name` for the checkout at `repo`, for ordinary and linked worktrees.
/// `HEAD` and `index` are per worktree; everything under `refs/` and `packed-refs` live in the
/// common git directory shared by every worktree.
fn git_admin_path(repo: &std::path::Path, name: &str) -> Option<PathBuf> {
    let out = git_output(repo, &["rev-parse", "--git-path", name])?;
    let out = String::from_utf8(out).ok()?;
    Some(repo.join(out.trim_end_matches(['\n', '\r'])))
}

/// Ask Cargo to rerun this script when the baked SHA could change, and not otherwise.
///
/// Watching the whole `refs` directory or `packed-refs` reruns the script (and rebuilds the
/// crate) in every checkout that shares the repository whenever ANY branch gets a commit
/// (60d07b752885b353). Only `HEAD`, `index` and the one ref `HEAD` points to decide the value.
/// A missing path makes Cargo rerun on every invocation, so a path is printed only when it exists.
fn watch_git_state(repo: &std::path::Path) {
    for name in ["HEAD", "index"] {
        if let Some(path) = git_admin_path(repo, name).filter(|p| p.exists()) {
            println!("cargo:rerun-if-changed={}", path.display());
        }
    }
    // Detached HEAD names no ref: `HEAD` itself changes on checkout, `index` on staging.
    let Some(branch) = git_output(repo, &["symbolic-ref", "-q", "HEAD"])
        .and_then(|s| String::from_utf8(s).ok())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
    else {
        return;
    };
    let Some(loose) = git_admin_path(repo, &branch) else {
        return;
    };
    if loose.exists() {
        println!("cargo:rerun-if-changed={}", loose.display());
        return;
    }
    // The branch is packed or still unborn. Its next commit CREATES the loose ref and leaves
    // `packed-refs` alone, so watching only `packed-refs` would miss it: also watch the nearest
    // existing ancestor directory of the missing ref, where that file will appear. This is
    // wider than one file. The main way in is `git gc` or `git pack-refs --all --prune`, which
    // empties `refs/heads`, so every checkout whose branch has had no commit since falls back
    // together; each leaves the fallback when its first commit turns its ref loose. An unborn
    // branch (fresh `git init`) lands here too.
    if let Some(packed) = git_admin_path(repo, "packed-refs").filter(|p| p.exists()) {
        println!("cargo:rerun-if-changed={}", packed.display());
    }
    let mut dir = loose.parent();
    while let Some(d) = dir {
        if d.exists() {
            println!("cargo:rerun-if-changed={}", d.display());
            break;
        }
        dir = d.parent();
    }
}

fn emit_prompt_surfaces() {
    // Read at RUN time, not with `env!`: that macro expands when the build script is COMPILED,
    // and cargo reuses one compiled script across checkouts that share a target directory, so
    // the baked path named whichever tree built first (e76df396,
    // tests/build_rs_reads_its_own_tree.rs). Cargo sets this variable for every run.
    let manifest = PathBuf::from(
        std::env::var_os("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR set by cargo"),
    );
    let files_dir = manifest.join(prompt_assembly::BOX_TEXT_DIR);
    // A source file with its `@box` segments replaced by their text files. A failure stops the
    // build and names the file.
    let assembled = |relative: &str| -> String {
        let path = manifest.join(relative);
        let text = std::fs::read_to_string(&path)
            .unwrap_or_else(|e| panic!("read {}: {e}", path.display()));
        prompt_assembly::assemble(&text, &files_dir)
            .unwrap_or_else(|e| panic!("assemble {}: {e}", path.display()))
    };

    let source_relative = "src/prompts/source.md";
    let source_path = manifest.join(source_relative);
    let source = assembled(source_relative);

    let out_dir: PathBuf = std::env::var_os("OUT_DIR")
        .expect("OUT_DIR set by cargo")
        .into();

    for surface in SURFACES {
        let slice = prompt_markers::extract_surface(&source, surface).unwrap_or_else(|| {
            panic!(
                "surface `{surface}` not found in {} — every entry in build.rs SURFACES \
                 must have a `<!-- @surface NAME -->` block in source.md",
                source_path.display()
            )
        });
        let content = prompt_markers::strip_segment_markers(slice);
        let dest = out_dir.join(format!("{surface}.md"));
        std::fs::write(&dest, content.as_bytes())
            .unwrap_or_else(|e| panic!("write {}: {e}", dest.display()));
    }

    // Every other segmented file, assembled and stripped of its `@seg` lines, under the same
    // relative path it has below `src/prompts/`.
    let prompts_out = out_dir.join("prompts");
    for relative in prompt_assembly::PROMPT_SOURCES
        .iter()
        .filter(|relative| **relative != source_relative)
    {
        let content = prompt_markers::strip_segment_markers(&assembled(relative)).into_owned();
        let below_prompts = relative
            .strip_prefix("src/prompts/")
            .unwrap_or_else(|| panic!("{relative} is not under src/prompts/"));
        let dest = prompts_out.join(below_prompts);
        let folder = dest.parent().expect("a file below OUT_DIR has a parent");
        std::fs::create_dir_all(folder)
            .unwrap_or_else(|e| panic!("create {}: {e}", folder.display()));
        std::fs::write(&dest, content.as_bytes())
            .unwrap_or_else(|e| panic!("write {}: {e}", dest.display()));
    }

    println!("cargo:rerun-if-changed=src/prompts/source.md");
    println!("cargo:rerun-if-changed=src/prompts/workspace_onboarding_prompt.md");
    println!("cargo:rerun-if-changed=src/prompts/guides");
    println!("cargo:rerun-if-changed=src/markdown/prompt_markers.rs");
    println!("cargo:rerun-if-changed=src/markdown/prompt_assembly.rs");
    println!("cargo:rerun-if-changed=build.rs");
    // A path that does not exist makes cargo rerun the script on every build, so a box text
    // folder that is not there yet is watched through its parent, which is. The folder is a string
    // literal on purpose: the librarian reads the watched literals of this file to know that the
    // text files under the folder are read by a program (`librarian::code_refs::build_rs_paths`),
    // and the assert keeps the literal equal to the constant the assembly reads. The parent is
    // NOT a literal: it would make every box entry beside the folder read by a program.
    assert_eq!(
        "docs/boxes/context-engineering/composition/files",
        prompt_assembly::BOX_TEXT_DIR,
        "build.rs names the box text folder by a literal; update it to match \
         prompt_assembly::BOX_TEXT_DIR"
    );
    if files_dir.exists() {
        println!("cargo:rerun-if-changed=docs/boxes/context-engineering/composition/files");
    } else {
        let parent = std::path::Path::new(prompt_assembly::BOX_TEXT_DIR)
            .parent()
            .expect("the box text folder has a parent");
        println!("cargo:rerun-if-changed={}", parent.display());
    }
}
