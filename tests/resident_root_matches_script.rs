//! The Rust resident-root rule and `scripts/resident-scratch.sh` name the same directory.

use codescout::librarian::lifecycle::resident::resident_repo_root_under;
use std::path::PathBuf;
use std::process::Command;

#[test]
fn the_rust_root_equals_the_one_the_script_prints() {
    let tmp = tempfile::tempdir().unwrap();
    let repo = tmp.path().join("some-repo");
    std::fs::create_dir_all(&repo).unwrap();
    let git = |args: &[&str]| {
        let mut cmd = Command::new("git");
        cmd.arg("-C").arg(&repo);
        for v in [
            "GIT_DIR",
            "GIT_INDEX_FILE",
            "GIT_WORK_TREE",
            "GIT_PREFIX",
            "GIT_COMMON_DIR",
            "GIT_OBJECT_DIRECTORY",
        ] {
            cmd.env_remove(v);
        }
        let s = cmd.args(args).status().unwrap();
        assert!(s.success());
    };
    git(&["init", "-q"]);
    let root = tmp.path().join("resident");

    let script = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("scripts/resident-scratch.sh");
    let out = Command::new("bash")
        .arg(script)
        .current_dir(&repo)
        .env("CODESCOUT_RESIDENT_ROOT", &root)
        .env("RESIDENT_SCRATCH_QUIET", "1")
        .env_remove("GIT_DIR")
        .env_remove("GIT_WORK_TREE")
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let printed = PathBuf::from(String::from_utf8(out.stdout).unwrap().trim_end());

    let ours = resident_repo_root_under(&repo, &root).unwrap();
    std::fs::remove_dir_all(&printed).unwrap();
    assert_eq!(ours, printed);
}
