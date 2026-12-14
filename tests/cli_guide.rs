//! `codescout guide` through the built binary: the exit code is what a hook reads, so this is the
//! one test that the subcommand is wired into `main` and that `run` turns code 2 into the process
//! exit status. A refusal that exited 0 would be injected into a subagent as if it were the guide.

use std::process::{Command, Output};

fn guide(topic: &str) -> Output {
    Command::new(env!("CARGO_BIN_EXE_codescout"))
        .arg("guide")
        .arg(topic)
        .output()
        .unwrap()
}

#[test]
fn a_public_topic_exits_0_and_prints_the_guide() {
    let out = guide("context-miner");
    assert_eq!(out.status.code(), Some(0), "{out:?}");
    let stdout = String::from_utf8(out.stdout).unwrap();
    assert!(stdout.starts_with("# Context miner"), "{stdout}");
}

#[test]
fn box_exits_0_and_prints_a_guide_not_a_refusal() {
    let out = guide("box");
    assert_eq!(out.status.code(), Some(0), "{out:?}");
    let stdout = String::from_utf8(out.stdout).unwrap();
    assert!(!stdout.is_empty());
    assert!(!stdout.starts_with("NOT SHOWN"), "{stdout}");
}

#[test]
fn an_unknown_topic_exits_2_and_says_not_shown() {
    let out = guide("nope");
    assert_eq!(out.status.code(), Some(2), "{out:?}");
    let stdout = String::from_utf8(out.stdout).unwrap();
    assert!(
        stdout.starts_with("NOT SHOWN — unknown guide topic 'nope'"),
        "{stdout}"
    );
}

#[test]
fn a_registered_but_non_public_topic_exits_2() {
    let out = guide("librarian");
    assert_eq!(out.status.code(), Some(2), "{out:?}");
    assert!(String::from_utf8(out.stdout)
        .unwrap()
        .starts_with("NOT SHOWN — "));
}
