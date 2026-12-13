//! `codescout guide <topic>` — print one public guide, the text `get_guide(<topic>)` serves.
//!
//! It lets a hook in another repository read a guide from its one source, as `git help <topic>`
//! does. It reads no project, no catalog and writes nothing.
//!
//! Exit codes: `0` the guide was printed, `2` it was not (an unknown or non-public topic, or
//! `box`, whose guide is built per project). The command itself never exits `1`. A `2` that this
//! code produced prints `NOT SHOWN — <reason>` on stdout.
//!
//! A `2` with EMPTY stdout is an argument error from the parser, not from this code: a binary
//! that lacks this command (version skew: a hook ships separately) says `unrecognized
//! subcommand` on stderr. So a consumer must treat any non-zero exit as "not shown" and read a
//! reason only when stdout starts with `NOT SHOWN — `.

use anyhow::Result;
use clap::Args;

use crate::prompts::{topic_body, PUBLIC_GUIDE_TOPICS};

#[derive(Debug, Args)]
pub struct GuideArgs {
    /// The guide topic, such as `context-miner`.
    pub topic: String,
}

#[derive(Debug)]
/// What a run decided and what it prints. [`run`] prints it and exits with `code`.
pub struct Outcome {
    /// `0` shown, `2` not shown.
    pub code: i32,
    pub stdout: String,
}

fn not_shown(reason: &str) -> Outcome {
    Outcome {
        code: 2,
        stdout: format!("NOT SHOWN — {reason}\n"),
    }
}

/// Decide the outcome for `topic`. It returns no error: whatever stops it from showing the guide
/// becomes a `NOT SHOWN` outcome with code 2.
pub fn evaluate(topic: &str) -> Outcome {
    if !PUBLIC_GUIDE_TOPICS.contains(&topic) {
        return not_shown(&format!(
            "unknown guide topic '{topic}'; topics: {}",
            PUBLIC_GUIDE_TOPICS.join(", ")
        ));
    }
    match topic_body(topic) {
        Some(body) => Outcome {
            code: 0,
            stdout: body.to_string(),
        },
        None if topic == "box" => {
            not_shown("the box guide is built per project: run codescout box help")
        }
        None => not_shown(&format!("guide topic '{topic}' has no body")),
    }
}

/// Evaluate, print, and exit with the code when it is not `0`.
pub fn run(args: GuideArgs) -> Result<()> {
    use std::io::Write;

    let out = evaluate(&args.topic);
    let mut stdout = std::io::stdout();
    let _ = stdout.write_all(out.stdout.as_bytes());
    let _ = stdout.flush();
    if out.code != 0 {
        std::process::exit(out.code);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_public_topic_prints_its_body() {
        let o = evaluate("context-miner");
        assert_eq!(o.code, 0);
        assert_eq!(
            o.stdout,
            crate::prompts::topic_body("context-miner").unwrap()
        );
    }

    #[test]
    fn an_unknown_topic_is_not_shown_and_names_the_topics() {
        let o = evaluate("nope");
        assert_eq!(o.code, 2);
        assert!(o
            .stdout
            .starts_with("NOT SHOWN — unknown guide topic 'nope'"));
        assert!(o.stdout.contains("context-miner") && o.stdout.contains("scribe"));
    }

    #[test]
    fn a_non_public_topic_is_not_shown() {
        assert_eq!(evaluate("librarian").code, 2);
    }

    #[test]
    fn box_points_to_box_help() {
        let o = evaluate("box");
        assert_eq!(o.code, 2);
        assert!(o.stdout.contains("codescout box help"));
    }
}
