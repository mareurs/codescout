use super::*;
#[cfg(unix)]
use std::io::{BufRead, BufReader};

fn acquire_after_release(root: &std::path::Path) -> Fence {
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(2);
    loop {
        match Fence::try_acquire(root) {
            Ok(fence) => return fence,
            Err(error) if std::time::Instant::now() >= deadline => panic!("{error}"),
            Err(_) => std::thread::sleep(std::time::Duration::from_millis(2)),
        }
    }
}

#[cfg(unix)]
#[test]
fn a_test_coordination_root_is_not_a_directory_an_earlier_process_left_under_the_same_pid() {
    use std::os::unix::fs::DirBuilderExt;
    // Process ids wrap, and nothing removes these directories, so a process can meet one that a
    // dead process with its pid left behind, marker included. That must not be its domain.
    let stale = std::env::temp_dir().join(format!(
        "codescout-native-provenance-test-{}-{:?}",
        std::process::id(),
        std::thread::current().id()
    ));
    let _ = std::fs::remove_dir_all(&stale);
    std::fs::DirBuilder::new()
        .mode(0o700)
        .create(&stale)
        .unwrap();
    let stale = stale.canonicalize().unwrap();
    mark_unverified_shell(&stale).unwrap();

    let root = coordination_root().unwrap();
    let again = coordination_root().unwrap();
    let _ = std::fs::remove_dir_all(&stale);

    assert_ne!(root, stale);
    assert_eq!(root, again, "one thread keeps one domain");
    assert!(!has_unverified_shell(&root).unwrap());
}

#[cfg(unix)]
#[test]
fn a_test_coordination_root_lies_in_the_temp_dir() {
    // A machine whose /tmp is RAM sets TMPDIR to a disk folder (.cargo/config.local.toml); the
    // test roots must follow it there. Where TMPDIR is unset, temp_dir() is /tmp and this holds
    // either way.
    let root = coordination_root().unwrap();
    let temp = std::env::temp_dir().canonicalize().unwrap();
    assert_eq!(
        root.parent(),
        Some(temp.as_path()),
        "root {}",
        root.display()
    );
}

#[test]
fn one_canonical_checkout_has_one_nonreentrant_fence() {
    let dir = tempfile::tempdir().unwrap();
    let fence = Fence::try_acquire(dir.path()).unwrap();
    assert!(Fence::try_acquire(dir.path()).is_err());
    assert_eq!(fence.generation(), 0);
    drop(fence);
    let _released = acquire_after_release(dir.path());
}

#[test]
fn generations_change_durably_before_effects() {
    let dir = tempfile::tempdir().unwrap();
    assert_eq!(read_generation(dir.path()).unwrap(), 0);
    let mut fence = acquire_after_release(dir.path());
    assert_eq!(fence.bump().unwrap(), 1);
    assert!(read_generation(dir.path()).is_err());
    drop(fence);
    let mut fence = acquire_after_release(dir.path());
    assert_eq!(fence.generation(), 1);
    assert_eq!(fence.bump().unwrap(), 2);
}

#[test]
fn malformed_generation_never_resets_to_zero() {
    let dir = tempfile::tempdir().unwrap();
    let fence = Fence::try_acquire(dir.path()).unwrap();
    let path = fence.path().with_extension("counter");
    drop(fence);
    std::fs::write(path, b"broken").unwrap();
    assert!(Fence::try_acquire(dir.path()).is_err());
    assert!(read_generation(dir.path()).is_err());
}

#[cfg(unix)]
#[test]
fn linked_fence_is_refused_without_touching_target() {
    let dir = tempfile::tempdir().unwrap();
    let fence = Fence::try_acquire(dir.path()).unwrap();
    let path = fence.path().to_owned();
    drop(fence);
    std::fs::remove_file(&path).unwrap();
    let other = dir.path().join("other");
    std::fs::write(&other, b"private").unwrap();
    std::os::unix::fs::symlink(&other, path).unwrap();
    assert!(Fence::try_acquire(dir.path()).is_err());
    assert_eq!(std::fs::read(other).unwrap(), b"private");
}

