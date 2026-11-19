//! The refresh prompt told the agent to `memory(action="read")` every topic of the store. A store
//! of dated session close-outs gave 39 reads (81 in this repository) for a file of about 30
//! lines, and none of the close-outs feeds its sections. The instruction also named a subagent
//! as the only path, where a client may need approval for each launch.
//!
//! Ledger entry A-103 of `albert-feedback`.

use super::*;

const CORE: [&str; 4] = ["architecture", "conventions", "gotchas", "project-overview"];

fn store(extra: usize) -> Vec<String> {
    let mut topics: Vec<String> = CORE.iter().map(|t| t.to_string()).collect();
    topics.push("system-prompt".to_string());
    topics.extend((0..extra).map(|i| format!("session-closeout-{i}")));
    topics
}

#[test]
fn a_store_with_many_dated_topics_lists_only_the_core_ones() {
    let prompt = build_prompt_refresh_subagent_prompt(&store(20));
    for core in CORE {
        assert!(
            prompt.contains(&format!("memory(action=\"read\", topic=\"{core}\")")),
            "core topic {core} must be read: {prompt}"
        );
    }
    assert!(
        !prompt.contains("session-closeout-3"),
        "a dated close-out must not get its own read line: {prompt}"
    );
    assert!(
        !prompt.contains("topic=\"system-prompt\""),
        "the prompt being rewritten is not an input: {prompt}"
    );
}

#[test]
fn the_prompt_says_how_many_topics_it_left_out_and_how_to_list_them() {
    let prompt = build_prompt_refresh_subagent_prompt(&store(20));
    assert!(prompt.contains("20 other topic(s)"), "{prompt}");
    assert!(prompt.contains("memory(action=\"list\")"), "{prompt}");
}

#[test]
fn a_store_with_no_core_topic_lists_every_topic() {
    let topics = vec!["alpha".to_string(), "beta".to_string()];
    let prompt = build_prompt_refresh_subagent_prompt(&topics);
    assert!(prompt.contains("topic=\"alpha\""), "{prompt}");
    assert!(prompt.contains("topic=\"beta\""), "{prompt}");
    assert!(!prompt.contains("other topic(s)"), "{prompt}");
}

#[test]
fn a_store_of_only_core_topics_leaves_nothing_out() {
    let prompt = build_prompt_refresh_subagent_prompt(&store(0));
    assert!(!prompt.contains("other topic(s)"), "{prompt}");
}

#[test]
fn the_instructions_offer_the_inline_path_beside_the_subagent() {
    let text = build_buffered_refresh_instructions(".codescout/tmp/p.md", Some(1), 2, true);
    assert!(text.contains("inline"), "{text}");
    assert!(text.contains("subagent"), "{text}");
}
