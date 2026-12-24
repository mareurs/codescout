//! Rattle-style structured failure witnesses ("open goals", § 5.3).
//!
//! Every closed-world shape refusal on write (`box add` / `box edit`) and every graph lint
//! finding in `box check` produces a deterministic [`FailureWitness`] carrying the rule ID,
//! subject, multi-hop witness path, expected invariant, and exact 1-line remedy command.

use std::collections::BTreeSet;
use std::fmt;

use serde::{Deserialize, Serialize};

/// Deterministic witness explaining why a closed-world KG rule failed and how to discharge it.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct FailureWitness {
    /// Canonical rule identifier (e.g. `"shape.min_count"`, `"graph.broken_relation_target"`,
    /// `"dag.relation_cycle"`, `"dag.dependency_abandoned"`, `"conflict.active_conflict"`,
    /// `"drift.stale_supersession_cite"`, `"ontology.unknown_relation"`).
    pub rule: String,
    /// Primary offending entry key (or repo-relative path if keyless).
    pub subject: String,
    /// Ordered trace of entry keys / edge steps exhibiting the violation.
    pub witness_path: Vec<String>,
    /// What the closed-world rule expected.
    pub expected: String,
    /// Actionable 1-line `codescout box ...` command or edit to fix the violation.
    pub remedy: String,
    /// All entry keys participating in this witness (used to scope symmetric conflicts and
    /// cross-box cycles cleanly in `box <key> check`), omitted from serialized JSON so the JSON
    /// schema stays focused on the 5 canonical witness fields.
    #[serde(skip)]
    pub participants: BTreeSet<String>,
}

impl FailureWitness {
    pub fn new(
        rule: impl Into<String>,
        subject: impl Into<String>,
        witness_path: Vec<String>,
        expected: impl Into<String>,
        remedy: impl Into<String>,
    ) -> Self {
        let subject = subject.into();
        let mut participants = BTreeSet::new();
        participants.insert(subject.clone());
        Self {
            rule: rule.into(),
            subject,
            witness_path,
            expected: expected.into(),
            remedy: remedy.into(),
            participants,
        }
    }

    pub fn with_participants<I, S>(mut self, keys: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        for key in keys {
            self.participants.insert(key.into());
        }
        self
    }

    /// True when `subject` or any participant key lies in `keys`.
    pub fn involves_any(&self, keys: &BTreeSet<String>) -> bool {
        keys.contains(&self.subject) || self.participants.iter().any(|k| keys.contains(k))
    }

    /// Concise 2-part `(reason_line, remedy_hint_line)` for CLI write refusals (`NOT DONE — ...`).
    pub fn to_reason_and_hint(&self) -> (String, String) {
        let trace = self.formatted_trace();
        let reason = if trace.is_empty() {
            format!(
                "[{}] {}: expected {}",
                self.rule, self.subject, self.expected
            )
        } else {
            format!(
                "[{}] {} ({}): expected {}",
                self.rule, self.subject, trace, self.expected
            )
        };
        (reason, format!("remedy: {}", self.remedy))
    }

    /// Concise two-line human text (`reason\nremedy: ...`).
    pub fn render_two_line(&self) -> String {
        let (reason, hint) = self.to_reason_and_hint();
        format!("{reason}\n{hint}")
    }

    fn formatted_trace(&self) -> String {
        if self.witness_path.len() <= 1 && self.witness_path.first() == Some(&self.subject) {
            String::new()
        } else {
            self.witness_path.join(" -> ")
        }
    }
}

impl fmt::Display for FailureWitness {
    /// Single-line actionable summary for `box check` list output.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let trace = self.formatted_trace();
        if trace.is_empty() {
            write!(
                f,
                "[{}] {}: expected {}; remedy: {}",
                self.rule, self.subject, self.expected, self.remedy
            )
        } else {
            write!(
                f,
                "[{}] {} ({}): expected {}; remedy: {}",
                self.rule, self.subject, trace, self.expected, self.remedy
            )
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn witness_renders_concise_text_and_exact_json_fields() {
        let w = FailureWitness::new(
            "dag.relation_cycle",
            "task-a",
            vec!["task-a".into(), "task-b".into(), "task-a".into()],
            "acyclic `depends_on` graph",
            "codescout box work/tasks edit task-a --unrel depends_on=task-b",
        )
        .with_participants(["task-a", "task-b"]);

        let one_line = w.to_string();
        assert!(!one_line.contains('\n'), "{one_line}");
        assert!(one_line.contains("[dag.relation_cycle]"), "{one_line}");
        assert!(
            one_line.contains("task-a -> task-b -> task-a"),
            "{one_line}"
        );
        assert!(
            one_line
                .contains("remedy: codescout box work/tasks edit task-a --unrel depends_on=task-b"),
            "{one_line}"
        );

        let two_line = w.render_two_line();
        assert_eq!(two_line.lines().count(), 2, "{two_line}");

        let val = serde_json::to_value(&w).unwrap();
        let keys: Vec<&str> = val
            .as_object()
            .unwrap()
            .keys()
            .map(String::as_str)
            .collect();
        assert_eq!(
            keys,
            ["rule", "subject", "witness_path", "expected", "remedy"]
        );
        assert!(w.involves_any(&BTreeSet::from(["task-b".to_owned()])));
        assert!(!w.involves_any(&BTreeSet::from(["task-c".to_owned()])));
    }
}
