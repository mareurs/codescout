/// Guard that rejects direct reads/edits on a ledger file.
///
/// A ledger is a markdown file whose frontmatter declares an `entry_prefix`: it owns a
/// `PREFIX-N` id namespace whose counter only the server may advance. Agents use
/// `doc(action="append_entry")` for an entry and `doc(action="update")` for anything else,
/// so a heading never gets hand-written past the allocator.
use crate::tools::RecoverableError;

/// What the caller is about to do. The ledger refusal covers every access, and a refused
/// read is also told how to read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Access {
    /// A read.
    Read,
    /// A write the caller knows is confined to the body — no frontmatter key is touched.
    BodyWrite,
    /// A write that touches frontmatter, **or one whose extent the caller cannot bound**.
    /// `edit_file` replaces raw text anywhere in the file, so it passes this rather than
    /// proving a negative about where its `old_string` matched.
    FrontmatterWrite,
}

/// Returns a `RecoverableError` if `text` declares an `entry_prefix` — the one thing that
/// makes a file off-limits to a direct read or edit. Call it after the file has been read,
/// before any read or mutation logic. A file with a stamped `id:`, a catalog row or an
/// augmentation, and no `entry_prefix`, passes.
///
/// `path` is the caller's own spelling, named in the refusal. `abs_path` is accepted for the
/// call sites that hold one; the decision reads the text alone.
pub fn guard_not_librarian_managed(
    path: &str,
    text: &str,
    _abs_path: Option<&std::path::Path>,
    access: Access,
) -> Result<(), anyhow::Error> {
    if declared_entry_prefixes(text).is_empty() {
        return Ok(());
    }

    // The id the hint tells the caller to type. The file's own frontmatter carries it when it
    // has one; a ledger routinely carries none, and then the hint must say how to FIND it by
    // the path the refused call named, because a literal `<id>` reads as the value to type.
    // `find`'s `rel_path` is repo-relative and matched by substring, so an absolute path would
    // never match it: the file name does, and is distinctive.
    // docs/issues/archive/2026-10-26-librarian-guard-refusals-print-a-placeholder-id-and-a-ledger-read-has-no-read-route.md
    let (id_arg, find_step) = match frontmatter_id(text) {
        Some(id) => (format!("id=\"{id}\""), String::new()),
        None => {
            let key = if path.starts_with('/') {
                path.rsplit('/').next().unwrap_or(path)
            } else {
                path
            };
            (
                "id=\"<id from the find above>\"".to_string(),
                format!("• Find the id:  doc(action=\"find\", rel_path=\"{key}\")\n"),
            )
        }
    };
    // A ledger's file is where its state lives, so its refusal routes two different intents:
    // an entry goes through the allocator; anything else (prose, a typo, a heading) is an
    // ordinary edit that `body_edits` performs section-scoped. A READ is refused too, and the
    // write routes do not show the body, so it also gets the read route.
    let read_step = if access == Access::Read {
        format!("• Read it:  doc(action=\"get\", {id_arg})\n")
    } else {
        String::new()
    };
    let hint = format!(
        "This file is a ledger — it owns a PREFIX-N id namespace.\n\
         {find_step}{read_step}\
         • Add an entry:  doc(action=\"append_entry\", {id_arg}, id_prefix=\"<PREFIX>\")\n\
         \x20 then write the section yourself with the id it returns.\n\
         • Edit anything else (prose, a heading, a typo):\n\
         \x20 doc(action=\"update\", {id_arg}, patch={{body_edits: [{{heading: \"## X\", \
         action: \"edit\", old_string: \"...\", new_string: \"...\"}}]}})"
    );
    Err(RecoverableError::with_hint(
        format!(
            "'{path}' is a librarian-managed artifact (a ledger — it declares an entry_prefix, \
             and its PREFIX-N ids are allocated by the server) — do not read or edit it directly"
        ),
        hint,
    )
    .into())
}

