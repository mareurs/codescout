//! Core Relation Ontology (§ 5.2) and Prose De-Contamination classifier.
//!
//! Only declared relation labels (the 11 core relations, their accepted inverses and aliases, plus
//! collection/type `relations:` extensions) produce typed `canonical_rel` edges in `derived.db`.
//! Unrecognized column-0 bold prose headers (`**Root cause:**`, `**Fix wanted:**`, `**Evidence:**`,
//! `**Note:**`, `**Holds:**`, etc.) classify as untyped prose citations (`prose_cite`) so they
//! never pollute KG edges or trigger false `cited_target_closed` findings.

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use crate::librarian::text::link_text::label_for_rel;

/// Where an edge in `derived.db` came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EdgeOrigin {
    /// A recognized `**<Label>:** [[key]]` relation paragraph in the Markdown body.
    BodyRel,
    /// An untyped `[[key]]` citation in prose (including unrecognized bold prose headers).
    ProseCite,
    /// A frontmatter field declared as `type: ref` in the collection schema.
    FrontmatterRef,
}

impl EdgeOrigin {
    pub fn as_str(self) -> &'static str {
        match self {
            EdgeOrigin::BodyRel => "body_rel",
            EdgeOrigin::ProseCite => "prose_cite",
            EdgeOrigin::FrontmatterRef => "frontmatter_ref",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "body_rel" => Some(EdgeOrigin::BodyRel),
            "prose_cite" => Some(EdgeOrigin::ProseCite),
            "frontmatter_ref" => Some(EdgeOrigin::FrontmatterRef),
            _ => None,
        }
    }
}

/// Direction of a written edge `(src -> dst)` relative to its `canonical_rel`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RelationDirection {
    /// `(src --canonical_rel--> dst)`.
    Forward,
    /// `(dst --canonical_rel--> src)` (e.g. `src` wrote `**Blocks:** [[dst]]` -> `dst depends_on src`).
    Inverse,
    /// Both `(src --canonical_rel--> dst)` and `(dst --canonical_rel--> src)`.
    Symmetric,
}

impl RelationDirection {
    pub fn as_str(self) -> &'static str {
        match self {
            RelationDirection::Forward => "forward",
            RelationDirection::Inverse => "inverse",
            RelationDirection::Symmetric => "symmetric",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "forward" => Some(RelationDirection::Forward),
            "inverse" => Some(RelationDirection::Inverse),
            "symmetric" => Some(RelationDirection::Symmetric),
            _ => None,
        }
    }
}

/// Definition of one core relation in the codescout ontology.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CoreRelationSpec {
    pub canonical: &'static str,
    pub label: &'static str,
    pub inverse: Option<&'static str>,
    pub inverse_label: Option<&'static str>,
    pub symmetric: bool,
    pub aliases: &'static [&'static str],
    /// Backward provenance links point at historical origin/predecessors and never fire
    /// `cited_target_closed`.
    pub backward_provenance: bool,
    /// Whether cycles in this canonical relation are forbidden (`relation_cycle`).
    pub acyclic: bool,
}

/// The 11 core relations from § 5.2 of the Knowledge Graph design spec.
pub const CORE_RELATIONS: [CoreRelationSpec; 11] = [
    CoreRelationSpec {
        canonical: "depends_on",
        label: "Depends on",
        inverse: Some("blocks"),
        inverse_label: Some("Blocks"),
        symmetric: false,
        aliases: &["blocked_by", "waits_on"],
        backward_provenance: false,
        acyclic: true,
    },
    CoreRelationSpec {
        canonical: "rests_on",
        label: "Rests on",
        inverse: Some("supports"),
        inverse_label: Some("Supports"),
        symmetric: false,
        aliases: &["assumes"],
        backward_provenance: false,
        acyclic: true,
    },
    CoreRelationSpec {
        canonical: "supersedes",
        label: "Supersedes",
        inverse: Some("superseded_by"),
        inverse_label: Some("Superseded by"),
        symmetric: false,
        aliases: &[],
        backward_provenance: true,
        acyclic: true,
    },
    CoreRelationSpec {
        canonical: "conflicts_with",
        label: "Conflicts with",
        inverse: None,
        inverse_label: None,
        symmetric: true,
        aliases: &["contradicts", "excludes"],
        backward_provenance: false,
        acyclic: false,
    },
    CoreRelationSpec {
        canonical: "implements",
        label: "Implements",
        inverse: Some("implemented_by"),
        inverse_label: Some("Implemented by"),
        symmetric: false,
        aliases: &[],
        backward_provenance: false,
        acyclic: false,
    },
    CoreRelationSpec {
        canonical: "verified_by",
        label: "Verified by",
        inverse: Some("verifies"),
        inverse_label: Some("Verifies"),
        symmetric: false,
        aliases: &["proved_by"],
        backward_provenance: false,
        acyclic: false,
    },
    CoreRelationSpec {
        canonical: "part_of",
        label: "Part of",
        inverse: Some("contains"),
        inverse_label: Some("Contains"),
        symmetric: false,
        aliases: &["parent", "epic"],
        backward_provenance: false,
        acyclic: true,
    },
    CoreRelationSpec {
        canonical: "promoted_from",
        label: "Promoted from",
        inverse: Some("promoted_to"),
        inverse_label: Some("Promoted to"),
        symmetric: false,
        aliases: &[],
        backward_provenance: true,
        acyclic: false,
    },
    CoreRelationSpec {
        canonical: "discovered_from",
        label: "Discovered from",
        inverse: None,
        inverse_label: None,
        symmetric: false,
        aliases: &["grown_from", "caused_by"],
        backward_provenance: true,
        acyclic: false,
    },
    CoreRelationSpec {
        canonical: "duplicates",
        label: "Duplicates",
        inverse: None,
        inverse_label: None,
        symmetric: true,
        aliases: &[],
        backward_provenance: false,
        acyclic: false,
    },
    CoreRelationSpec {
        canonical: "relates_to",
        label: "Relates to",
        inverse: None,
        inverse_label: None,
        symmetric: true,
        aliases: &["related", "see_also"],
        backward_provenance: false,
        acyclic: false,
    },
];

