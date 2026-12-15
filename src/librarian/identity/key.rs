//! The document key: the lowercase filename stem of a markdown document.
//!
//! A `readme.md` takes the name of its folder (`docs/research/README.md` has
//! the key `research`); a root-level readme has the key `readme`. The one exception is a
//! collection readme, `docs/boxes/<box>/<path>/readme.md` (a path of one or more folders), whose
//! key is `<box>-<path>` joined by `-`. The key must
//! match `^[a-z0-9]+(-[a-z0-9]+)*$` and must not be exactly 16 hex characters
//! (the shape of a repo id). A path that cannot give such a key is an error:
//! this module never guesses or folds a key.
//!
//! Pure string logic: no file reads, no I/O.

use std::fmt;

use super::repo_name::{is_canonical_name, is_hex16};

/// A validated document key.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Key(String);

/// Why a path or string has no document key.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum KeyError {
    /// The file name does not end in `.md` (case-insensitive).
    NotMarkdown(String),
    /// The derived key is outside `^[a-z0-9]+(-[a-z0-9]+)*$`.
    NonCanonical { rel_path: String, key: String },
    /// The derived key is exactly 16 hex characters: indistinguishable from a repo id.
    HexShaped { rel_path: String, key: String },
}

impl fmt::Display for KeyError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            KeyError::NotMarkdown(p) => {
                write!(f, "{p:?} is not a markdown file (its name must end in .md)")
            }
            KeyError::NonCanonical { rel_path, key } => write!(
                f,
                "{rel_path:?} gives the key {key:?}, which must match ^[a-z0-9]+(-[a-z0-9]+)*$ \
                 (lowercase letters and digits, single '-' between runs); rename the file, \
                 or its folder when the file is a readme"
            ),
            KeyError::HexShaped { rel_path, key } => write!(
                f,
                "{rel_path:?} gives the key {key:?}, which is exactly 16 hex characters, the \
                 shape of a repo id; rename the file, or its folder when the file is a readme"
            ),
        }
    }
}

impl std::error::Error for KeyError {}

