//! The topic path: one verb on one section of one topic, applied under the topic's write lease.

use std::path::Path;

use crate::memory::guarded::{guarded_section_write, GuardedWriteError};
use crate::memory::intent::text::{
    append_to_section, drop_section, edit_in_section, SectionChange,
};
use crate::memory::MemoryStore;

/// What to do to the section `subject` of a topic.
pub(crate) enum TopicVerb<'a> {
    /// Append `content` as a paragraph of the section, creating the section when it is missing.
    Add { subject: &'a str, content: &'a str },
    /// Replace `old_string`, which must occur once in the section, by `new_string`.
    Edit {
        subject: &'a str,
        old_string: &'a str,
        new_string: &'a str,
    },
    /// Remove the section with its subsections.
    Drop { subject: &'a str },
}

/// Applies `verb` to `topic` through [`guarded_section_write`]: the read, the edit and the write
/// happen under one lease, with no shrink guard, and `anchor_root: None` skips the anchor step. `cap`
/// is the project's `topic_cap_bytes`, as in [`guarded_section_write`].
///
/// The section functions never see the topic, so a refusal of theirs (a missing section, an
/// ambiguous name, an `old_string` not in the section) names only the section. This puts the topic
/// on the refusal's message, keeping its guidance and extras, so the negative result names where it
/// looked.
pub(crate) fn apply(
    store: &MemoryStore,
    anchor_root: Option<&Path>,
    topic: &str,
    cap: Option<usize>,
    verb: TopicVerb,
) -> Result<(SectionChange, Vec<String>), GuardedWriteError> {
    guarded_section_write(store, anchor_root, topic, cap, |doc| {
        match verb {
            TopicVerb::Add { subject, content } => append_to_section(doc, subject, content),
            TopicVerb::Edit {
                subject,
                old_string,
                new_string,
            } => edit_in_section(doc, subject, old_string, new_string),
            TopicVerb::Drop { subject } => drop_section(doc, subject),
        }
        .map_err(|e| in_topic(topic, e))
    })
}

/// Puts the topic on a `RecoverableError`'s message (see [`super::in_scope`]).
fn in_topic(topic: &str, e: anyhow::Error) -> anyhow::Error {
    super::in_scope(&format!("topic `{topic}`"), e)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::error::RecoverableError;
    use crate::memory::guarded::GuardedWriteError;
    use tempfile::tempdir;

    fn store_with(doc: &str) -> (tempfile::TempDir, MemoryStore) {
        let dir = tempdir().unwrap();
        let store = MemoryStore::from_dir(dir.path().join(".codescout/memories")).unwrap();
        store.write("notes", doc).unwrap();
        (dir, store)
    }

    #[test]
    fn topic_apply_maps_each_verb_to_its_section_function() {
        let (_dir, store) = store_with("# Notes\n\n## Keep\n\nkept\n");

        let (added, _) = apply(
            &store,
            None,
            "notes",
            None,
            TopicVerb::Add {
                subject: "S",
                content: "old text",
            },
        )
        .unwrap();
        assert!(
            added.content.contains("## S\n\nold text"),
            "{}",
            added.content
        );

        let (edited, _) = apply(
            &store,
            None,
            "notes",
            None,
            TopicVerb::Edit {
                subject: "S",
                old_string: "old",
                new_string: "new",
            },
        )
        .unwrap();
        assert!(edited.new_section.contains("new text"), "{edited:?}");
        assert!(!edited.content.contains("old text"), "{}", edited.content);

        let (dropped, _) = apply(
            &store,
            None,
            "notes",
            None,
            TopicVerb::Drop { subject: "S" },
        )
        .unwrap();
        assert!(!dropped.content.contains("## S"), "{}", dropped.content);
        assert!(
            dropped.content.contains("## Keep\n\nkept"),
            "{}",
            dropped.content
        );
        assert_eq!(store.read("notes").unwrap().unwrap(), dropped.content);
    }
    /// A `drop` that would balance a topic whose own fences do not balance is refused, and the
    /// topic is left as it was: removing the section that holds the stray fence (or one fence of a
    /// pair) would turn a real sibling into code inside another section, where a later write
    /// deletes it.
    #[test]
    fn a_topic_drop_that_would_balance_the_fences_is_refused_and_writes_nothing() {
        let d1 = "# T\n\n## Now\n\n```\n## code\n```\n\n## Other\n\n```\nstray\n";
        let xyz = "# T\n\n## X\n\n```\nstray\n\n## Y\n\n```\n\n## Z\n\nz\n\n```\n";
        for (doc, subject, open) in [(d1, "Now", 11), (xyz, "X", 16), (xyz, "Y", 16)] {
            let (_dir, store) = store_with(doc);
            let err = apply(&store, None, "notes", None, TopicVerb::Drop { subject }).unwrap_err();
            let GuardedWriteError::Failed(e) = err else {
                panic!("expected Failed, got {err}");
            };
            let refusal = e
                .downcast_ref::<RecoverableError>()
                .expect("a RecoverableError");
            assert!(
                refusal.message.contains(&format!(
                    "the fence opened on its line {open} is never closed"
                )) && refusal.message.contains("would balance them"),
                "{subject}: {refusal}"
            );
            assert_eq!(
                store.read("notes").unwrap().unwrap(),
                doc,
                "{subject}: nothing written"
            );
        }
    }

    #[test]
    fn topic_apply_adds_the_topic_name_to_a_not_found_error_and_keeps_the_hint() {
        let (_dir, store) = store_with("# Notes\n\n## Keep\n\nkept\n");
        let verbs = [
            TopicVerb::Edit {
                subject: "Absent",
                old_string: "a",
                new_string: "b",
            },
            TopicVerb::Drop { subject: "Absent" },
        ];
        for verb in verbs {
            let err = apply(&store, None, "notes", None, verb).unwrap_err();
            let GuardedWriteError::Failed(e) = err else {
                panic!("expected Failed, got {err}");
            };
            let refusal = e
                .downcast_ref::<RecoverableError>()
                .expect("a missing section is the caller's mistake: RecoverableError");
            assert!(refusal.message.contains("`notes`"), "{}", refusal.message);
            assert!(
                refusal.message.contains("section \"Absent\" not found"),
                "{}",
                refusal.message
            );
            assert!(
                refusal
                    .hint()
                    .is_some_and(|h| h.contains("nearest headings:") && h.contains("Keep")),
                "{refusal}"
            );
        }
        assert_eq!(
            store.read("notes").unwrap().unwrap(),
            "# Notes\n\n## Keep\n\nkept\n"
        );
    }
}