/// Normalize any relation spelling (`"Depends on"`, `"depends-on"`, `"__waits--on "`) into
/// canonical `snake_case` words (`"depends_on"`, `"waits_on"`).
pub fn normalize_rel_token(raw: &str) -> String {
    raw.split(['_', '-', ' '])
        .filter(|w| !w.is_empty())
        .map(str::to_ascii_lowercase)
        .collect::<Vec<_>>()
        .join("_")
}

/// How a body `**<Label>:**` paragraph or a CLI `--rel` token resolves against the ontology.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResolvedRelation {
    /// Snake-case token as written in the document (`"depends_on"`, `"blocks"`, `"waits_on"`).
    pub written_rel: String,
    /// Canonical relation name stored in `edge.canonical_rel` (`"depends_on"`).
    pub canonical_rel: String,
    /// Markdown label to write under `## Relations` (`"Depends on"`, or `"Blocks"` for an inverse).
    pub target_label: String,
    /// Snake-case name corresponding to `target_label` (`"depends_on"` for canonical/alias, `"blocks"` for inverse).
    pub target_rel: String,
    /// Direction relative to `canonical_rel`.
    pub direction: RelationDirection,
    /// True when the input used an alias (`waits_on`, `blocked_by`, `contradicts`, `see_also`, etc.).
    pub was_alias: bool,
    /// True when this relation is backward provenance (exempt from `cited_target_closed`).
    pub backward_provenance: bool,
}

/// Classify a body `**<Label>:**` label (or its `rel_of_label` snake_case form) against the Core
/// Relation Ontology and the collection/type's declared `custom_relations`.
///
/// Returns `None` for unrecognized prose bold headers (`**Root cause:**`, `**Fix wanted:**`,
/// `**Evidence:**`, `**Note:**`, `**Holds:**`, `**Cites:**`, `**Mutates:**`), which fall back to
/// `EdgeOrigin::ProseCite`.
pub fn classify_relation_label(
    label_or_rel: &str,
    custom_relations: &BTreeSet<String>,
) -> Option<ResolvedRelation> {
    let token = normalize_rel_token(label_or_rel);
    if token.is_empty() {
        return None;
    }
    for spec in &CORE_RELATIONS {
        if token == spec.canonical {
            let direction = if spec.symmetric {
                RelationDirection::Symmetric
            } else {
                RelationDirection::Forward
            };
            return Some(ResolvedRelation {
                written_rel: token,
                canonical_rel: spec.canonical.to_owned(),
                target_label: spec.label.to_owned(),
                target_rel: spec.canonical.to_owned(),
                direction,
                was_alias: false,
                backward_provenance: spec.backward_provenance,
            });
        }
        if let (Some(inv), Some(inv_label)) = (spec.inverse, spec.inverse_label) {
            if token == inv {
                return Some(ResolvedRelation {
                    written_rel: token,
                    canonical_rel: spec.canonical.to_owned(),
                    target_label: inv_label.to_owned(),
                    target_rel: inv.to_owned(),
                    direction: RelationDirection::Inverse,
                    was_alias: false,
                    // Inverse edges like `Blocks` or `Promoted to` point forward in time, matching
                    // `lifecycle::relations::is_backward`.
                    backward_provenance: false,
                });
            }
        }
        if spec.aliases.contains(&token.as_str()) {
            let direction = if spec.symmetric {
                RelationDirection::Symmetric
            } else {
                RelationDirection::Forward
            };
            return Some(ResolvedRelation {
                written_rel: token,
                canonical_rel: spec.canonical.to_owned(),
                target_label: spec.label.to_owned(),
                target_rel: spec.canonical.to_owned(),
                direction,
                was_alias: true,
                backward_provenance: spec.backward_provenance,
            });
        }
    }
    if custom_relations.contains(&token) {
        let label = label_for_rel(&token).ok()?;
        return Some(ResolvedRelation {
            written_rel: token.clone(),
            canonical_rel: token.clone(),
            target_label: label,
            target_rel: token,
            direction: RelationDirection::Forward,
            was_alias: false,
            backward_provenance: false,
        });
    }
    None
}

