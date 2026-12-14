//! A step tool for the prompt-text migration: not a permanent mechanism.
//!
//! `dump_every_shipped_surface` writes every shipped prompt surface, one file each, into the
//! folder named by `PROMPT_SURFACE_DUMP`. Run it before and after a migration step and
//! `diff -r` the two folders: an empty diff proves the step byte-neutral. It is `#[ignore]`
//! and asserts nothing without the variable, because a check of one step is not a law of the
//! code.

use super::*;

#[test]
#[ignore = "a step tool: run with PROMPT_SURFACE_DUMP=<folder>, then diff -r two dumps"]
fn dump_every_shipped_surface() {
    let Some(dir) = std::env::var_os("PROMPT_SURFACE_DUMP") else {
        return;
    };
    let dir = std::path::PathBuf::from(dir);
    std::fs::create_dir_all(&dir).expect("create the dump folder");
    let write = |name: &str, text: &str| {
        std::fs::write(dir.join(name), text.as_bytes())
            .unwrap_or_else(|e| panic!("write {name}: {e}"));
    };

    write("server_instructions.md", SERVER_INSTRUCTIONS);
    write("onboarding_prompt.md", &load_prompt("onboarding_prompt.md"));
    write(
        "workspace_onboarding_prompt.md",
        &load_prompt("workspace_onboarding_prompt.md"),
    );
    write("subagent_opening.md", &SUBAGENT_OPENING_BODY);
    write("reminder_opening.md", &REMINDER_OPENING_BODY);
    for topic in [
        "librarian",
        "tracker-conventions",
        "progressive-disclosure",
        "workspace-state",
        "symbol-navigation",
        "project-activation-bootstrap",
        "scribe",
        "context-miner",
        "write-answers",
    ] {
        let body = topic_body(topic).unwrap_or_else(|| panic!("no guide body for {topic}"));
        write(&format!("guide-{topic}.md"), body);
    }
    write(
        "internal-iron-laws-detail.md",
        assembled!("guides/iron-laws-detail.md"),
    );
    write(
        "internal-librarian-runtime.md",
        assembled!("guides/librarian-runtime.md"),
    );
    write("internal-scripting.md", assembled!("guides/scripting.md"));
}

/// The assembled files `build.rs` wrote into `OUT_DIR/prompts/` are the source files, assembled
/// and stripped of `@seg` lines, recomputed here at test time. They differ if `build.rs` skips
/// the assembly, skips the strip, misses a file of `PROMPT_SOURCES`, or reads another source.
#[test]
fn every_assembled_guide_equals_its_source_assembled_at_test_time() {
    use crate::markdown::prompt_assembly::{assemble, BOX_TEXT_DIR, PROMPT_SOURCES};
    use crate::markdown::prompt_markers::strip_segment_markers;

    let manifest = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let files_dir = manifest.join(BOX_TEXT_DIR);
    let mut checked = 0;
    for path in PROMPT_SOURCES
        .iter()
        .filter(|p| **p != "src/prompts/source.md")
    {
        let source = std::fs::read_to_string(manifest.join(path))
            .unwrap_or_else(|e| panic!("read {path}: {e}"));
        let assembled = assemble(&source, &files_dir).unwrap_or_else(|e| panic!("{path}: {e}"));
        let expected = strip_segment_markers(&assembled);
        let relative = path
            .strip_prefix("src/prompts/")
            .unwrap_or_else(|| panic!("{path} is not under src/prompts/"));
        let built_path = format!("{}/prompts/{relative}", env!("OUT_DIR"));
        let built = std::fs::read_to_string(&built_path)
            .unwrap_or_else(|e| panic!("build.rs wrote no {built_path}: {e}"));
        assert_eq!(
            built, expected,
            "{built_path} differs from {path} assembled and stripped"
        );
        checked += 1;
    }
    assert_eq!(checked, PROMPT_SOURCES.len() - 1, "every guide is checked");
}