impl Key {
    /// Validate `s` as a key as written: the charset and the hex16 refusal,
    /// with no lowercasing. The error carries `s` as both path and key.
    pub fn parse(s: &str) -> Result<Key, KeyError> {
        Key::checked(s, s.to_string())
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// The single place the key rules are applied; `rel_path` is only for the error.
    fn checked(rel_path: &str, key: String) -> Result<Key, KeyError> {
        if !is_canonical_name(&key) {
            return Err(KeyError::NonCanonical {
                rel_path: rel_path.to_string(),
                key,
            });
        }
        if is_hex16(&key) {
            return Err(KeyError::HexShaped {
                rel_path: rel_path.to_string(),
                key,
            });
        }
        Ok(Key(key))
    }
}

impl fmt::Display for Key {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// The path's components with `\` read as `/`; empty and `.` components dropped.
pub(crate) fn components(rel_path: &str) -> Vec<String> {
    rel_path
        .replace('\\', "/")
        .split('/')
        .filter(|c| !c.is_empty() && *c != ".")
        .map(str::to_string)
        .collect()
}

/// The folder of a path, normalised as [`components`] reads it (`""` is the repo root, and also
/// what a path with no components has).
pub(crate) fn folder_of(rel_path: &str) -> String {
    let parts = components(rel_path);
    parts[..parts.len().saturating_sub(1)].join("/")
}

/// The stem of a file name when its extension is `md` (any case); `None` otherwise.
pub(crate) fn markdown_stem(file_name: &str) -> Option<&str> {
    let (stem, ext) = file_name.rsplit_once('.')?;
    ext.eq_ignore_ascii_case("md").then_some(stem)
}

/// True when the file name is `readme.md`, case-insensitive. A path ending in `/` or `\` names a
/// directory, as in [`key_of`], and is never an index document.
pub fn is_folder_index(rel_path: &str) -> bool {
    !rel_path.ends_with(['/', '\\'])
        && components(rel_path)
            .last()
            .is_some_and(|name| name.eq_ignore_ascii_case("readme.md"))
}

/// The key of the markdown document at `rel_path`.
///
/// The caller passes a normalised path relative to the repo root with no `..`
/// component; `..` is read as an ordinary component, not resolved. A path whose
/// last character is `/` or `\` names a directory and is `NotMarkdown`. Only
/// ASCII lowercasing is applied, so a non-ASCII letter stays in the key and is
/// refused as `NonCanonical`.
pub fn key_of(rel_path: &str) -> Result<Key, KeyError> {
    if rel_path.ends_with(['/', '\\']) {
        return Err(KeyError::NotMarkdown(rel_path.to_string()));
    }
    let parts = components(rel_path);
    let Some(stem) = parts
        .last()
        .and_then(|name| markdown_stem(name))
        .map(str::to_ascii_lowercase)
    else {
        return Err(KeyError::NotMarkdown(rel_path.to_string()));
    };
    let key = if is_folder_index(rel_path) {
        match collection_readme_parts(&parts) {
            // `docs/boxes/<box>/<path>/readme.md` is `<box>-<path joined by '-'>`: two
            // collections of one name in two boxes keep distinct readme keys.
            Some((box_dir, path)) => std::iter::once(box_dir)
                .chain(path)
                .map(str::to_ascii_lowercase)
                .collect::<Vec<_>>()
                .join("-"),
            None => match parts.len().checked_sub(2).and_then(|i| parts.get(i)) {
                Some(folder) => folder.to_ascii_lowercase(),
                None => stem,
            },
        }
    } else {
        stem
    };
    Key::checked(rel_path, key)
}

/// The box folder name and the folder names of the path when `parts` is
/// `docs/boxes/<box>/<path...>/<readme>` with a non-empty path that holds no support folder:
/// `scripts` anywhere in it, `files` or `.hidden` from its second folder on (the first folder
/// below a box is a collection folder, as `place` reads it); `None` for any other shape.
///
/// The root and the support names are literals of `lifecycle::layout` (`BOXES_DIR`,
/// `RESERVED_SEGMENTS`, `HIDDEN_DIR`); identity sits below lifecycle, so it cannot import them,
/// and a test pins them.
fn collection_readme_parts(parts: &[String]) -> Option<(&str, Vec<&str>)> {
    // The support-folder literals of `lifecycle::layout` (`RESERVED_SEGMENTS`, `HIDDEN_DIR`); a
    // test pins them.
    const SUPPORT: [&str; 3] = ["scripts", "files", ".hidden"];
    match parts {
        [docs, boxes, box_dir, path @ .., _readme]
            if docs == "docs"
                && boxes == "boxes"
                && !path.is_empty()
                && !path.iter().enumerate().any(|(i, s)| {
                    // `support_split`: `scripts` at any index, `files` and `.hidden` at index 1+.
                    let s = s.as_str();
                    s == SUPPORT[0] || (i >= 1 && SUPPORT[1..].contains(&s))
                }) =>
        {
            Some((box_dir, path.iter().map(String::as_str).collect()))
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_folder_of_a_path_is_read_as_the_key_reads_it() {
        assert_eq!(folder_of("docs/a/x.md"), "docs/a");
        assert_eq!(folder_of("./docs//a\\x.md"), "docs/a");
        assert_eq!(folder_of("x.md"), "");
        // No components at all is the repo root, not an underflow.
        assert_eq!(folder_of(""), "");
        assert_eq!(folder_of("./"), "");
    }

    #[test]
    fn the_key_is_the_lowercase_stem() {
        assert_eq!(
            key_of("docs/trackers/tracker-hygiene-log.md")
                .unwrap()
                .as_str(),
            "tracker-hygiene-log"
        );
        assert_eq!(key_of("CLAUDE.md").unwrap().as_str(), "claude");
        assert_eq!(
            key_of("docs/issues/2026-11-11-reindex-deletes.md")
                .unwrap()
                .as_str(),
            "2026-11-11-reindex-deletes"
        );
    }

    #[test]
    fn a_readme_takes_its_folder_name() {
        assert_eq!(
            key_of("docs/trackers/ledgers/frictions/readme.md")
                .unwrap()
                .as_str(),
            "frictions"
        );
        assert_eq!(
            key_of("docs/research/README.md").unwrap().as_str(),
            "research"
        );
        assert_eq!(key_of("README.md").unwrap().as_str(), "readme");
        assert_eq!(
            key_of(r"docs\trackers\frictions\README.md")
                .unwrap()
                .as_str(),
            "frictions"
        );
        assert!(is_folder_index("x/ReadMe.md"));
        assert!(!is_folder_index("x/readme-notes.md"));
    }

    #[test]
    fn a_collection_readme_under_docs_boxes_takes_box_dash_collection() {
        let k = |p: &str| key_of(p).unwrap().as_str().to_string();
        assert_eq!(k("docs/boxes/quality/bugs/readme.md"), "quality-bugs");
        assert_eq!(k("docs/boxes/quality/readme.md"), "quality");
        assert_eq!(k("docs/boxes/quality/bugs/2026-11-24-x.md"), "2026-11-24-x");
        assert_eq!(k("docs/research/readme.md"), "research");
        // Spelling: case and separators read as `components` reads them.
        assert_eq!(k(r"docs\boxes\Quality\Bugs\README.md"), "quality-bugs");
        // Only `docs/boxes/<box>/<path...>/readme.md` joins: shallower or elsewhere keeps
        // the folder-name rule, and so does a path through a support folder.
        assert_eq!(k("docs/boxes/readme.md"), "boxes");
        assert_eq!(
            k("docs/boxes/quality/bugs/sub/readme.md"),
            "quality-bugs-sub"
        );
        assert_eq!(k("docs/boxes/h/evals/cm/readme.md"), "h-evals-cm");
        assert_eq!(k("other/docs/boxes/quality/bugs/readme.md"), "bugs");
        assert_eq!(k("docs/boxes/quality/bugs/notes.md"), "notes");
    }

    #[test]
    fn a_readme_below_a_support_folder_is_no_collection_readme() {
        let k = |p: &str| key_of(p).unwrap().as_str().to_string();
        assert_ne!(
            k("docs/boxes/h/evals/cm/files/k/readme.md"),
            "h-evals-cm-files-k"
        );
        assert_eq!(k("docs/boxes/h/evals/cm/files/k/readme.md"), "k");
        assert_eq!(k("docs/boxes/h/evals/cm/.hidden/k/readme.md"), "k");
        assert_eq!(k("docs/boxes/h/scripts/readme.md"), "scripts");
    }

    // `key_of` and `place` agree on where a support folder starts: `scripts` at any index, `files`
    // and `.hidden` from the second folder below the box on. A first-level `files` is a folder
    // name like any other here (the tree refuses it as a placement error), so the key joins it.
    // mutation: count a first-level `files` as a support folder in `collection_readme_parts`.
    #[test]
    fn a_first_level_files_folder_joins_the_readme_key_as_placement_reads_it() {
        let k = |p: &str| key_of(p).unwrap().as_str().to_string();
        assert_eq!(k("docs/boxes/b/files/readme.md"), "b-files");
        assert_eq!(k("docs/boxes/b/files/c/readme.md"), "b-files-c");
        assert_eq!(k("docs/boxes/b/c/files/k/readme.md"), "k");
        assert_eq!(k("docs/boxes/b/scripts/c/readme.md"), "c");
    }

    // The support-folder literals of `collection_readme_parts` are the constants of the layout.
    #[test]
    fn the_support_literals_are_the_layout_constants() {
        use crate::librarian::lifecycle::layout::{
            BOXES_DIR, FILES_DIR, HIDDEN_DIR, RESERVED_SEGMENTS, SCRIPTS_FOLDER,
        };
        assert_eq!(BOXES_DIR, "docs/boxes");
        assert_eq!(RESERVED_SEGMENTS, ["scripts", "files"]);
        assert_eq!(
            (SCRIPTS_FOLDER, FILES_DIR, HIDDEN_DIR),
            ("scripts", "files", ".hidden")
        );
        // Each literal stops a path from reading as a collection readme.
        for seg in RESERVED_SEGMENTS.into_iter().chain([HIDDEN_DIR]) {
            let parts: Vec<String> = ["docs", "boxes", "b", "c", seg, "readme.md"]
                .map(String::from)
                .to_vec();
            assert_eq!(collection_readme_parts(&parts), None, "{seg}");
        }
        let ok: Vec<String> = ["docs", "boxes", "b", "c", "readme.md"]
            .map(String::from)
            .to_vec();
        assert_eq!(collection_readme_parts(&ok), Some(("b", vec!["c"])));
    }

    #[test]
    fn a_joined_readme_key_is_refused_by_the_same_rules_as_every_key() {
        let e = key_of("docs/boxes/quality/Bad_Name/readme.md").unwrap_err();
        assert!(matches!(e, KeyError::NonCanonical { .. }), "{e:?}");
        let e = key_of("docs/boxes/quality/bad name/readme.md").unwrap_err();
        assert!(matches!(e, KeyError::NonCanonical { .. }), "{e:?}");
        // A join of two plain names is a plain key.
        assert_eq!(
            key_of("docs/boxes/aaaaaaaa/bbbbbbbb/readme.md")
                .unwrap()
                .as_str(),
            "aaaaaaaa-bbbbbbbb"
        );
    }

    #[test]
    fn non_canonical_and_hex_shaped_keys_are_errors_not_guesses() {
        assert!(matches!(
            key_of("docs/Ünïcode Notes.md"),
            Err(KeyError::NonCanonical { .. })
        ));
        assert!(matches!(
            key_of("docs/v1.2-notes.md"),
            Err(KeyError::NonCanonical { .. })
        ));
        assert!(matches!(
            key_of("docs/issue_clusters.md"),
            Err(KeyError::NonCanonical { .. })
        ));
        assert!(matches!(
            key_of("docs/Deadbeefcafe1234.md"),
            Err(KeyError::HexShaped { .. })
        ));
        assert!(matches!(
            key_of("docs/a.txt"),
            Err(KeyError::NotMarkdown(_))
        ));
        assert!(matches!(
            key_of("docs/Bad_Folder/readme.md"),
            Err(KeyError::NonCanonical { .. })
        ));
        // U+212A KELVIN SIGN lowercases to ASCII `k` under Unicode lowercasing; only ASCII
        // lowercasing is applied, so a non-ASCII letter is refused and never folded into a key.
        assert!(matches!(
            key_of("docs/\u{212A}ey.md"),
            Err(KeyError::NonCanonical { .. })
        ));
        assert!(matches!(
            key_of("docs/\u{130}.md"),
            Err(KeyError::NonCanonical { .. })
        ));
        assert!(matches!(
            key_of("docs/\u{1C5}.md"),
            Err(KeyError::NonCanonical { .. })
        ));
        // The same holds for the folder name a readme takes; the error keeps the rel path as given.
        match key_of("docs/\u{212A}/readme.md") {
            Err(KeyError::NonCanonical { rel_path, .. }) => {
                assert_eq!(rel_path, "docs/\u{212A}/readme.md")
            }
            other => panic!("expected NonCanonical, got {other:?}"),
        }
    }
    #[test]
    fn a_trailing_separator_names_a_directory_not_a_markdown_file() {
        // A path ending in `/` or `\` names a directory, whatever its last component looks like.
        for p in ["docs/x.md/", "docs/README.md/", r"docs\x.md\"] {
            assert!(matches!(key_of(p), Err(KeyError::NotMarkdown(_))), "{p:?}");
        }
    }

    // `is_folder_index` follows `key_of`: a path ending in a separator names a directory, so
    // `docs/README.md/` is no index document.
    #[test]
    fn a_trailing_separator_is_never_a_folder_index() {
        assert!(!is_folder_index("docs/README.md/"));
        assert!(!is_folder_index(r"docs\README.md\"));
        assert!(!is_folder_index("README.md/"));
        assert!(is_folder_index("docs/README.md"));
        assert!(is_folder_index(r"docs\readme.md"));
    }

    #[test]
    fn a_dot_dot_component_is_an_ordinary_component() {
        // Documents current behaviour, not an endorsement: `key_of` is pure and does not resolve
        // `..`; the caller passes a normalised path.
        assert_eq!(key_of("docs/../x.md").unwrap().as_str(), "x");
    }

    #[test]
    fn the_error_advice_covers_a_readme_whose_folder_is_the_key() {
        // The key of a readme comes from its folder, so the advice must not name only the file.
        let msg = key_of("docs/Bad_Folder/README.md").unwrap_err().to_string();
        assert!(msg.contains("or its folder"), "{msg}");
    }

    #[test]
    fn a_path_with_no_stem_is_non_canonical_not_a_key() {
        // `.md` is a markdown name with an empty stem: the empty key is refused.
        for p in [".md", "docs/.md"] {
            assert!(
                matches!(key_of(p), Err(KeyError::NonCanonical { ref key, .. }) if key.is_empty()),
                "{p}"
            );
        }
    }

    #[test]
    fn a_stem_of_only_dots_is_non_canonical() {
        // `...md` is stem `..` plus extension `md`; a dot is never in the charset.
        assert!(matches!(
            key_of("docs/...md"),
            Err(KeyError::NonCanonical { ref key, .. }) if key == ".."
        ));
    }

    #[test]
    fn leading_dot_slash_leading_slash_and_double_slash_do_not_change_the_key() {
        // Empty and `.` components carry no meaning, so they are dropped before the key is read.
        for p in [
            "./docs/notes.md",
            "/docs/notes.md",
            "docs//notes.md",
            "docs/./notes.md",
        ] {
            assert_eq!(key_of(p).unwrap().as_str(), "notes", "{p}");
        }
        // The folder of a readme is read after the same dropping.
        assert_eq!(key_of("./docs//README.md").unwrap().as_str(), "docs");
        assert_eq!(key_of("./README.md").unwrap().as_str(), "readme");
        assert_eq!(key_of("/README.md").unwrap().as_str(), "readme");
    }

    #[test]
    fn an_uppercase_extension_is_markdown() {
        // The extension is matched case-insensitively, like `README.md`.
        assert_eq!(key_of("docs/NOTES.MD").unwrap().as_str(), "notes");
        assert!(is_folder_index("docs/README.MD"));
    }

    #[test]
    fn no_file_name_is_not_markdown() {
        // An empty path, a bare directory path and a file named `md` have no `.md` extension.
        for p in ["", "docs/", "md"] {
            assert!(matches!(key_of(p), Err(KeyError::NotMarkdown(_))), "{p:?}");
        }
    }

    #[test]
    fn a_readme_in_a_bad_folder_names_the_path_and_the_derived_key() {
        // The error carries the rel path as given and the lowercased folder name it derived.
        assert_eq!(
            key_of("docs/Bad_Folder/README.md"),
            Err(KeyError::NonCanonical {
                rel_path: "docs/Bad_Folder/README.md".into(),
                key: "bad_folder".into(),
            })
        );
        // A hex16-shaped folder name is refused for its readme the same way.
        assert_eq!(
            key_of("docs/DEADBEEFCAFE1234/readme.md"),
            Err(KeyError::HexShaped {
                rel_path: "docs/DEADBEEFCAFE1234/readme.md".into(),
                key: "deadbeefcafe1234".into(),
            })
        );
    }

    #[test]
    fn parse_checks_charset_and_hex16_without_lowercasing() {
        // `parse` takes a key as written: uppercase is a charset error, not folded.
        assert_eq!(Key::parse("frictions").unwrap().as_str(), "frictions");
        assert!(matches!(
            Key::parse("Frictions"),
            Err(KeyError::NonCanonical { .. })
        ));
        assert!(matches!(
            Key::parse("deadbeefcafe1234"),
            Err(KeyError::HexShaped { .. })
        ));
        // Uppercase hex is a charset error first, because `parse` does not lowercase.
        assert!(matches!(
            Key::parse("DEADBEEFCAFE1234"),
            Err(KeyError::NonCanonical { .. })
        ));
        assert!(matches!(Key::parse(""), Err(KeyError::NonCanonical { .. })));
    }
}