/// Whether `label` (from a body `**<Label>:** [[key]]` line) is a recognized forward relation that
/// participates in `cited_target_closed`: recognized in the core ontology or `custom_relations`,
/// and not backward provenance (`Supersedes`, `Replaces`, `Promoted from`, `Discovered from`,
/// `Grown from`, `Caused by`, or `Superseded by`).
pub fn is_forward_typed_relation(label: &str, custom_relations: &BTreeSet<String>) -> bool {
    let Some(resolved) = classify_relation_label(label, custom_relations) else {
        return false;
    };
    if resolved.backward_provenance {
        return false;
    }
    // `Superseded by` is written on closed/superseded entries; if present on a live entry, it
    // points to the replacement rather than a dependency that closed behind it.
    if resolved.written_rel == "superseded_by" {
        return false;
    }
    true
}

/// Sorted list of canonical relation names (and accepted inverses) valid for `--rel` in a
/// collection with `custom_relations`.
pub fn valid_relation_names(custom_relations: &BTreeSet<String>) -> Vec<String> {
    let mut names: BTreeSet<String> = BTreeSet::new();
    for spec in &CORE_RELATIONS {
        names.insert(spec.canonical.to_owned());
        if let Some(inv) = spec.inverse {
            names.insert(inv.to_owned());
        }
    }
    for custom in custom_relations {
        names.insert(custom.clone());
    }
    names.into_iter().collect()
}

/// Canonical core relations marked `acyclic: true` in [`CORE_RELATIONS`].
pub fn acyclic_core_relations() -> impl Iterator<Item = &'static str> {
    CORE_RELATIONS
        .iter()
        .filter(|spec| spec.acyclic)
        .map(|spec| spec.canonical)
}

/// If `rel_token` (already `snake_case`) is an inverse or alias of a core relation rather than its
/// canonical name, returns `(role, canonical)` where `role` is `"an inverse"` or `"an alias"`.
pub fn non_canonical_core_relation(rel_token: &str) -> Option<(&'static str, &'static str)> {
    for spec in &CORE_RELATIONS {
        if spec.inverse == Some(rel_token) {
            return Some(("an inverse", spec.canonical));
        }
        if spec.aliases.contains(&rel_token) {
            return Some(("an alias", spec.canonical));
        }
    }
    None
}