#[cfg(unix)]
#[test]
fn dropping_parent_guard_does_not_release_a_live_formatter() {
    let dir = tempfile::tempdir().unwrap();
    let fence = Fence::try_acquire(dir.path()).unwrap();
    let mut command = std::process::Command::new("python3");
    command.args([
        "-u",
        "-c",
        "import sys; print('formatter-alive',flush=True); sys.stdin.readline()",
    ]);
    command
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped());
    fence.apply_to_command(&mut command).unwrap();
    let mut child = command.spawn().unwrap();
    let mut line = String::new();
    BufReader::new(child.stdout.take().unwrap())
        .read_line(&mut line)
        .unwrap();
    assert_eq!(line.trim(), "formatter-alive");
    drop(command);
    drop(fence);
    assert!(Fence::try_acquire(dir.path()).is_err());
    drop(child.stdin.take());
    assert!(child.wait().unwrap().success());
    let _released = acquire_after_release(dir.path());
}

#[test]
fn ordinary_participants_coexist_but_exclude_a_formatter() {
    let dir = tempfile::tempdir().unwrap();
    let mut first = Fence::try_participate(dir.path()).unwrap();
    let mut second = Fence::try_participate(dir.path()).unwrap();
    assert_eq!(first.bump().unwrap(), 1);
    assert_eq!(second.bump().unwrap(), 2);
    assert!(Fence::try_acquire(dir.path()).is_err());
    assert!(read_generation(dir.path()).is_err());
    drop(first);
    drop(second);
    assert_eq!(acquire_after_release(dir.path()).generation(), 2);
}
/// A refused acquisition names who holds the lock instead of saying only "would block".
/// Bug `91b5ffce06ede31a`.
#[cfg(target_os = "linux")]
#[test]
fn a_refused_acquisition_names_the_process_holding_the_lock() {
    let dir = tempfile::tempdir().unwrap();
    let _participant = Fence::try_participate(dir.path()).unwrap();
    let message = Fence::try_acquire(dir.path()).unwrap_err().to_string();
    assert!(
        message.contains("would block"),
        "the original text must survive: {message}"
    );
    assert!(
        message.contains(&format!("pid {}", std::process::id())),
        "the holder must be named: {message}"
    );
    assert!(
        !message.contains("not running"),
        "this process is running, so nothing may be called dead: {message}"
    );
}

