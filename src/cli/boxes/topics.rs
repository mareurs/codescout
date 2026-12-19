//! The topic rule of a box: which entries name a topic, how a topic is compared, and how many entries
//! hold each.
//!
//! A topic is one string of the list field `topics`. `list` sums them for any box that declares the
//! field, and the root view reads them to find box candidates, so the rule lives here and not in the
//! module of the root box. This module imports no other module of the box code.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::Value;

use crate::librarian::lifecycle::entry::EntryMeta;
use crate::librarian::lifecycle::schema::{CollectionSchema, FieldType};

/// The field of an entry that groups it: a list of topics.
const FIELD_TOPICS: &str = "topics";

/// The `topics` field of an entry as a list of trimmed, lowercased, non-empty strings; `None` when
/// the field is absent, is not a list, or holds no such string.
pub fn topics_of(meta: &EntryMeta) -> Option<Vec<String>> {
    topics_in(&meta.fields)
}

/// [`topics_of`] for the `fields` of an entry as a table row carries them.
pub fn topics_in(fields: &BTreeMap<String, Value>) -> Option<Vec<String>> {
    let topics: Vec<String> = fields
        .get(FIELD_TOPICS)?
        .as_array()?
        .iter()
        .filter_map(Value::as_str)
        .map(normal)
        .filter(|t| !t.is_empty())
        .collect();
    (!topics.is_empty()).then_some(topics)
}

/// [`topics_in`] for the `fields` object an entry is about to be filed with (`None` when it has no
/// fields at all).
pub fn topics_named(fields: Option<&Value>) -> Option<Vec<String>> {
    let object = fields?.as_object()?;
    topics_in(&object.iter().map(|(k, v)| (k.clone(), v.clone())).collect())
}

/// A topic as it is compared: trimmed and lowercased.
pub fn normal(text: &str) -> String {
    text.trim().to_lowercase()
}

/// Whether `schema` declares the field `topics` as a list: only such a collection has topics to sum.
pub fn declares_topics(schema: &CollectionSchema) -> bool {
    schema.fields.get(FIELD_TOPICS) == Some(&FieldType::List)
}

/// The topics of `metas` ([`topics_of`]) with how many of them hold each, most held first and then
/// by topic. An entry that names a topic twice counts once.
pub fn topic_counts<'a>(metas: impl IntoIterator<Item = &'a EntryMeta>) -> Vec<(String, usize)> {
    let mut counts: BTreeMap<String, usize> = BTreeMap::new();
    for meta in metas {
        let held: BTreeSet<String> = topics_of(meta).unwrap_or_default().into_iter().collect();
        for topic in held {
            *counts.entry(topic).or_default() += 1;
        }
    }
    let mut out: Vec<(String, usize)> = counts.into_iter().collect();
    out.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    out
}
