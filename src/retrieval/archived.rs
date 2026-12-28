//! The "archived" rule for indexed files.
//!
//! A chunk is archived when it comes from a markdown file that sits under a
//! directory named `archive`. The rule reads the stored path only, so it always
//! matches the file's current location. It needs no payload field and no reindex.

/// Which archived paths may contribute to a search page.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Deserialize, serde::Serialize)]
#[serde(rename_all = "lowercase")]
pub enum ArchiveMode {
    #[default]
    Exclude,
    Only,
    Include,
}

impl ArchiveMode {
    pub(super) fn allows(self, path: &str) -> bool {
        match self {
            Self::Exclude => !is_archived_path(path),
            Self::Only => is_archived_path(path),
            Self::Include => true,
        }
    }
}

/// True when `file_path` (forward-slashed, project-relative) is a markdown file
/// with a directory segment equal to `archive`. Source files never count: a
/// crate may hold a module named `archive`.
pub fn is_archived_path(file_path: &str) -> bool {
    let Some((dirs, file)) = file_path.rsplit_once('/') else {
        return false;
    };
    is_document_path(file) && dirs.split('/').any(|seg| seg == "archive")
}

/// True when the indexer stores the file as Markdown. It takes the payload `language` from
/// the extension with the same table, so this agrees with `ChunkKind::Documents`.
pub fn is_document_path(file_path: &str) -> bool {
    file_path
        .rsplit_once('.')
        .and_then(|(_, ext)| crate::embed::lang_for_ext(ext))
        == Some(crate::retrieval::code_store::DOCUMENT_LANGUAGE)
}

#[cfg(test)]
mod tests {
    use super::is_archived_path;

    #[test]
    fn archived_path_rule() {
        for p in [
            "docs/issues/archive/x.md",
            "archive/x.md",
            "docs/archive/a/b.md",
            "docs/archive/x.mdx",
        ] {
            assert!(is_archived_path(p), "{p} must be archived");
        }
        for p in [
            "src/archive/lib.rs",
            "docs/archived/x.md",
            "docs/my-archive/x.md",
            "docs/archive.md",
            "docs/x.md",
            "",
        ] {
            assert!(!is_archived_path(p), "{p} must stay visible");
        }
    }
}
