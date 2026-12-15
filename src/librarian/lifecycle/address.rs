//! The address of a collection: `<box>/<path>`, the path one or more keys deep.
//!
//! Pure string logic. A box key is unique among boxes and a path is unique within its box, so
//! the pair is the one name that tells two same-named collections apart (the disambiguator a
//! parser over a namespace owes). The `/` is the escape: it cannot occur in a plain name, so a
//! bare name and an address never read as each other.

use std::fmt;

use super::layout::{BOXES_DIR, RESERVED_SEGMENTS};
use crate::librarian::identity::key::{Key, KeyError};

/// The keys of the folders from a box down to a collection: one or more, never empty.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct CollectionPath(Vec<Key>);

impl CollectionPath {
    /// `None` when `segments` is empty.
    pub fn new(segments: Vec<Key>) -> Option<Self> {
        if segments.is_empty() {
            None
        } else {
            Some(Self(segments))
        }
    }

    /// A path of one key.
    pub fn single(key: Key) -> Self {
        Self(vec![key])
    }

    pub fn segments(&self) -> &[Key] {
        &self.0
    }

    /// The last key: the collection's own folder name.
    pub fn leaf(&self) -> &Key {
        self.0.last().expect("a collection path is never empty")
    }
}

impl fmt::Display for CollectionPath {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for (i, seg) in self.0.iter().enumerate() {
            if i > 0 {
                f.write_str("/")?;
            }
            f.write_str(seg.as_str())?;
        }
        Ok(())
    }
}

/// One collection, named by its box and its path below the box.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Address {
    pub box_key: Key,
    pub collection: CollectionPath,
}

impl fmt::Display for Address {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}/{}", self.box_key, self.collection)
    }
}

impl Address {
    /// The collection's folder, repo-relative: `docs/boxes/<box>/<path>`.
    pub fn dir(&self) -> String {
        format!("{BOXES_DIR}/{}/{}", self.box_key, self.collection)
    }

    /// The key of the collection's readme: the box and the path joined by `-`.
    ///
    /// `key_of` derives the same key from the readme's path. Plain names joined by `-` are
    /// always a plain name and never 16 hex characters (the join holds a `-`), so the check
    /// cannot refuse.
    pub fn readme_key(&self) -> Key {
        let joined = self
            .segments()
            .iter()
            .map(|k| k.as_str())
            .collect::<Vec<_>>()
            .join("-");
        Key::parse(&joined).expect("plain names joined by '-' are a plain key")
    }

    /// The target a hint or a remedy prints after `codescout box` for this collection: its key
    /// when the path is one key (a bare name, as the box verbs read it), the full address when
    /// the path is longer, because `evals/cm` would read as the address of a box named `evals`.
    pub fn hint_target(&self) -> String {
        if self.collection.segments().len() > 1 {
            self.to_string()
        } else {
            self.collection.to_string()
        }
    }

    /// The box key, then the path.
    pub fn segments(&self) -> Vec<&Key> {
        std::iter::once(&self.box_key)
            .chain(self.collection.segments())
            .collect()
    }

    /// Whether `scope` is a proper prefix of `segments()`: the address lies inside the box or
    /// group that `scope` names, and is not that folder itself.
    pub fn is_within(&self, scope: &[Key]) -> bool {
        let segs = self.segments();
        segs.len() > scope.len() && segs.iter().zip(scope).all(|(a, b)| *a == b)
    }

    /// Whether `segments()` ends with `suffix`, whole segments only.
    pub fn ends_with(&self, suffix: &[Key]) -> bool {
        let segs = self.segments();
        segs.len() >= suffix.len()
            && segs[segs.len() - suffix.len()..]
                .iter()
                .zip(suffix)
                .all(|(a, b)| *a == b)
    }
}

/// What a command-line target names.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Target {
    /// `<box>/<path>`: a box key, then one or more collection keys.
    Address(Address),
    /// A plain name: a box, or the last key of a collection. The caller resolves it.
    Bare(Key),
}