/// A process takes a shared lock and starts two children that inherit the descriptor.
/// The children keep the lock after the original owner exits. The refusal identifies
/// the dead owner and the children observed by the bounded scan.
///
/// Needs the `flock` utility; skips quietly where it is absent.
#[cfg(target_os = "linux")]
#[test]
fn a_lock_kept_by_a_child_of_a_dead_owner_is_named_as_such() {
    use std::process::{Command, Stdio};
    if Command::new("flock")
        .arg("--version")
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_err()
    {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    // Creates the lock file, then releases it: only the file is wanted.
    drop(Fence::try_participate(dir.path()).unwrap());
    let lock = dir
        .path()
        .canonicalize()
        .unwrap()
        .join(".codescout")
        .join(LOCK_NAME);
    let sleep_and_report = "sleep 30 >/dev/null 2>&1 </dev/null & echo $!";
    let holder = Command::new("flock")
        .arg("-s")
        .arg(&lock)
        .args([
            "sh",
            "-c",
            &format!("{sleep_and_report}\n{sleep_and_report}"),
        ])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let owner = holder.id();
    let output = holder.wait_with_output().unwrap();
    assert!(output.status.success(), "{output:?}");
    let children: Vec<u32> = String::from_utf8_lossy(&output.stdout)
        .split_whitespace()
        .map(|pid| {
            pid.parse()
                .expect("the shell prints each background child's pid")
        })
        .collect();
    assert_eq!(children.len(), 2, "{output:?}");

    let message = Fence::try_acquire(dir.path()).unwrap_err().to_string();
    let without_global_owner = super::holders::render_observation(
        &std::fs::metadata(&lock).unwrap(),
        &children,
        false,
        "",
    );
    for child in &children {
        let _ = Command::new("kill").arg(child.to_string()).status();
    }

    let expected_owner = format!("pid {owner} (not running), shared");
    assert_eq!(
        without_global_owner.matches(&expected_owner).count(),
        1,
        "the inherited descriptors must identify the same dead owner once: {without_global_owner}"
    );

    // The live scan can reach its bound before it sees either child. A refusal still
    // identifies the owner whenever it found a child that kept the descriptor.
    let child_named = children
        .iter()
        .any(|child| message.contains(&format!("pid {child} (")));
    let open_cut = message.contains("stopped early") || message.contains(", and more");
    assert!(
        child_named || open_cut,
        "the refusal must name a child or say the open-file scan was cut: {message}"
    );
    assert!(
        message.contains(&expected_owner) || (!child_named && open_cut),
        "the refusal must identify the dead owner when a child can be found: {message}"
    );
}

/// An exported `GIT_WORK_TREE` names another directory as the work tree, so a `git rev-parse
/// --show-toplevel` that keeps it answers with that directory instead of the checkout
/// (bug 08ee16941a0b5db2). The fence would then be taken on the wrong root, silently.
///
/// The control comes first: a bare `git` that keeps the variable prints the other directory, so
/// the variable matters in this fixture. The fixture is built with the six names removed by the
/// test itself, not by the code under test.
#[cfg(unix)]
#[test]
fn an_exported_work_tree_does_not_move_the_canonical_checkout() {
    let fixture_git = |dir: &Path, args: &[&str]| {
        let mut cmd = std::process::Command::new("git");
        cmd.arg("-C")
            .arg(dir)
            .args(["-c", "user.name=t", "-c", "user.email=t@t"])
            .args([
                "-c",
                "commit.gpgsign=false",
                "-c",
                "init.defaultBranch=main",
            ])
            .args(args)
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("LC_ALL", "C");
        for var in crate::util::git_env::GIT_REDIRECTING_ENV {
            cmd.env_remove(var);
        }
        let out = cmd.output().unwrap();
        assert!(
            out.status.success(),
            "git {args:?}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
    };
    // Built in the parent: the child's environment names the empty directory. The child builds
    // its own copy of this one (the body runs after it) and reads the real one from the variable.
    let elsewhere = tempfile::tempdir().unwrap();
    let elsewhere_path = elsewhere.path().to_string_lossy().into_owned();
    crate::platform::test_child::run(
        module_path!(),
        "an_exported_work_tree_does_not_move_the_canonical_checkout",
        &[
            ("GIT_WORK_TREE", Some(&elsewhere_path)),
            ("GIT_CONFIG_GLOBAL", Some("/dev/null")),
            ("GIT_CONFIG_NOSYSTEM", Some("1")),
            ("LC_ALL", Some("C")),
        ],
        || {
            let repo = tempfile::tempdir().unwrap();
            fixture_git(repo.path(), &["init", "-q"]);

            let control = std::process::Command::new("git")
                .arg("-C")
                .arg(repo.path())
                .args(["rev-parse", "--show-toplevel"])
                .output()
                .unwrap();
            assert!(
                control.status.success(),
                "control: {}",
                String::from_utf8_lossy(&control.stderr)
            );
            let printed = String::from_utf8_lossy(&control.stdout);
            assert_eq!(
                Path::new(printed.trim_end()).canonicalize().unwrap(),
                Path::new(&std::env::var("GIT_WORK_TREE").unwrap())
                    .canonicalize()
                    .unwrap(),
                "GIT_WORK_TREE did not change `rev-parse --show-toplevel`"
            );

            assert_eq!(
                canonical_checkout(repo.path()).unwrap(),
                repo.path().canonicalize().unwrap(),
                "an exported GIT_WORK_TREE moved the canonical checkout"
            );
        },
    );
}
