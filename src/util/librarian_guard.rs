/// Guard that rejects direct reads/edits on a ledger file.
///
/// A ledger is a markdown file whose frontmatter declares an `entry_prefix`: it owns a
/// `PREFIX-N` id namespace whose counter only the server may advance. Agents use
/// `doc(action="append_entry")` for an entry and `doc(action="update")` for anything else,
/// so a heading never gets hand-written past the allocator.
use std::path::{Component, Path};

use crate::error::RecoverableError;

/// What the caller is about to do. The ledger refusal covers every access, and a refused
/// read is also told how to read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Access {
    /// A read.
    Read,
    /// An edit, whatever part of the file it touches.
    Write,
}

/// Returns a `RecoverableError` if `text` declares an `entry_prefix` — the one thing that
/// makes a file off-limits to a direct read or edit. Call it after the file has been read,
/// before any read or mutation logic. A file with a stamped `id:`, a catalog row or an
/// augmentation, and no `entry_prefix`, passes.
///
/// `path` is the caller's own spelling, named in the refusal; the decision reads the text
/// alone.
pub fn guard_not_librarian_managed(
    path: &str,
    text: &str,
    access: Access,
) -> Result<(), anyhow::Error> {
    if declared_entry_prefixes(text).is_empty() {
        return Ok(());
    }

    // The catalog owns document keys. A ledger's stamped id and its filename can both
    // differ from the key that doc actions accept.
    let lookup = Path::new(path);
    let rel_path = if lookup.is_absolute() || lookup.components().any(|c| c == Component::ParentDir)
    {
        let name = lookup.file_name().unwrap_or(lookup.as_os_str());
        serde_json::json!({"contains": name.to_string_lossy()})
    } else {
        let relative = lookup
            .components()
            .filter_map(|component| match component {
                Component::Normal(part) => part.to_str(),
                _ => None,
            })
            .collect::<Vec<_>>()
            .join("/");
        serde_json::json!({"eq": relative})
    };
    let find = serde_json::json!({
        "action": "find",
        "filter": {"rel_path": rel_path},
        "include_archived": true,
    });
    let find_arg = crate::util::text::shell_quote(&find.to_string())
        .expect("compact JSON escapes line breaks and control characters");
    let read_step = if access == Access::Read {
        concat!(
            "• Read it: ",
            r#"codescout call doc '{"action":"get","id":"<key>"}'"#,
            "\n"
        )
    } else {
        ""
    };
    let write_steps = concat!(
        r#"• Add an entry: codescout call doc '{"action":"append_entry","id":"<key>","id_prefix":"<PREFIX>"}'"#,
        "\n  then write the section with the id it returns.\n",
        "• Edit prose with a section-scoped update:\n  ",
        r###"codescout call doc '{"action":"update","id":"<key>","patch":{"body_edits":[{"heading":"## X","action":"edit","old_string":"...","new_string":"..."}]}}'"###,
    );
    let hint = format!(
        "• Find its document key: codescout call doc {find_arg}\n\
         \x20 Use the matching result's key as <key> below.\n\
         {read_step}{write_steps}"
    );
    // The sentence leads with what the access may do. A read is allowed through `doc get`, so its
    // refusal says how and bans nothing; the usage classifier keys on "is a librarian-managed
    // artifact" (`src/usage/db.rs`), which both sentences keep.
    let message = if access == Access::Read {
        format!(
            "'{path}' is a librarian-managed artifact (a ledger): read it with `codescout call doc get`, \
             not directly"
        )
    } else {
        format!(
            "'{path}' is a librarian-managed artifact (a ledger — it declares an entry_prefix, \
             and its PREFIX-N ids are allocated by the server) — do not read or edit it directly"
        )
    };
    Err(RecoverableError::with_hint(message, hint).into())
}

