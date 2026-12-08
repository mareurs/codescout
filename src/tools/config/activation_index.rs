//! The `index` object of an activation response.
//!
//! `workspace(action="activate")` and `workspace(action="status")` both report
//! the semantic index. They must name one state with one word. Before this
//! module the activation response said `indexed` for every index that exists,
//! including one behind HEAD, while `status` said `behind`
//! (`docs/issues/archive/2026-11-17-workspace-activate-reports-the-index-as-indexed-while-status-says-it-is-behind.md`).

use serde_json::{json, Value};

/// Build the `index` object of an activation response.
///
/// `has_index` is the cached probe "this project has chunks". `git_sync` is
/// `index_state::git_sync_status` for the project root: `None` when freshness
/// cannot be determined.
pub(super) fn activation_index(has_index: bool, git_sync: Option<Value>) -> Value {
    if !has_index {
        return json!({"status": "not_indexed", "hint": "Run codescout index to enable search_by_description."});
    }

    // No git_sync: currency is unknowable (non-git root, no sidecar), so the
    // weaker true word. A distance we never measured is not invented.
    let Some(sync) = git_sync else {
        return json!({"status": "indexed"});
    };

    // Use `git_sync`'s own word and fields, as `index_envelope` does for
    // `workspace(status)`, so the two surfaces cannot name one state differently.
    let status = sync["status"].as_str().unwrap_or("indexed");
    let mut env = json!({ "status": status });
    if status == "up_to_date" {
        return env;
    }
    for key in ["behind_commits", "last_indexed_commit", "head_commit"] {
        if let Some(v) = sync.get(key) {
            env[key] = v.clone();
        }
    }
    if status == "behind" {
        env["hint"] = json!("Index is behind HEAD; run codescout index to catch up.");
    }
    env
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tools::config::index_envelope;

    fn behind_one_commit() -> Value {
        json!({
            "status": "behind",
            "behind_commits": 1,
            "last_indexed_commit": "b89e17c4",
            "head_commit": "331d23d4",
        })
    }

    fn level_with_head() -> Value {
        json!({
            "status": "up_to_date",
            "behind_commits": 0,
            "last_indexed_commit": "83b5651d",
            "head_commit": "83b5651d",
        })
    }

    /// A populated index one commit behind HEAD must say `behind`, with the
    /// distance, and point at the call that fixes it.
    ///
    /// The gap is deliberately ONE commit: a fix that thresholds on staleness
    /// would pass a comfortable fixture and fail only this one.
    /// A mutation that returns `{"status": "indexed"}` unconditionally fails it.
    #[test]
    fn an_index_one_commit_behind_head_reports_behind_with_the_distance() {
        let env = activation_index(true, Some(behind_one_commit()));

        assert_eq!(env["status"], "behind", "{env}");
        assert_eq!(env["behind_commits"], 1, "{env}");
        assert_eq!(env["last_indexed_commit"], "b89e17c4", "{env}");
        assert_eq!(env["head_commit"], "331d23d4", "{env}");
        let hint = env["hint"].as_str().unwrap_or_default();
        assert!(
            hint.contains("codescout index"),
            "a stale index's hint must name the call that catches it up: {hint:?}"
        );
    }

    /// Non-vacuity guard: `up_to_date` stays reachable, so the test above is not
    /// satisfied by a mutation that hardcodes `behind`.
    #[test]
    fn an_index_level_with_head_reports_up_to_date() {
        let env = activation_index(true, Some(level_with_head()));

        assert_eq!(env["status"], "up_to_date", "{env}");
        // A current index is one word: the distance and the commits say nothing more.
        assert_eq!(env.as_object().map(|o| o.len()), Some(1), "{env}");
    }

    /// Freshness unknown (non-git root, no sidecar): the weaker true word
    /// `indexed`, and no invented distance.
    #[test]
    fn an_index_whose_freshness_is_unknown_reports_indexed_without_a_distance() {
        let env = activation_index(true, None);

        assert_eq!(env["status"], "indexed", "{env}");
        assert!(env.get("behind_commits").is_none(), "{env}");
    }

    /// No chunks means `not_indexed`, even when a sidecar from an earlier build
    /// says `behind`: a missing index must not read as a stale one.
    #[test]
    fn a_missing_index_reports_not_indexed_whatever_the_sidecar_says() {
        let env = activation_index(false, Some(behind_one_commit()));

        assert_eq!(env["status"], "not_indexed", "{env}");
        assert!(env.get("behind_commits").is_none(), "{env}");
        let hint = env["hint"].as_str().unwrap_or_default();
        assert!(hint.contains("codescout index"), "{hint:?}");
    }

    /// The two surfaces name one state with one word. This is the A-101 drift
    /// guard: it fails if activation and status ever disagree on `git_sync`.
    #[test]
    fn activation_and_status_use_the_same_word_for_the_same_git_sync() {
        for git_sync in [behind_one_commit(), level_with_head()] {
            let activation = activation_index(true, Some(git_sync.clone()));
            let status = index_envelope(1, 1, Some(git_sync));
            assert_eq!(
                activation["status"], status["status"],
                "activate said {activation}, status said {status}"
            );
        }
    }
}
