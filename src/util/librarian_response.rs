//! Path-shape queries over librarian tool responses, kept in `util` rather than under
//! `src/librarian/`.
//!
//! The scan is pure `serde_json` and needs no librarian type, and its two callers sit in
//! different layers: `librarian::adapter` and `prompts::guide_index`. Keeping it in `util`
//! lets both reach it without `prompts` depending on the librarian tree.
//!
//! Same split as [`super::librarian_guard`]: the half with no librarian dependency lives in
//! `util`. That is a layering choice, not a feature boundary: the librarian is compiled into
//! every build, so no lane enforces it.

use serde_json::Value;

/// Whether a librarian response names a path containing `needle`.
///
/// Generalised from the bug-file/tracker-path check in `librarian::adapter` so a section
/// declaration can carry an arbitrary `path~<substring>` predicate. The scanned shapes
/// are still deliberately shallow: top-level `abs_path`/`rel_path`, top-level
/// `old_abs_path`/`new_abs_path` (a `move` result, added 2026-10-17), one level into a
/// `find`-style `items` array, and `path` inside a `doctor`-style `violations` array.
/// Each is enumerated explicitly because a missing shape fails
/// as a *wrong guide* rather than an error — see
/// `docs/issues/archive/2026-08-20-doctor-entry-validity-rows-never-route-to-tracker-conventions.md`
/// for the case where `doctor` was the missing shape.
///
/// Separators are normalized before matching. A backslash-spelled Windows path
/// matched nothing against the hardcoded forward-slash needle and silently
/// delivered the *wrong* guide instead of erroring — measured under wine,
/// 2026-08-26, once Git Bash was available there to separate this from the
/// no-POSIX-shell failures it had been hiding behind.
///
/// A response that carries a top-level `collection` names an entry made in a lifecycle
/// collection. That entry lives under `docs/trackers/`, but the flat-tracker sections declared
/// with `path~docs/trackers/` do not describe it, so it matches no path.
pub fn names_path_containing(result: &Value, needle: &str) -> bool {
    if result.get("collection").is_some_and(Value::is_string) {
        return false;
    }
    fn hit(v: Option<&Value>, needle: &str) -> bool {
        v.and_then(Value::as_str)
            .is_some_and(|p| p.replace('\\', "/").contains(needle))
    }
    fn any_path_field(obj: &Value, needle: &str) -> bool {
        hit(obj.get("abs_path"), needle) || hit(obj.get("rel_path"), needle)
    }

    if any_path_field(result, needle) {
        return true;
    }
    // `move` -- the archive flow -- names the artifact only as the pair it moved between,
    // never as `abs_path` (`src/librarian/tools/mv.rs`). Either half counts: an archive
    // goes FROM the tracked directory TO its `archive/` child, and a move out of one still
    // routes by where it started. Top-level only, like `abs_path`: no other response
    // carries these keys, so the blast radius is exactly `move`.
    if hit(result.get("old_abs_path"), needle) || hit(result.get("new_abs_path"), needle) {
        return true;
    }
    if result
        .get("items")
        .and_then(Value::as_array)
        .is_some_and(|items| items.iter().any(|i| any_path_field(i, needle)))
    {
        return true;
    }
    // `doctor` is the one action whose rows carry neither `abs_path`/`rel_path` nor an
    // `items` array: it returns `violations: [{check, artifact_id, path, detail}]`
    // (`src/librarian/tools/doctor.rs:466`, field at `:135`). Scanned as its own key
    // rather than folded into `any_path_field`, which would widen the TOP-LEVEL check
    // across every response shape to serve one action; `violations` is unique to
    // `doctor`, so the blast radius is exactly that response.
    result
        .get("violations")
        .and_then(Value::as_array)
        .is_some_and(|rows| rows.iter().any(|row| hit(row.get("path"), needle)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn names_path_containing_generalises_and_normalises_separators() {
        let v = json!({"abs_path": "docs\\issues\\x.md"});
        assert!(names_path_containing(&v, "docs/issues/"));
        assert!(!names_path_containing(&v, "docs/trackers/"));
        // find-style items and doctor-style violations keep working.
        let items = json!({"items": [{"rel_path": "docs/trackers/t.md"}]});
        assert!(names_path_containing(&items, "docs/trackers/"));
        let viol = json!({"violations": [{"path": "docs/issues/b.md"}]});
        assert!(names_path_containing(&viol, "docs/issues/"));
    }

    /// The negative half for every documented response shape. Layering note: this module sits
    /// in `util` and is meant not to import from `src/librarian/`, but no lane enforces that now:
    /// the librarian is compiled into every build, so a reach-back would compile and pass here.
    #[test]
    fn scans_every_documented_shape_without_a_librarian_dependency() {
        // Absent needle in each shape — the negative half the separators test omits
        // for `items` and `violations`.
        let items = json!({"items": [{"rel_path": "src/main.rs"}]});
        assert!(!names_path_containing(&items, "docs/trackers/"));
        let viol = json!({"violations": [{"path": "src/main.rs"}]});
        assert!(!names_path_containing(&viol, "docs/issues/"));
        // A shape carrying no path field at all matches nothing.
        assert!(!names_path_containing(&json!({"ok": true}), "docs/"));
    }
    /// `doc(action="move")` is the archive flow, and its result names the artifact only as
    /// `old_abs_path`/`new_abs_path` -- no `abs_path`, no `items`. Both halves are scanned
    /// (an archive moves FROM `docs/issues/` TO `docs/issues/archive/`, so either would do;
    /// a move out of the tracked directories still routes by its source), and a move that
    /// touches neither names nothing.
    /// docs/trackers/ledgers/bugs/2026-11-22-tracker-conventions-sections-that-a-write-needs-are-declared.md
    #[test]
    fn a_move_result_names_the_paths_it_moved_between() {
        let archive = json!({
            "id": "0123456789abcdef",
            "previous_id": "fedcba9876543210",
            "old_abs_path": "/repo/docs/issues/2026-10-16-x.md",
            "new_abs_path": "/repo/docs/issues/archive/2026-10-16-x.md",
        });
        assert!(names_path_containing(&archive, "docs/issues/"));
        assert!(!names_path_containing(&archive, "docs/trackers/"));

        // Either half alone is enough, and separators are normalised on both.
        let out_of_trackers = json!({
            "old_abs_path": "C:\\repo\\docs\\trackers\\t.md",
            "new_abs_path": "/repo/docs/plans/t.md",
        });
        assert!(names_path_containing(&out_of_trackers, "docs/trackers/"));
        let into_trackers = json!({
            "old_abs_path": "/repo/docs/plans/t.md",
            "new_abs_path": "/repo/docs/trackers/t.md",
        });
        assert!(names_path_containing(&into_trackers, "docs/trackers/"));

        let unrelated = json!({
            "old_abs_path": "/repo/docs/plans/a.md",
            "new_abs_path": "/repo/docs/plans/archive/a.md",
        });
        assert!(!names_path_containing(&unrelated, "docs/issues/"));
        assert!(!names_path_containing(&unrelated, "docs/trackers/"));
    }

    /// A result that names only `rel_path` routes by it: the router reads `rel_path` beside
    /// `abs_path`, so a result may lose `abs_path` (E4c-2) without moving a guide. Pinned before
    /// `create` gains `rel_path` (E4c-1 Task 2): it passes before and after.
    #[test]
    fn the_guide_router_routes_on_rel_path_alone() {
        let create = json!({"id": "0123456789abcdef", "rel_path": "myproj/docs/trackers/t.md",
                            "key": "t"});
        assert!(names_path_containing(&create, "docs/trackers/"));
        assert!(!names_path_containing(&create, "docs/issues/"));
        let bug = json!({"rel_path": "docs/issues/b.md"});
        assert!(names_path_containing(&bug, "docs/issues/"));
        // A result that names no path routes nowhere.
        assert!(!names_path_containing(
            &json!({"id": "x", "updated": true}),
            "docs/trackers/"
        ));
    }
}