/// Read `s` as an address (a `/` between two or more parts) or a bare name (none). Anything else
/// is refused with the reason: an empty part, a part that is not a plain name, or a path part
/// named `scripts` or `files`.
pub fn parse_target(s: &str) -> Result<Target, String> {
    let parts: Vec<&str> = s.split('/').collect();
    if let [only] = parts[..] {
        return Ok(Target::Bare(plain_part(only, s)?));
    }
    let mut keys = Vec::with_capacity(parts.len());
    for part in &parts {
        keys.push(plain_part(part, s)?);
    }
    for seg in &keys[1..] {
        if RESERVED_SEGMENTS.contains(&seg.as_str()) {
            return Err(format!(
                "{s:?} uses {:?}, a folder name reserved for a box's support files; use \
                 another name",
                seg.as_str()
            ));
        }
    }
    let mut keys = keys.into_iter();
    let box_key = keys.next().expect("split yields at least two parts here");
    let collection =
        CollectionPath::new(keys.collect()).expect("split yields at least two parts here");
    Ok(Target::Address(Address {
        box_key,
        collection,
    }))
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

    fn path(segments: &[&str]) -> CollectionPath {
        CollectionPath::new(segments.iter().map(|s| key(s)).collect()).unwrap()
    }

    #[test]
    fn parse_target_reads_an_address_of_any_depth_and_a_bare_name() {
        assert_eq!(
            parse_target("quality/bugs"),
            Ok(Target::Address(Address {
                box_key: key("quality"),
                collection: CollectionPath::single(key("bugs")),
            }))
        );
        let Ok(Target::Address(a)) = parse_target("harness/evals/context-miner") else {
            panic!()
        };
        assert_eq!(a.box_key, key("harness"));
        assert_eq!(
            a.collection.segments(),
            &[key("evals"), key("context-miner")]
        );
        assert_eq!(a.to_string(), "harness/evals/context-miner");
        assert_eq!(a.dir(), "docs/boxes/harness/evals/context-miner");
        assert_eq!(a.readme_key(), key("harness-evals-context-miner"));
        assert_eq!(parse_target("bugs"), Ok(Target::Bare(key("bugs"))));
        for bad in ["/b", "a/", "A/b", "", "/", "a b", "a//b", "a/B", "a/b/"] {
            assert!(parse_target(bad).is_err(), "{bad:?} must be refused");
        }
    }

    #[test]
    fn a_reserved_segment_is_refused_below_the_box() {
        for bad in ["h/scripts", "h/files/c", "h/evals/files"] {
            let e = parse_target(bad).unwrap_err();
            assert!(e.contains("reserved"), "{bad}: {e}");
        }
        // A box key may be `scripts`: `docs/boxes/scripts/` is the root verbs folder, a bare name
        // is not refused here.
        assert_eq!(parse_target("scripts"), Ok(Target::Bare(key("scripts"))));
    }

    #[test]
    fn within_and_ends_with_compare_whole_segments() {
        let Ok(Target::Address(a)) = parse_target("harness/evals/context-miner") else {
            panic!()
        };
        assert!(a.is_within(&[key("harness")]));
        assert!(a.is_within(&[key("harness"), key("evals")]));
        assert!(!a.is_within(&[key("harness"), key("evals"), key("context-miner")]));
        assert!(!a.is_within(&[key("harness"), key("eval")]));
        assert!(a.ends_with(&[key("evals"), key("context-miner")]));
        assert!(!a.ends_with(&[key("miner")]));
        assert_eq!(a.collection.leaf(), &key("context-miner"));
        assert_eq!(path(&["a", "b"]).to_string(), "a/b");
        assert!(CollectionPath::new(Vec::new()).is_none());
    }

    #[test]
    fn address_dir_and_readme_key() {
        let a = Address {
            box_key: key("quality"),
            collection: CollectionPath::single(key("bugs")),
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
                collection: CollectionPath::single(key("bugs")),
            }))
        );
    }

    #[test]
    fn the_readme_key_is_the_key_of_the_readme_path() {
        use crate::librarian::identity::key::key_of;
        let a = Address {
            box_key: key("quality"),
            collection: CollectionPath::single(key("bugs")),
        };
        // Ties `key_of`'s literal `docs/boxes` root to `BOXES_DIR`.
        assert_eq!(
            key_of(&format!("{}/readme.md", a.dir())).unwrap(),
            a.readme_key()
        );
        let nested = Address {
            box_key: key("harness"),
            collection: path(&["evals", "context-miner"]),
        };
        assert_eq!(
            key_of(&format!("{}/readme.md", nested.dir())).unwrap(),
            nested.readme_key()
        );
    }

    // mutation: print the path of a nested collection without its box, which `codescout box`
    // reads as an address of a box named like the first key.
    #[test]
    fn a_hint_names_a_nested_collection_by_its_full_address() {
        let a = |s: &str| match parse_target(s).unwrap() {
            Target::Address(a) => a,
            other => panic!("{other:?}"),
        };
        assert_eq!(a("quality/bugs").hint_target(), "bugs");
        assert_eq!(a("harness/evals/cm").hint_target(), "harness/evals/cm");
    }
}
