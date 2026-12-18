//! Dates for the exact memory revision being read and the shared record header.

use std::path::Path;
use std::process::Command;

use anyhow::Result;
use chrono::{NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};

#[derive(Default, Deserialize, Serialize)]
struct Dates {
    created: Option<NaiveDate>,
    updated: Option<NaiveDate>,
    updated_hash: Option<String>,
    verified: Option<NaiveDate>,
    verified_hash: Option<String>,
}

fn sidecar(path: &Path) -> std::path::PathBuf {
    path.with_extension("metadata.toml")
}

fn load(path: &Path) -> Result<Dates> {
    match crate::util::fs::read_regular_config_text(&sidecar(path)) {
        Ok(text) => Ok(toml::from_str(&text)?),
        Err(err) if err.is_not_found() => Ok(Dates::default()),
        Err(err) => Err(err.into()),
    }
}

fn save(path: &Path, dates: &Dates) -> Result<()> {
    crate::util::fs::atomic_write(&sidecar(path), &toml::to_string_pretty(dates)?)?;
    Ok(())
}

fn hash(content: &str) -> String {
    format!("{:x}", Sha256::digest(content.as_bytes()))
}

pub(super) fn record_write(path: &Path, previous: Option<&str>, content: &str) -> Result<()> {
    if previous == Some(content) {
        return Ok(());
    }
    let today = Utc::now().date_naive();
    let mut dates = if previous.is_some() {
        load(path)?
    } else {
        Dates {
            created: Some(today),
            ..Dates::default()
        }
    };
    dates.updated = Some(today);
    dates.updated_hash = Some(hash(content));
    save(path, &dates)
}

pub(super) fn remove(path: &Path) -> std::io::Result<()> {
    match std::fs::remove_file(sidecar(path)) {
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(()),
        result => result,
    }
}

pub(super) fn record_verified(path: &Path, content: &str) -> Result<()> {
    let mut dates = load(path)?;
    dates.verified = Some(Utc::now().date_naive());
    dates.verified_hash = Some(hash(content));
    save(path, &dates)
}

fn git_date(root: &Path, path: &Path, filter: &[&str]) -> Option<NaiveDate> {
    let result = Command::new("git")
        .current_dir(root)
        .env_remove("GIT_DIR")
        .env_remove("GIT_WORK_TREE")
        .env_remove("GIT_COMMON_DIR")
        .args([
            "--literal-pathspecs",
            "log",
            "-1",
            "--follow",
            "--no-ext-diff",
            "--no-textconv",
            "--format=%cs",
        ])
        .args(filter)
        .arg("--")
        .arg(path)
        .output()
        .ok()?;
    if !result.status.success() {
        return None;
    }
    std::str::from_utf8(&result.stdout)
        .ok()?
        .trim()
        .parse()
        .ok()
}

/// Dates inferred from Git refer to the store that supplied the body (including worktree fallback).
/// An edited working copy may still have a known origin, but its last edit could be any time.
fn git_dates(
    path: &Path,
    content: &str,
    need_created: bool,
    need_updated: bool,
) -> Option<(Option<NaiveDate>, Option<NaiveDate>)> {
    let actual = path.canonicalize().ok()?;
    let repo = git2::Repository::discover(actual.parent()?).ok()?;
    let root = repo.workdir()?;
    let relative = actual.strip_prefix(root).ok()?;
    let tree = repo.head().ok()?.peel_to_tree().ok()?;
    let entry = tree.get_path(relative).ok()?;
    let current = repo.find_blob(entry.id()).ok()?;
    let created = if need_created && !repo.is_shallow() {
        git_date(root, relative, &["--diff-filter=A"])
    } else {
        None
    };
    let updated = if need_updated && current.content() == content.as_bytes() {
        git_date(root, relative, &[])
    } else {
        None
    };
    Some((created, updated))
}