/// The id namespaces a file's frontmatter declares via `entry_prefix`, or empty
/// when it declares none.
///
/// A **ledger** — an artifact owning a `PREFIX-N` id namespace — is what makes a
/// markdown file off-limits to a direct read or edit. It carries no stamped `id:`
/// (the catalog derives ids from the path and does not need one) and needs no
/// augmentation: `allocate_entry_id`'s own error hint tells authors "No augmentation
/// and no entry_collection are needed". Its entry headings hand-written straight past
/// the allocator are how the R-N ledger came to reuse nine ids.
///
/// **Hand-parsed, not `serde_yml`, on purpose.** This guard sits in `util`, which does not
/// import from `src/librarian/`, so it cannot call `crate::markdown::frontmatter`. The librarian
/// is compiled into every build, `--no-default-features` included; the split is a layering choice
/// that no lane enforces.
///
/// Accepts all three YAML forms the allocator honours
/// (`raw_declared_prefixes` in `src/librarian/text/entry_section.rs`) — scalar, inline flow, and block
/// sequence — because quoting and flow style are properties of whichever writer last
/// emitted the file, never of the artifact. Making protection depend on that accident
/// is exactly the quoted-id defect (BL-33). That agreement is held by
/// `both_entry_prefix_readers_agree_on_every_yaml_form`, in `src/librarian/text/entry_section.rs`
/// with the allocator's reader: two
/// readers are forced by the layering, so the parity is enforced by a test
/// rather than by this sentence.
pub(crate) fn declared_entry_prefixes(text: &str) -> Vec<String> {
    let Some(rest) = text.strip_prefix("---\n") else {
        return Vec::new();
    };
    let mut lines = rest.lines();
    while let Some(line) = lines.next() {
        if line == "---" {
            return Vec::new();
        }
        let Some(val) = line.strip_prefix("entry_prefix:") else {
            continue;
        };
        let val = val.trim();
        // Inline flow: `entry_prefix: [F, W]`.
        if let Some(inner) = val.strip_circumfix('[', ']') {
            return inner.split(',').filter_map(clean_prefix).collect();
        }
        // Scalar: `entry_prefix: R`.
        if !val.is_empty() {
            return clean_prefix(val).into_iter().collect();
        }
        // Block sequence: the key's value is the `- F` lines that follow, at ANY
        // indentation. Flush items are valid YAML and are the style `serde_yml`
        // emits, so 5 of this repo's 45 `entry_prefix` ledgers use them — including
        // the busiest. The ITEM test is the only bound needed: the first line that is
        // not `- ` ends the sequence, which is what keeps a sibling key such as
        // `entry_high_water_F: 3` from being swallowed as a list item. An additional
        // indentation test also broke on the flush form and returned `[]`, silently
        // disabling both protections gated on this predicate.
        let mut out = Vec::new();
        for next in lines {
            if next == "---" {
                break;
            }
            let Some(item) = next.trim_start().strip_prefix("- ") else {
                break;
            };
            out.extend(clean_prefix(item));
        }
        return out;
    }
    Vec::new()
}

/// One declared prefix, unquoted and validated. `None` for anything that is not a
/// usable namespace — empty after trimming, or failing [`is_citable_entry_prefix`].
///
/// The validation is load-bearing rather than defensive: an empty prefix would make
/// every numbered heading in the file read as an entry.
fn clean_prefix(raw: &str) -> Option<String> {
    let p = strip_matching_quotes(raw.trim()).trim();
    is_citable_entry_prefix(p).then(|| p.to_string())
}

/// `true` for a prefix the entry-token grammar (`\b[A-Z]{1,3}-\d+\b`) can express: one to
/// three ASCII uppercase letters.
///
/// The ONE definition of that bound outside the regexes themselves, shared by this guard's
/// reader, the allocator's reader, and every write path that can declare or allocate under
/// a prefix. It used to live only here, while the allocator accepted any string — so
/// `DCTX` allocated, committed its high-water mark and wrote conformant headings under a
/// namespace no citation could address and no scan reported
/// (docs/issues/archive/2026-09-21-a-four-letter-entry-prefix-allocates-but-cannot-be-cited.md).
pub(crate) fn is_citable_entry_prefix(p: &str) -> bool {
    !p.is_empty() && p.len() <= 3 && p.bytes().all(|b| b.is_ascii_uppercase())
}

