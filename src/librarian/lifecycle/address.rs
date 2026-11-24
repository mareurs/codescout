//! The address of a collection: `<box>/<collection>`.
//!
//! Pure string logic. A box key is unique among boxes and a collection key is unique within
//! its box, so the pair is the one name that tells two same-named collections apart (the
//! disambiguator a parser over a namespace owes). The `/` is the escape: it cannot occur in a
//! plain name, so a bare name and an address never read as each other.

use std::fmt;

use super::layout::BOXES_DIR;
use crate::librarian::identity::key::{Key, KeyError};

/// One collection, named by its box and its own key.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Address {
    pub box_key: Key,
    pub collection: Key,
}

impl fmt::Display for Address {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}/{}", self.box_key, self.collection)
    }
}

impl Address {
    /// The collection's folder, repo-relative: `docs/boxes/<box>/<collection>`.
    pub fn dir(&self) -> String {
        format!("{BOXES_DIR}/{}/{}", self.box_key, self.collection)
    }

    /// The key of the collection's readme: `<box>-<collection>`.
    ///
    /// `key_of` derives the same key from the readme's path. Two plain names joined by `-` are
    /// always a plain name and never 16 hex characters (the join holds a `-`), so the check
    /// cannot refuse.
    pub fn readme_key(&self) -> Key {
        Key::parse(&format!("{}-{}", self.box_key, self.collection))
            .expect("two plain names joined by '-' are a plain key")
    }
}

/// What a command-line target names.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Target {
    /// `<box>/<collection>`.
    Address(Address),
    /// A plain name: a box, or a collection held by exactly one box. The caller resolves it.
    Bare(Key),
}

/// Read `s` as an address (one `/`) or a bare name (none). Anything else is refused with the
/// reason: more than one `/`, an empty part, or a part that is not a plain name.
pub fn parse_target(s: &str) -> Result<Target, String> {
    let mut parts = s.split('/');
    // `split` yields at least one part.
    let first = parts.next().unwrap_or_default();
    match (parts.next(), parts.next()) {
        (None, _) => Ok(Target::Bare(plain_part(first, s)?)),
        (Some(second), None) => Ok(Target::Address(Address {
            box_key: plain_part(first, s)?,
            collection: plain_part(second, s)?,
        })),
        (Some(_), Some(_)) => Err(format!(
            "{s:?} has more than one '/': write a box/collection address with one '/', \
             or a bare name"
        )),
    }
}

/// One part of a target as a plain name; the error names the part and the whole target.
fn plain_part(part: &str, whole: &str) -> Result<Key, String> {
    if part.is_empty() {
        return Err(format!(
            "{whole:?} has an empty name: write <box>/<collection>, or a bare name"
        ));
    }
    Key::parse(part).map_err(|e| match e {
        KeyError::HexShaped { .. } => format!(
            "{part:?} is exactly 16 hex characters, the shape of a repo id; use another name"
        ),
        _ => format!(
            "{part:?} is not a plain name: lowercase letters and digits with single '-' between \
             runs, no '/' or spaces"
        ),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(s: &str) -> Key {
        Key::parse(s).unwrap()
    }

    #[test]
    fn parse_target_reads_an_address_and_a_bare_name() {
        assert_eq!(
            parse_target("quality/bugs"),
            Ok(Target::Address(Address {
                box_key: key("quality"),
                collection: key("bugs"),
            }))
        );
        assert_eq!(parse_target("bugs"), Ok(Target::Bare(key("bugs"))));
        for bad in ["a/b/c", "/b", "a/", "A/b", "", "/", "a b", "a//b", "a/B"] {
            assert!(parse_target(bad).is_err(), "{bad:?} must be refused");
        }
    }

    #[test]
    fn a_refusal_names_the_reason() {
        let too_deep = parse_target("a/b/c").unwrap_err();
        assert!(too_deep.contains("one '/'"), "{too_deep}");
        let empty = parse_target("a/").unwrap_err();
        assert!(empty.contains("empty"), "{empty}");
        let not_plain = parse_target("A/b").unwrap_err();
        assert!(not_plain.contains("\"A\""), "{not_plain}");
    }

    #[test]
    fn address_dir_and_readme_key() {
        let a = Address {
            box_key: key("quality"),
            collection: key("bugs"),
        };
        assert_eq!(a.dir(), "docs/boxes/quality/bugs");
        assert_eq!(a.readme_key(), key("quality-bugs"));
        assert_eq!(a.to_string(), "quality/bugs");
    }

    #[test]
    fn a_box_and_a_collection_of_one_name_are_told_apart_by_the_address() {
        assert_eq!(
            parse_target("bugs/bugs"),
            Ok(Target::Address(Address {
                box_key: key("bugs"),
                collection: key("bugs"),
            }))
        );
    }

    #[test]
    fn the_readme_key_is_the_key_of_the_readme_path() {
        use crate::librarian::identity::key::key_of;
        let a = Address {
            box_key: key("quality"),
            collection: key("bugs"),
        };
        // Ties `key_of`'s literal `docs/boxes` root to `BOXES_DIR`.
        assert_eq!(
            key_of(&format!("{}/readme.md", a.dir())).unwrap(),
            a.readme_key()
        );
    }
}