pub(crate) fn memory(path: &Path, content: &str, anchors: Option<(&Path, &Path)>) -> Value {
    let mut dates = load(path).unwrap_or_default();
    let digest = hash(content);
    if dates.updated_hash.as_deref() != Some(&digest) {
        dates.updated = None;
    }
    if dates.created.is_none() || dates.updated.is_none() {
        if let Some((created, updated)) = git_dates(
            path,
            content,
            dates.created.is_none(),
            dates.updated.is_none(),
        ) {
            dates.created = dates.created.or(created);
            dates.updated = dates.updated.or(updated);
        }
    }

    let mut fields = serde_json::Map::new();
    for (key, date) in [
        ("created", dates.created),
        ("updated", dates.updated),
        ("verified", dates.verified),
    ] {
        if let Some(date) = date {
            fields.insert(key.to_string(), json!(date));
        }
    }
    if dates
        .verified_hash
        .is_some_and(|verified| verified != digest)
    {
        fields.insert("edited_since_verification".into(), json!(true));
    }
    if let Some(changed) = anchors.and_then(changed_anchors).filter(|count| *count > 0) {
        fields.insert("anchors_changed".into(), json!(changed));
    }
    Value::Object(fields)
}

fn changed_anchors((root, path): (&Path, &Path)) -> Option<usize> {
    let file = super::anchors::read_anchor_file(path).ok()?;
    for anchor in &file.anchors {
        let target = Path::new(&anchor.path);
        if target.as_os_str().is_empty()
            || !target
                .components()
                .all(|c| matches!(c, std::path::Component::Normal(_)))
        {
            return None;
        }
        if let Ok(actual) = root.join(target).canonicalize() {
            let root = root.canonicalize().ok()?;
            if !actual.starts_with(root) {
                return None;
            }
        }
    }
    let report = super::anchors::check_path_staleness(root, &file).ok()?;
    Some(report.stale_files.len())
}

/// Shared line grammar for single-record reads. Structured tool results carry the same keys.
pub(crate) fn compact(metadata: &Value) -> Option<String> {
    let fields: Vec<String> = [
        "created",
        "updated",
        "verified",
        "status_since",
        "status_confirmed",
        "revisit_when",
        "revisit_by",
        "anchors_changed",
        "edited_since_verification",
        "review_overdue",
    ]
    .iter()
    .filter_map(|key| {
        let value = &metadata[*key];
        if let Some(date) = value.as_str() {
            Some(format!("{key}={date}"))
        } else if let Some(n) = value.as_u64() {
            Some(format!("{key}={n}"))
        } else if value.as_bool() == Some(true) {
            Some((*key).to_owned())
        } else {
            None
        }
    })
    .collect();
    (!fields.is_empty()).then(|| format!("Record metadata: {}", fields.join(" · ")))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::memory::MemoryStore;

    #[test]
    fn write_and_explicit_review_keep_separate_dates_for_the_exact_text() {
        let temp = tempfile::tempdir().unwrap();
        let store = MemoryStore::open(temp.path()).unwrap();
        store.write("topic", "# First").unwrap();
        let path = store.topic_path("topic");
        let initial = memory(&path, "# First", None);
        assert!(initial["created"].is_string());
        assert!(initial["updated"].is_string());
        assert!(initial["verified"].is_null());

        store.review("topic", None).unwrap();
        let reviewed = memory(&path, "# First", None);
        assert!(reviewed["verified"].is_string());
        assert!(reviewed["edited_since_verification"].is_null());

        store.write("topic", "# Changed").unwrap();
        let edited = memory(&path, "# Changed", None);
        assert_eq!(edited["created"], initial["created"]);
        assert_eq!(edited["verified"], reviewed["verified"]);
        assert_eq!(edited["edited_since_verification"], true);
        assert!(memory(&path, "# Edited outside the tool", None)["updated"].is_null());

        store.delete("topic").unwrap();
        store.write("topic", "# Changed").unwrap();
        assert!(memory(&path, "# Changed", None)["verified"].is_null());
    }

    #[test]
    fn a_changed_anchor_is_a_signal_even_without_dates() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path();
        let anchor = root.join("source.md");
        std::fs::write(&anchor, "before").unwrap();
        let sidecar = root.join("topic.anchors.toml");
        super::super::anchors::write_anchor_file(
            &sidecar,
            &super::super::anchors::AnchorFile {
                anchors: vec![super::super::anchors::PathAnchor {
                    path: "source.md".into(),
                    hash: crate::memory::hash::hash_file(&anchor).unwrap(),
                }],
            },
        )
        .unwrap();
        let topic = root.join("topic.md");
        assert!(memory(&topic, "body", Some((root, &sidecar)))["anchors_changed"].is_null());
        std::fs::write(anchor, "after").unwrap();
        assert_eq!(
            memory(&topic, "body", Some((root, &sidecar)))["anchors_changed"],
            1
        );
    }
}