/// Resolve a CLI/JSON relation name (`--rel <raw>=<key>`, `--unrel <raw>=<key>`, or shorthand flag)
/// against the core ontology and the collection's declared `custom_relations`.
pub fn resolve_cli_relation(
    raw: &str,
    custom_relations: &BTreeSet<String>,
) -> Result<ResolvedRelation, Vec<String>> {
    classify_relation_label(raw, custom_relations)
        .ok_or_else(|| valid_relation_names(custom_relations))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_eleven_core_relations_inverses_and_aliases_classify_cleanly() {
        let empty = BTreeSet::new();

        // Forward canonical
        let dep = classify_relation_label("Depends on", &empty).unwrap();
        assert_eq!(dep.canonical_rel, "depends_on");
        assert_eq!(dep.direction, RelationDirection::Forward);
        assert!(!dep.was_alias);
        assert_eq!(dep.target_label, "Depends on");

        // Inverse -> canonical `depends_on` with `Inverse` direction
        let blk = classify_relation_label("Blocks", &empty).unwrap();
        assert_eq!(blk.canonical_rel, "depends_on");
        assert_eq!(blk.direction, RelationDirection::Inverse);
        assert!(!blk.was_alias);
        assert_eq!(blk.target_label, "Blocks");

        // Aliases -> canonical with `was_alias = true`
        for (alias, want_canon, want_dir) in [
            ("blocked_by", "depends_on", RelationDirection::Forward),
            ("waits-on", "depends_on", RelationDirection::Forward),
            ("assumes", "rests_on", RelationDirection::Forward),
            ("supports", "rests_on", RelationDirection::Inverse),
            ("superseded_by", "supersedes", RelationDirection::Inverse),
            (
                "contradicts",
                "conflicts_with",
                RelationDirection::Symmetric,
            ),
            ("excludes", "conflicts_with", RelationDirection::Symmetric),
            ("implemented_by", "implements", RelationDirection::Inverse),
            ("verifies", "verified_by", RelationDirection::Inverse),
            ("proved_by", "verified_by", RelationDirection::Forward),
            ("contains", "part_of", RelationDirection::Inverse),
            ("parent", "part_of", RelationDirection::Forward),
            ("epic", "part_of", RelationDirection::Forward),
            ("promoted_to", "promoted_from", RelationDirection::Inverse),
            ("grown_from", "discovered_from", RelationDirection::Forward),
            ("caused_by", "discovered_from", RelationDirection::Forward),
            ("duplicates", "duplicates", RelationDirection::Symmetric),
            ("related", "relates_to", RelationDirection::Symmetric),
            ("see_also", "relates_to", RelationDirection::Symmetric),
        ] {
            let res = classify_relation_label(alias, &empty)
                .unwrap_or_else(|| panic!("expected `{alias}` to classify"));
            assert_eq!(res.canonical_rel, want_canon, "{alias}");
            assert_eq!(res.direction, want_dir, "{alias}");
        }
        assert!(
            classify_relation_label("waits_on", &empty)
                .unwrap()
                .was_alias
        );
        assert!(
            !classify_relation_label("supports", &empty)
                .unwrap()
                .was_alias
        );
    }

    #[test]
    fn prose_bold_headers_decontaminate_to_none_while_declared_custom_relations_classify() {
        let empty = BTreeSet::new();
        for prose in [
            "Root cause",
            "Fix wanted",
            "Evidence",
            "Note",
            "Holds",
            "Context",
            "Summary",
            "Cites",
            "Mutates",
        ] {
            assert_eq!(
                classify_relation_label(prose, &empty),
                None,
                "`{prose}` must not pollute KG relations"
            );
            assert!(!is_forward_typed_relation(prose, &empty), "{prose}");
        }

        let custom = BTreeSet::from(["provides".to_owned(), "requires".to_owned()]);
        let prov = classify_relation_label("Provides", &custom).unwrap();
        assert_eq!(prov.canonical_rel, "provides");
        assert_eq!(prov.direction, RelationDirection::Forward);
        assert_eq!(prov.target_label, "Provides");
        assert!(is_forward_typed_relation("Provides", &custom));
        assert!(is_forward_typed_relation("Requires", &custom));
        // Unrecognized prose stays None even when custom relations exist.
        assert_eq!(classify_relation_label("Root cause", &custom), None);
    }

    #[test]
    fn backward_provenance_relations_do_not_count_as_forward_for_cited_target_closed() {
        let empty = BTreeSet::new();
        for backward in [
            "Supersedes",
            "Replaces",
            "Promoted from",
            "Discovered from",
            "Grown from",
            "Caused by",
            "Superseded by",
        ] {
            assert!(
                !is_forward_typed_relation(backward, &empty),
                "`{backward}` is backward provenance"
            );
        }
        for forward in [
            "Depends on",
            "Blocks",
            "Rests on",
            "Implements",
            "Verified by",
            "Part of",
        ] {
            assert!(
                is_forward_typed_relation(forward, &empty),
                "`{forward}` is a forward typed relation"
            );
        }
        assert_eq!(
            acyclic_core_relations().collect::<Vec<_>>(),
            vec!["depends_on", "rests_on", "supersedes", "part_of"]
        );
        assert_eq!(
            non_canonical_core_relation("blocks"),
            Some(("an inverse", "depends_on"))
        );
        assert_eq!(
            non_canonical_core_relation("waits_on"),
            Some(("an alias", "depends_on"))
        );
        assert_eq!(non_canonical_core_relation("depends_on"), None);
        assert_eq!(non_canonical_core_relation("provides"), None);
    }

    #[test]
    fn replaces_prose_header_stays_untyped_prose_cite() {
        let empty = BTreeSet::new();
        assert!(
            classify_relation_label("Replaces", &empty).is_none(),
            "`Replaces` must stay an untyped prose_cite so partial replacements do not mark open targets superseded"
        );
        assert!(classify_relation_label("replaces", &empty).is_none());
        let sup = classify_relation_label("Supersedes", &empty).expect("Supersedes is canonical");
        assert_eq!(sup.canonical_rel, "supersedes");
        assert_eq!(sup.direction, RelationDirection::Forward);
    }
}