/// Strip one layer of matching `'` or `"`. An unbalanced or mismatched pair is
/// left alone, so a malformed prefix is rejected.
fn strip_matching_quotes(val: &str) -> &str {
    for q in ['\'', '"'] {
        if let Some(inner) = val.strip_circumfix(q, q) {
            return inner;
        }
    }
    val
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALL_ACCESS: [Access; 2] = [Access::Read, Access::Write];

    fn refusal(path: &str, text: &str, access: Access) -> (String, String) {
        let err = guard_not_librarian_managed(path, text, access)
            .expect_err("a declared ledger must be refused");
        let re = err.downcast_ref::<RecoverableError>().unwrap();
        (
            re.message.clone(),
            re.hint().unwrap_or_default().to_string(),
        )
    }

    /// Proposition: an `expects_augmentation: true` marker alone does not make a document
    /// refused. A document that carries it and declares no `entry_prefix` is writable by
    /// every access. Fails if the guard starts reading that marker.
    #[test]
    fn a_document_with_expects_augmentation_and_no_entry_prefix_is_writable() {
        let text = "---\nkind: tracker\nstatus: active\nexpects_augmentation: true\n---\n\n# T\n";
        assert!(declared_entry_prefixes(text).is_empty(), "precondition");
        for access in ALL_ACCESS {
            guard_not_librarian_managed("docs/trackers/t.md", text, access)
                .unwrap_or_else(|e| panic!("{access:?}: must be writable, got {e}"));
        }
    }

    /// Proposition: a stamped 16-hex `id:` is not a refusal reason. Fails if the guard reads
    /// the stamp again.
    #[test]
    fn a_document_with_a_hex_id_and_no_entry_prefix_is_writable() {
        let text = "---\nid: '23421bbc5b226368'\nkind: doc\nstatus: draft\n---\n\n## A\n\nprose\n";
        assert!(declared_entry_prefixes(text).is_empty(), "precondition");
        for access in ALL_ACCESS {
            guard_not_librarian_managed("docs/g.md", text, access)
                .unwrap_or_else(|e| panic!("{access:?}: must be writable, got {e}"));
        }
    }

    /// Proposition: a declared `entry_prefix` refuses a write, even on a file that
    /// also carries a stamped id and `expects_augmentation` (the prefix is the reason, and the
    /// other two markers change nothing).
    #[test]
    fn a_document_with_an_entry_prefix_stays_refused_for_writes() {
        for (label, text) in [
            ("bare ledger", "---\nkind: tracker\nentry_prefix: ZZ\n---\n\n# L\n"),
            (
                "ledger with id and augmentation marker",
                "---\nid: '23421bbc5b226368'\nkind: tracker\nexpects_augmentation: true\nentry_prefix: ZZ\n---\n\n# L\n",
            ),
        ] {
            let (msg, hint) = refusal("docs/trackers/l.md", text, Access::Write);
            assert!(msg.contains("librarian-managed artifact"), "{label}: {msg}");
            assert!(msg.contains("a ledger"), "{label}: names its reason: {msg}");
            assert!(hint.contains("append_entry"), "{label}: {hint}");
        }
    }

    /// Proposition: a declared ledger is refused on every access, and the sentence of each
    /// access leads with what that access may do: a refused read says how to read, a refused
    /// write says that a direct edit is not allowed. A read refusal never says "do not read".
    #[test]
    fn a_declared_ledger_is_refused_on_every_access() {
        let text = "---\nkind: tracker\nstatus: active\nentry_prefix: ZZ\nentry_high_water_ZZ: 3\n---\n\n## ZZ-3 — an entry\n";
        let path = "docs/trackers/probe-ledger.md";
        let (msg, hint) = refusal(path, text, Access::Read);
        assert!(
            msg.contains("is a librarian-managed artifact"),
            "the usage classifier keys on this phrase: {msg}"
        );
        assert!(
            msg.contains("read it with"),
            "read: leads with the route: {msg}"
        );
        assert!(
            !msg.contains("do not read"),
            "read: no ban on reading: {msg}"
        );
        assert!(
            hint.contains(r#""action":"get""#),
            "read: the hint holds the get call: {hint}"
        );
        let (msg, _) = refusal(path, text, Access::Write);
        assert!(msg.contains("is a librarian-managed artifact"), "{msg}");
        assert!(
            msg.contains("do not read or edit it directly"),
            "write: {msg}"
        );
    }

    #[test]
    fn guard_passes_for_plain_markdown() {
        let text = "# A plain markdown file\nNo frontmatter.\n";
        assert!(guard_not_librarian_managed("docs/notes.md", text, Access::Write).is_ok());
    }

    /// A session log legitimately owns two namespaces (F-N frictions, W-N wins), and
    /// YAML serialises one key three different ways depending only on which writer
    /// last touched the file. `allocate_entry_id` honours all three
    /// (`raw_declared_prefixes` in `src/librarian/text/entry_section.rs`); a guard that honoured
    /// fewer would make protection depend on that formatting accident — the same
    /// mistake the quoted-id bug made (BL-33).
    #[test]
    fn every_yaml_form_of_entry_prefix_is_recognised() {
        for (label, text, want) in [
            (
                "scalar",
                "---\nkind: tracker\nentry_prefix: R\n---\n\n# L\n",
                vec!["R"],
            ),
            (
                "block sequence",
                "---\nkind: tracker\nentry_prefix:\n  - F\n  - W\n---\n\n# L\n",
                vec!["F", "W"],
            ),
            (
                "inline flow",
                "---\nkind: tracker\nentry_prefix: [F, W]\n---\n\n# L\n",
                vec!["F", "W"],
            ),
            (
                "quoted scalar",
                "---\nkind: tracker\nentry_prefix: 'HY'\n---\n\n# L\n",
                vec!["HY"],
            ),
        ] {
            assert_eq!(
                declared_entry_prefixes(text),
                want.iter().map(|s| s.to_string()).collect::<Vec<_>>(),
                "{label}: entry_prefix must parse whatever YAML form it was written in"
            );
        }
    }

    /// The declaration is a FRONTMATTER fact. A tracker that merely discusses
    /// `entry_prefix` in its prose — every convention doc in `docs/` does — owns no
    /// namespace, and inferring one from body text would make every such doc a
    /// ledger. Same boundary `allocate_entry_id` draws by scanning `fm.extra`
    /// rather than the document.
    #[test]
    fn entry_prefix_outside_frontmatter_declares_nothing() {
        for (label, text) in [
            (
                "after the closing delimiter",
                "---\nkind: tracker\n---\n\n# Guide\n\nDeclare it with `entry_prefix: R`.\n",
            ),
            (
                "no frontmatter block at all",
                "# Guide\n\nentry_prefix: R\n",
            ),
        ] {
            assert!(
                declared_entry_prefixes(text).is_empty(),
                "{label}: only a frontmatter key declares a ledger"
            );
        }
    }

    /// An empty or valueless declaration is not a namespace. Returning a prefix here
    /// would let the entry-heading regex match every numbered heading in the file.
    #[test]
    fn a_valueless_entry_prefix_declares_nothing() {
        for (label, text) in [
            (
                "bare key",
                "---\nkind: tracker\nentry_prefix:\n---\n\n# L\n",
            ),
            (
                "empty string",
                "---\nkind: tracker\nentry_prefix: ''\n---\n\n# L\n",
            ),
            (
                "empty flow list",
                "---\nkind: tracker\nentry_prefix: []\n---\n\n# L\n",
            ),
        ] {
            assert!(
                declared_entry_prefixes(text).is_empty(),
                "{label}: a valueless declaration owns no namespace"
            );
        }
    }

    /// A ledger's refusal is the only thing routing an author who wanted to edit its
    /// prose, so both routes must appear: `append_entry` for a new entry, `body_edits` for
    /// everything else. A hint naming only one of them is the failure mode being avoided.
    #[test]
    fn a_ledger_refusal_names_both_the_entry_route_and_the_prose_route() {
        let text = "---\nkind: tracker\nentry_prefix: R\n---\n\n## Prose\n";
        let (_, hint) = refusal("docs/trackers/recon.md", text, Access::Read);
        assert!(hint.contains("append_entry"), "the entry route: {hint}");
        assert!(hint.contains("body_edits"), "the prose route: {hint}");
    }

    /// A refused read gets the command for reading the ledger by its document key.
    /// `docs/issues/archive/2026-10-26-librarian-guard-refusals-print-a-placeholder-id-and-a-ledger-read-has-no-read-route.md`
    #[test]
    fn a_ledger_read_refusal_names_the_read_route() {
        let text = "---\nkind: template\nentry_prefix: F\n---\n\n## Prose\n";
        let (_, hint) = refusal("docs/templates/session-log.md", text, Access::Read);
        assert!(
            hint.contains(r#"codescout call doc '{"action":"get","id":"<key>"}'"#),
            "a refused read must be told how to read: {hint}"
        );
    }

    /// A write refusal does not need the read route; it stays as narrow as it was.
    #[test]
    fn a_ledger_write_refusal_does_not_grow_a_read_route() {
        let text = "---\nkind: template\nentry_prefix: F\n---\n\n## Prose\n";
        let (_, hint) = refusal("docs/templates/session-log.md", text, Access::Write);
        assert!(
            !hint.contains(r#"codescout call doc '{"action":"get","id":"<key>"}'"#),
            "got: {hint}"
        );
    }

    /// A stamped id does not address the ledger in doc commands.
    #[test]
    fn a_ledger_refusal_looks_up_the_key_even_when_the_file_has_a_stamped_id() {
        let text = "---\nid: 'abc513d3ee0f0b50'\nkind: bug\nentry_prefix: B\n---\n\n## Summary\n";
        let (_, hint) = refusal("docs/issues/b.md", text, Access::Write);
        assert!(hint.contains("codescout call doc"), "{hint}");
        assert!(hint.contains(r#""eq":"docs/issues/b.md""#), "{hint}");
        assert!(hint.contains(r#""id":"<key>""#), "{hint}");
        assert!(!hint.contains("abc513d3ee0f0b50"), "{hint}");
    }

    /// A key lookup uses the repo-relative path and includes archived ledgers.
    #[test]
    fn a_refusal_with_no_id_looks_up_the_key_by_relative_path() {
        let text = "---\nkind: template\nentry_prefix: F\n---\n\n## Prose\n";
        let (_, hint) = refusal("./docs/templates//session-log.md", text, Access::Write);
        assert!(
            hint.contains(r#""rel_path":{"eq":"docs/templates/session-log.md"}"#),
            "must name the lookup by the path the call used: {hint}"
        );
        assert!(hint.contains(r#""include_archived":true"#), "{hint}");
    }

    /// An absolute path cannot match a repo-relative path. Look up by basename and let the
    /// reader pick the matching path.
    #[test]
    fn the_find_lookup_for_an_absolute_path_uses_the_file_name() {
        let text = "---\nkind: template\nentry_prefix: F\n---\n";
        let (_, hint) = refusal("/repo/docs/templates/session-log.md", text, Access::Read);
        assert!(
            hint.contains(r#""rel_path":{"contains":"session-log.md"}"#),
            "an absolute path cannot match a repo-relative rel_path: {hint}"
        );
    }
}