/// The librarian id the file's frontmatter carries, unquoted, or `None` when it carries none
/// (a ledger routinely has no `id:`). Hand-parsed for the reason
/// [`declared_entry_prefixes`] gives. The first `id:` line decides, as it always has.
fn frontmatter_id(text: &str) -> Option<&str> {
    let rest = text.strip_prefix("---\n")?;
    for line in rest.lines() {
        if line == "---" {
            break;
        }
        if let Some(val) = line.strip_prefix("id:") {
            let val = val.trim();
            return is_librarian_id(val).then(|| strip_matching_quotes(val));
        }
    }
    None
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
/// import from `src/librarian/`, so it cannot call `crate::librarian::frontmatter`. The librarian
/// is compiled into every build, `--no-default-features` included; the split is a layering choice
/// that no lane enforces.
/// That is also why [`frontmatter_id`] hand-parses `id:`.
///
/// Accepts all three YAML forms `allocate_entry_id` honours
/// (`src/librarian/catalog/augmentation.rs`) — scalar, inline flow, and block
/// sequence — because quoting and flow style are properties of whichever writer last
/// emitted the file, never of the artifact. Making protection depend on that accident
/// is exactly the quoted-id defect (BL-33). That agreement is held by
/// `both_entry_prefix_readers_agree_on_every_yaml_form`, beside the allocator: two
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

/// `true` for a librarian id — exactly 16 lowercase hex characters — accepting
/// whatever quoting the frontmatter happened to be serialised with.
///
/// Quoting is not a property of the artifact. The same id round-trips as
/// `id: abc…` or `id: 'abc…'` depending only on which writer last emitted the
/// file, so testing the raw token's length made *protection* depend on that
/// accident: a quoted id is 18 characters, failed the length test, and the file
/// read as unmanaged. Measured 2026-08-16, `docs/trackers/` alone had 12 files
/// guarded and 15 unguarded on that basis — including the active work queue.
/// BL-33 / `docs/issues/archive/2026-08-16-librarian-guard-misses-quoted-frontmatter-ids.md`.
///
/// It validates *shape*, never *value*, and it does not decide the guard: a stamped `id:` is
/// read only to name the file in a ledger's refusal hint.
pub(crate) fn is_librarian_id(val: &str) -> bool {
    let val = strip_matching_quotes(val);
    val.len() == 16 && val.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

/// Strip one layer of matching `'` or `"`. An unbalanced or mismatched pair is
/// left alone, so a malformed value fails the hex test rather than being coerced
/// through it.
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

    const ALL_ACCESS: [Access; 3] = [Access::Read, Access::BodyWrite, Access::FrontmatterWrite];

    fn refusal(path: &str, text: &str, access: Access) -> (String, String) {
        let err = guard_not_librarian_managed(path, text, None, access)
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
            guard_not_librarian_managed(
                "docs/trackers/t.md",
                text,
                Some(std::path::Path::new("/repo/docs/trackers/t.md")),
                access,
            )
            .unwrap_or_else(|e| panic!("{access:?}: must be writable, got {e}"));
        }
    }

    /// Proposition: a stamped 16-hex `id:` is not a refusal reason. Fails if the guard reads
    /// the stamp again.
    #[test]
    fn a_document_with_a_hex_id_and_no_entry_prefix_is_writable() {
        let text = "---\nid: '23421bbc5b226368'\nkind: doc\nstatus: draft\n---\n\n## A\n\nprose\n";
        assert_eq!(
            frontmatter_id(text),
            Some("23421bbc5b226368"),
            "precondition"
        );
        assert!(declared_entry_prefixes(text).is_empty(), "precondition");
        for access in ALL_ACCESS {
            guard_not_librarian_managed("docs/g.md", text, None, access)
                .unwrap_or_else(|e| panic!("{access:?}: must be writable, got {e}"));
        }
    }

    /// Proposition: a declared `entry_prefix` refuses a frontmatter write, even on a file that
    /// also carries a stamped id and `expects_augmentation` (the prefix is the reason, and the
    /// other two markers change nothing).
    #[test]
    fn a_document_with_an_entry_prefix_stays_refused_for_frontmatter_writes() {
        for (label, text) in [
            ("bare ledger", "---\nkind: tracker\nentry_prefix: ZZ\n---\n\n# L\n"),
            (
                "ledger with id and augmentation marker",
                "---\nid: '23421bbc5b226368'\nkind: tracker\nexpects_augmentation: true\nentry_prefix: ZZ\n---\n\n# L\n",
            ),
        ] {
            let (msg, hint) = refusal("docs/trackers/l.md", text, Access::FrontmatterWrite);
            assert!(msg.contains("librarian-managed artifact"), "{label}: {msg}");
            assert!(msg.contains("a ledger"), "{label}: names its reason: {msg}");
            assert!(hint.contains("append_entry"), "{label}: {hint}");
        }
    }

    /// Proposition: the ledger refusal covers every access, and its sentence says so.
    #[test]
    fn a_declared_ledger_is_refused_on_every_access() {
        let text = "---\nkind: tracker\nstatus: active\nentry_prefix: ZZ\nentry_high_water_ZZ: 3\n---\n\n## ZZ-3 — an entry\n";
        for access in ALL_ACCESS {
            let (msg, _) = refusal("docs/trackers/probe-ledger.md", text, access);
            assert!(
                msg.contains("do not read or edit it directly"),
                "{access:?}: {msg}"
            );
        }
    }

    /// Proposition: `frontmatter_id` reads the id whatever YAML quoting wrote it, and a
    /// refusal names that id. Fails if the quote-stripping is dropped.
    #[test]
    fn an_id_is_read_whatever_yaml_quoting_it_was_serialised_with() {
        for (label, line) in [
            ("bare", "id: 9a892c2a5976e296"),
            ("single-quoted", "id: '9a892c2a5976e296'"),
            ("double-quoted", "id: \"9a892c2a5976e296\""),
            ("extra spacing", "id:   9a892c2a5976e296"),
            ("no space", "id:9a892c2a5976e296"),
        ] {
            let text = format!("---\n{line}\nkind: tracker\n---\n\n# Body\n");
            assert_eq!(frontmatter_id(&text), Some("9a892c2a5976e296"), "{label}");
        }
    }

    /// Proposition: accepting quotes does not loosen the id rule, and a file with no
    /// frontmatter has no id.
    #[test]
    fn a_malformed_id_or_no_frontmatter_has_no_id() {
        for (label, text) in [
            ("no frontmatter", "# Just a heading\n".to_string()),
            ("too short", "---\nid: 'abc123'\n---\n".to_string()),
            (
                "uppercase",
                "---\nid: '9A892C2A5976E296'\n---\n".to_string(),
            ),
            ("non-hex", "---\nid: 'zzzzzzzzzzzzzzzz'\n---\n".to_string()),
            (
                "mismatched quotes",
                "---\nid: '9a892c2a5976e296\"\n---\n".to_string(),
            ),
            (
                "unterminated",
                "---\nid: '9a892c2a5976e296\n---\n".to_string(),
            ),
            ("empty quotes", "---\nid: ''\n---\n".to_string()),
        ] {
            assert_eq!(frontmatter_id(&text), None, "{label}");
        }
    }

    #[test]
    fn guard_passes_for_plain_markdown() {
        let text = "# A plain markdown file\nNo frontmatter.\n";
        assert!(
            guard_not_librarian_managed("docs/notes.md", text, None, Access::FrontmatterWrite)
                .is_ok()
        );
    }

    /// A session log legitimately owns two namespaces (F-N frictions, W-N wins), and
    /// YAML serialises one key three different ways depending only on which writer
    /// last touched the file. `allocate_entry_id` honours all three
    /// (`src/librarian/catalog/augmentation.rs:798-802`); a guard that honoured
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

    /// A refused READ of a ledger is told how to read: `doc(action="get")` shows its body.
    /// `docs/issues/archive/2026-10-26-librarian-guard-refusals-print-a-placeholder-id-and-a-ledger-read-has-no-read-route.md`
    #[test]
    fn a_ledger_read_refusal_names_the_read_route() {
        let text = "---\nkind: template\nentry_prefix: F\n---\n\n## Prose\n";
        let (_, hint) = refusal("docs/templates/session-log.md", text, Access::Read);
        assert!(
            hint.contains("doc(action=\"get\""),
            "a refused read must be told how to read: {hint}"
        );
    }

    /// A write refusal does not need the read route; it stays as narrow as it was.
    #[test]
    fn a_ledger_write_refusal_does_not_grow_a_read_route() {
        let text = "---\nkind: template\nentry_prefix: F\n---\n\n## Prose\n";
        let (_, hint) = refusal(
            "docs/templates/session-log.md",
            text,
            Access::FrontmatterWrite,
        );
        assert!(!hint.contains("doc(action=\"get\""), "got: {hint}");
    }

    /// The hint printed the literal `id="<id>"` although the file's own frontmatter carries the
    /// id. When the guard can read it, it must name it.
    #[test]
    fn a_ledger_refusal_names_the_files_own_id_not_a_placeholder() {
        let text = "---\nid: 'abc513d3ee0f0b50'\nkind: bug\nentry_prefix: B\n---\n\n## Summary\n";
        let (_, hint) = refusal("docs/issues/b.md", text, Access::FrontmatterWrite);
        assert!(hint.contains("id=\"abc513d3ee0f0b50\""), "got: {hint}");
        assert!(
            !hint.contains("<id>"),
            "no placeholder when the id is known: {hint}"
        );
    }

    /// A ledger may carry no `id:`. The guard cannot name an id it does not have, so it must
    /// say how to find it, by the path the refused call named, and must not leave the bare
    /// `<id>` placeholder as if it were the value to type.
    #[test]
    fn a_refusal_with_no_id_in_the_file_says_how_to_find_it() {
        let text = "---\nkind: template\nentry_prefix: F\n---\n\n## Prose\n";
        let (_, hint) = refusal(
            "docs/templates/session-log.md",
            text,
            Access::FrontmatterWrite,
        );
        assert!(
            hint.contains("doc(action=\"find\", rel_path=\"docs/templates/session-log.md\")"),
            "must name the lookup by the path the call used: {hint}"
        );
        assert!(
            !hint.contains("id=\"<id>\""),
            "the bare placeholder reads as a value to type: {hint}"
        );
    }

    /// `find`'s `rel_path` is repo-relative and matched by substring, so an ABSOLUTE path the
    /// caller typed would never match it. The lookup must use the file name then.
    #[test]
    fn the_find_lookup_for_an_absolute_path_uses_the_file_name() {
        let text = "---\nkind: template\nentry_prefix: F\n---\n";
        let (_, hint) = refusal("/repo/docs/templates/session-log.md", text, Access::Read);
        assert!(
            hint.contains("rel_path=\"session-log.md\""),
            "an absolute path cannot match a repo-relative rel_path: {hint}"
        );
    }
}
