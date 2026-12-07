pub(crate) mod flat_edit;

use anyhow::Result;
use serde::{Deserialize, Serialize};

/// A document's YAML frontmatter.
///
/// Every field carries BOTH `#[serde(default)]` (absent key → empty on read)
/// AND a `skip_serializing_if` (empty → absent key on write). The pair is what
/// makes a parse→edit→write round-trip idempotent: with `default` alone, an
/// unset `Option` came back out as an explicit `null` and an empty `Vec` as
/// `[]`, so any update churned the frontmatter of every file it touched with
/// keys the author never wrote. See
/// `docs/issues/archive/2026-07-13-artifact-update-frontmatter-null-churn.md`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct Frontmatter {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kind: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub status: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub owners: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tags: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub topic: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub time_scope: Option<String>,
    /// Custom / unrecognized frontmatter keys, captured verbatim so they
    /// survive a parse→edit→write round-trip (otherwise an update would
    /// silently drop them). Not catalog-indexed — not filterable via
    /// doc(find); readable on disk and surfaced by doc(get) as
    /// `extra`.
    #[serde(flatten)]
    pub extra: std::collections::BTreeMap<String, serde_json::Value>,
}

/// The frontmatter keys [`Frontmatter`] models as typed fields.
///
/// Kept beside the struct so the two cannot drift: adding a field above without
/// adding it here re-opens the hole below.
///
/// **Why this list has to exist.** `extra` is `#[serde(flatten)]`, so on the PARSE
/// side serde routes any of these keys to its typed field — `extra` can never
/// legitimately hold one. Nothing enforced the same on the WRITE side, where
/// [`write`] emits the typed fields via `serde_yml` and then appends each `extra`
/// pair as a raw line. An `extra` entry named `kind` therefore emitted a **second**
/// `kind:` line into the same mapping, and a duplicate key makes the whole block
/// unparseable — at which point the artifact loses its kind, status, title, owners
/// and tags in one step and silently drops out of its own ledger.
///
/// See `docs/issues/archive/2026-08-08-artifact-extra-key-collision-unclassifies-silently.md`.
pub const RESERVED_KEYS: &[&str] = &[
    "id",
    "kind",
    "status",
    "title",
    "owners",
    "tags",
    "topic",
    "time_scope",
];

/// Reserved keys present in an `extra` map, in [`RESERVED_KEYS`] order.
///
/// Empty is the healthy case. A non-empty result is always a caller error — see
/// [`RESERVED_KEYS`] for why parsing can never produce one.
pub fn reserved_keys_in_extra(
    extra: &std::collections::BTreeMap<String, serde_json::Value>,
) -> Vec<&'static str> {
    RESERVED_KEYS
        .iter()
        .copied()
        .filter(|k| extra.contains_key(*k))
        .collect()
}

/// Exact byte bounds of a YAML frontmatter block at the start of a markdown document.
///
/// The single delimiter framer shared by [`parse`], [`replace_body`], and
/// [`flat_edit::extract_frontmatter`], so typed reads, preserving splices, and
/// `edit_file(frontmatter=...)` always agree on whether a document carries frontmatter and where
/// its YAML and body bytes lie.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct FrontmatterBounds {
    /// Byte offset where the YAML content starts (immediately after opening `---\n` or `---\r\n`).
    pub yaml_start: usize,
    /// Byte offset where the YAML content ends (start of the closing `---` line).
    pub yaml_end: usize,
    /// Byte offset where the document body starts (immediately after the closing `---` line).
    pub body_start: usize,
    /// Line ending used by the opening `---` delimiter (`"\n"` or `"\r\n"`).
    pub open_eol: &'static str,
}

/// Locate the opening and closing `---` delimiters of a YAML frontmatter block.
///
/// Returns `Ok(None)` when `doc` does not open with `---\n` or `---\r\n`, and `Err` when it opens
/// with a frontmatter fence that has no closing `---` line.
pub(crate) fn scan_frontmatter(doc: &str) -> Result<Option<FrontmatterBounds>> {
    let Some((yaml_start, open_eol)) = frontmatter_open(doc) else {
        return Ok(None);
    };
    let rest = &doc[yaml_start..];
    let mut idx = 0usize;
    for line in rest.split_inclusive('\n') {
        if line.trim_end_matches(['\r', '\n']) == "---" {
            return Ok(Some(FrontmatterBounds {
                yaml_start,
                yaml_end: yaml_start + idx,
                body_start: yaml_start + idx + line.len(),
                open_eol,
            }));
        }
        idx += line.len();
    }
    anyhow::bail!(
        "frontmatter is malformed — file starts with `---` but no closing `---` delimiter found"
    )
}

pub fn parse(doc: &str) -> Result<(Option<Frontmatter>, &str)> {
    let Some(bounds) = scan_frontmatter(doc)? else {
        return Ok((None, doc));
    };
    let yaml_src = &doc[bounds.yaml_start..bounds.yaml_end];
    let fm: Frontmatter = serde_yml::from_str(yaml_src)
        .map_err(|e| anyhow::anyhow!("malformed frontmatter YAML: {e}"))?;
    Ok((Some(fm), &doc[bounds.body_start..]))
}

/// Number of lines that sit ABOVE `body` in `doc` — the frontmatter block's
/// height, and the amount every line number derived from `body` alone is short
/// by.
///
/// **Pass the pair a single [`parse`] call returned.** `parse`'s body is a
/// suffix subslice of the document it parsed, which is the whole derivation:
/// the prefix is everything before it. Handing in a body from one parse and a
/// document from another is the mistake this exists to make hard to commit — so
/// a pair that is NOT a suffix match returns `0` rather than a number computed
/// from unrelated text. That direction is deliberate: `0` reproduces the
/// pre-fix behaviour (ranges short by the frontmatter), whereas a wrong
/// non-zero offset points at a line that exists and is wrong, which reads as
/// correct.
pub fn body_line_offset(doc: &str, body: &str) -> usize {
    if !doc.ends_with(body) {
        return 0;
    }
    // `ends_with` guarantees the split is on a char boundary.
    doc[..doc.len() - body.len()].lines().count()
}

#[cfg(test)]
mod body_line_offset_tests {
    use super::*;

    #[test]
    fn a_document_without_frontmatter_has_no_offset() {
        let doc = "# Title\n\nbody\n";
        let (_, body) = parse(doc).unwrap();
        assert_eq!(body_line_offset(doc, body), 0);
    }

    #[test]
    fn the_offset_is_the_frontmatter_blocks_own_line_count() {
        // LOAD-BEARING: this block is exactly 4 lines (`---`, two keys, `---`),
        // so 4 is the only correct answer. Add or remove a key here and the
        // expected value below must move with it — that coupling is the point.
        // A hard-coded 4 against a block of some other height is what gives
        // this test the ability to fail at all.
        let doc = "---\nkind: tracker\nstatus: active\n---\n# Title\n\nbody\n";
        let (fm, body) = parse(doc).unwrap();
        assert!(
            fm.is_some(),
            "the fixture's frontmatter must actually parse"
        );
        assert_eq!(body, "# Title\n\nbody\n");
        assert_eq!(body_line_offset(doc, body), 4);
    }

    #[test]
    fn a_body_that_is_not_this_documents_body_yields_zero_not_a_wrong_number() {
        // The safe-direction guarantee: a mismatched pair degrades to "no
        // offset", never to an offset computed from a length coincidence.
        // `"ope\n"` is 4 bytes, so a naive `doc.len() - body.len()` would have
        // produced a confident, wrong prefix here instead of refusing.
        let doc = "---\nkind: tracker\n---\n# Title\n";
        assert_eq!(body_line_offset(doc, "ope\n"), 0);
    }

    #[test]
    fn crlf_frontmatter_counts_the_same_lines() {
        // `---\r\n` + one key + `---\r\n` = 3 lines. Pins that `str::lines()`
        // strips the `\r` rather than counting a phantom line.
        let doc = "---\r\nkind: tracker\r\n---\r\n# Title\r\n";
        let (_, body) = parse(doc).unwrap();
        assert_eq!(body_line_offset(doc, body), 3);
    }
}

pub fn write(fm: &Frontmatter, body: &str) -> String {
    // Serialize the first-class fields with serde_yml, but emit the `extra` map
    // ourselves. serde_yml conservatively quotes any string YAML 1.1 could
    // reinterpret — including ISO dates like `2026-07-17` → `'2026-07-17'`. The
    // `extra` values are consumed as raw text by downstream regex readers (e.g.
    // the SessionStart next-sweep-due nudge tests `/^\d{4}-\d{2}-\d{2}$/`), which
    // a quoted scalar silently fails. Emit each extra scalar bare when — and only
    // when — doing so round-trips as the identical string, so we shed spurious
    // quotes without ever turning a `"30"`/`"true"` string into a number/bool.
    // See docs/issues/archive/2026-07-17-artifact-extra-quotes-frontmatter-scalars.md.
    let mut first_class = fm.clone();
    let extra = std::mem::take(&mut first_class.extra);
    let mut yaml = serde_yml::to_string(&first_class).expect("frontmatter serializes");
    // An all-unset struct serializes to the empty-map token; drop it so only the
    // extra keys follow (matches the flatten behaviour for extra-only frontmatter).
    if yaml.trim() == "{}" {
        yaml.clear();
    }
    for (k, v) in &extra {
        // A reserved key here would emit a SECOND line for a key `serde_yml` already
        // wrote above, and a duplicate key makes the entire block unparseable — which
        // costs every field, not just this one. Dropping it is the safe direction: the
        // typed field above already carries that key with the catalog-indexed value.
        // Callers are refused at the input boundary (`doc(create|update)`); this is
        // the backstop for internal ones, and it is why `write` can stay infallible.
        if RESERVED_KEYS.contains(&k.as_str()) {
            continue;
        }
        match v {
            serde_json::Value::String(s) if scalar_can_be_bare(s) => {
                yaml.push_str(&format!("{k}: {s}\n"));
            }
            _ => {
                // Delegate this single pair to serde_yml — its quoting for
                // type-ambiguous scalars and its block style for arrays / nested
                // maps are preserved exactly as before.
                let mut pair = serde_json::Map::new();
                pair.insert(k.clone(), v.clone());
                let rendered = serde_yml::to_string(&serde_json::Value::Object(pair))
                    .expect("frontmatter pair serializes");
                yaml.push_str(&rendered);
            }
        }
    }
    format!("---\n{yaml}---\n{body}")
}

/// Wrap an artifact body for [`write`]: **exactly one** blank line separating the
/// frontmatter block from the first line of content, and **exactly one** trailing
/// newline.
///
/// [`write`] emits `---\n{yaml}---\n{body}` and appends nothing, so the leading `\n`
/// here is what produces the blank line a reader expects after the frontmatter, and the
/// trailing one is what makes the file newline-terminated.
///
/// **Both ends are normalised, and normalising is the whole point.** Both call sites
/// previously inlined `format!("\n{body}\n")`, which is idempotent only for a body
/// carrying neither newline — and a body read back out of an artifact carries the
/// trailing one by construction. So every round-trip edit of a managed artifact grew the
/// file by one blank line, attributed in the diff to whoever made the unrelated change.
/// Round-tripping is the sanctioned way to edit a ledger section too large for
/// `body_edits`, so those writes are not rare.
///
/// The head had the identical defect and was filed as though it did not: the bug's
/// § Mechanism reads *"normalisation at the head and apparently unconditional appending
/// at the tail"*. There was no head normalisation — the head merely receives input
/// without a leading newline in the common path, so it looked well-behaved.
/// `docs/issues/archive/2026-09-05-doc-update-body-appends-a-trailing-blank-line-every-write.md`
///
/// Extracted rather than fixed twice: two call sites had already inlined it, and a third
/// would re-introduce the defect silently. Same shape as `test-escape-hardening:I-2`.
pub fn render_body(body: &str) -> String {
    format!("\n{}\n", body.trim_matches('\n'))
}

/// Whether a string scalar can be emitted WITHOUT quotes on a `key: value`
/// frontmatter line. Two conditions must hold: it is structurally safe on a
/// single plain-scalar line (no newline, no YAML-significant punctuation, no
/// leading indicator char), AND it round-trips through the YAML parser as the
/// identical string. The round-trip check is what keeps type-ambiguous strings
/// (`"30"`, `"true"`, `"~"`) quoted — bare, YAML would resolve them to a
/// number / bool / null — while letting genuinely string-valued scalars such as
/// ISO dates (`2026-07-17`) stay bare, since the core schema resolves them to
/// strings anyway.
fn scalar_can_be_bare(s: &str) -> bool {
    if s.is_empty()
        || s != s.trim()
        || s.contains('\n')
        || s.contains(':')
        || s.contains('#')
        || s.contains('"')
        || s.contains('\'')
        || s.starts_with([
            '[', '{', '*', '?', '&', '!', '|', '>', '@', '`', '-', ',', ' ',
        ])
    {
        return false;
    }
    serde_yml::from_str::<serde_json::Value>(s)
        .map(|parsed| parsed == serde_json::Value::String(s.to_string()))
        .unwrap_or(false)
}

pub fn rewrite_frontmatter_normalizing(
    doc: &str,
    edit: impl FnOnce(&mut Frontmatter),
) -> Result<String> {
    let (fm_opt, body) = parse(doc)?;
    let mut fm = fm_opt.unwrap_or_default();
    edit(&mut fm);
    Ok(write(&fm, body))
}

/// Where the frontmatter block of `doc` starts its content, and the line ending of its opening
/// `---` line: `(5, "\r\n")` or `(4, "\n")`. `None` when `doc` does not open with a delimiter.
///
/// Every splice in this file starts here, so they agree with [`parse`] on where the block begins:
/// a splice that disagreed would edit body text.
fn frontmatter_open(doc: &str) -> Option<(usize, &'static str)> {
    if doc.starts_with("---\r\n") {
        Some((5, "\r\n"))
    } else if doc.starts_with("---\n") {
        Some((4, "\n"))
    } else {
        None
    }
}

/// Swap the frontmatter's top-level `<key>:` line for `value`, leaving every
/// other byte of the document untouched.
///
/// [`rewrite_frontmatter_normalizing`] is the wrong primitive for a one-field
/// write: it re-emits the whole block from the parsed struct, so a hand-authored
/// file comes back requoted, reordered, with flow sequences rendered as block
/// ones and null keys dropped. Worse, a `{Placeholder}` is valid YAML for a
/// *flow mapping*, so an ADR template's `created: {YYYY-MM-DD}` round-trips into
/// `created:\n  YYYY-MM-DD: null` — semantically identical, and no longer a
/// placeholder.
///
/// Measured twice through real callers. `move`: 3.5 changed lines per file on a
/// librarian-written corpus, **30** on a hand-authored one (BL-34). Then
/// `doc(update, patch={status})` on a hostile fixture: one field requested,
/// **seven** lines changed, six unrequested (BL-36). Value-preserving and
/// form-preserving are different properties; a targeted write owes both.
///
/// Returns `None` when there is nothing to splice — no frontmatter, or no
/// top-level `<key>:` line in it. That is a *decline*, not a failure: the caller
/// decides whether to fall back to the normalizing writer or leave the file
/// alone. Both callers do so deliberately, and for opposite reasons — `move`
/// leaves the file alone (a stale id is a broken citation; a reformat is data
/// loss), `update` falls back (the field must be written, and an absent key has
/// no line to replace).
pub fn replace_scalar_line(doc: &str, key: &str, value: &str) -> Option<String> {
    // Same delimiter scan `parse` performs, so the two agree on where the
    // frontmatter ends — a splice that disagreed would edit body text.
    let (after_open, _) = frontmatter_open(doc)?;

    // A value carrying a newline cannot BE a single line, so there is no splice
    // to make. Decline and let the caller choose — same contract as a missing key.
    if value.contains('\n') {
        return None;
    }

    let prefix = format!("{key}:");
    let rest = &doc[after_open..];
    let mut idx = 0usize;
    for line in rest.split_inclusive('\n') {
        let trimmed = line.trim_end_matches(['\r', '\n']);
        if trimmed == "---" {
            // Closing delimiter with no top-level `<key>:` above it. Any match
            // below is body text.
            return None;
        }
        // `trimmed`, not `line`, and no trim_start: an indented `<key>:` belongs
        // to a nested mapping, not to the artifact.
        if trimmed.starts_with(&prefix) {
            let start = after_open + idx;
            // `trimmed.len()` stops before the line ending, so the original `\n`
            // or `\r\n` is carried through untouched by the tail splice.
            let end = start + trimmed.len();
            let rendered = if scalar_can_be_bare(value) {
                format!("{key}: {value}")
            } else {
                // YAML single-quoted style escapes an apostrophe by doubling it.
                // The id-only ancestor of this function never hit that — ids are
                // hex — but a title or topic can carry one, and emitting it raw
                // would close the quote early and corrupt the whole block.
                format!("{key}: '{}'", value.replace('\'', "''"))
            };
            let mut out = String::with_capacity(doc.len() + rendered.len());
            out.push_str(&doc[..start]);
            out.push_str(&rendered);
            out.push_str(&doc[end..]);
            return Some(out);
        }
        idx += line.len();
    }
    None
}

/// Set a top-level integer `<key>:` line — splicing it in place when the key is
/// already present, inserting it just above the closing delimiter when it is not.
///
/// The insert half is why this is not simply [`replace_scalar_line`]. That function
/// *declines* on a missing key, and its two callers either leave the file alone or
/// fall back to the normalizing writer. Neither option is open to a caller that MUST
/// persist a value into a hand-authored block: falling back reformats it (30 changed
/// lines on a hand-authored corpus, BL-34), and leaving it alone silently drops the
/// write — which for a committed high-water mark is the very regression it exists to
/// prevent.
///
/// Inserting above the closing `---`, rather than adjacent to a sibling key, is
/// deliberate. The natural anchor would be the ledger's `entry_prefix` line, but that
/// key's value may be a BLOCK SEQUENCE — `entry_prefix:` followed by indented `- F`
/// items — and a line spliced directly after it would land inside the sequence and
/// change its meaning.
///
/// Integers need no quoting decision: YAML's core schema resolves a bare integer to a
/// number. So this bypasses [`scalar_can_be_bare`], whose round-trip check would quote
/// `33` on the correct-but-unhelpful grounds that it is not a string.
///
/// Returns `None` only when there is no frontmatter block to write into.
pub fn upsert_int_line(doc: &str, key: &str, value: u64) -> Option<String> {
    // Same delimiter scan `parse` and `replace_scalar_line` perform, so all three
    // agree on where the frontmatter ends.
    let (after_open, _) = frontmatter_open(doc)?;

    let rendered = format!("{key}: {value}");
    let prefix = format!("{key}:");
    let rest = &doc[after_open..];
    let mut idx = 0usize;
    for line in rest.split_inclusive('\n') {
        let trimmed = line.trim_end_matches(['\r', '\n']);
        if trimmed == "---" {
            // Closing delimiter with no top-level `<key>:` above it — insert here,
            // borrowing this line's own ending so a CRLF file stays CRLF.
            let start = after_open + idx;
            let eol = if line.ends_with("\r\n") { "\r\n" } else { "\n" };
            let mut out = String::with_capacity(doc.len() + rendered.len() + eol.len());
            out.push_str(&doc[..start]);
            out.push_str(&rendered);
            out.push_str(eol);
            out.push_str(&doc[start..]);
            return Some(out);
        }
        // `trimmed`, not `line`, and no trim_start: an indented `<key>:` belongs to a
        // nested mapping or a sequence item, not to the artifact.
        if trimmed.starts_with(&prefix) {
            let start = after_open + idx;
            let end = start + trimmed.len();
            let mut out = String::with_capacity(doc.len() + rendered.len());
            out.push_str(&doc[..start]);
            out.push_str(&rendered);
            out.push_str(&doc[end..]);
            return Some(out);
        }
        idx += line.len();
    }
    None
}

/// The text after the colon of a top-level `key:` line, when `line` is that key spelled bare, in
/// double or single quotes, with spaces allowed before the colon. `None` for another key, such as
/// `key_extra:`.
fn key_value<'a>(line: &'a str, key: &str) -> Option<&'a str> {
    let rest = line.strip_prefix(key).or_else(|| {
        ['"', '\'']
            .iter()
            .find_map(|q| line.strip_prefix(*q)?.strip_prefix(key)?.strip_prefix(*q))
    })?;
    rest.trim_start_matches(' ').strip_prefix(':')
}

/// Set the top-level list `<key>:` to `items` as a block sequence, touching no other line of
/// the document. Replaces the key's block in place, inserts it above the closing delimiter when
/// the key is absent, and removes it when `items` is empty. Items are written as given, bare. The
/// result is parsed again, and the splice is kept only when YAML reads it as exactly `items`: an
/// item YAML would not read as one string, or a blank line or comment inside the old list, makes
/// this return `None`. A comment, a quote or a key order elsewhere in the block
/// survives, which the normalizing writer does not guarantee.
///
/// The key's block is its own line plus the lines after it that begin with `-`, a space or a
/// tab. Returns `None` when there is no frontmatter, or the old value is a flow list over several
/// lines or another shape this splice cannot bound; the caller then falls back.
pub fn splice_list_key(doc: &str, key: &str, items: &[String]) -> Option<String> {
    splice_key_block(
        doc,
        key,
        // The old value is empty (a block sequence follows) or a flow list on one line.
        |old| old.is_empty() || (old.starts_with('[') && old.ends_with(']')),
        |eol, _| {
            let mut block = String::new();
            if !items.is_empty() {
                block.push_str(&format!("{key}:{eol}"));
                for item in items {
                    block.push_str(&format!("- {item}{eol}"));
                }
            }
            block
        },
        |got| {
            if items.is_empty() {
                got.is_none()
            } else {
                got.and_then(|v| v.as_array()).is_some_and(|a| {
                    a.len() == items.len()
                        && a.iter().zip(items).all(|(v, i)| v.as_str() == Some(i))
                })
            }
        },
    )
}

/// Replace the block of the top-level key `key` with the text `render` gives, insert it above the
/// closing delimiter when the key is absent, and touch no other byte of the document. The core of
/// [`splice_list_key`].
///
/// - `bounds_old_inline` says whether this splice can bound the old block, given the text after the
///   colon on the key's own line (trimmed). When it says no, the result is `None`.
/// - `render` gets the line ending of the opening delimiter and the old text after the colon on the
///   key's line (trimmed; empty when the key is absent or a block follows). It returns the new
///   block, whole lines, or an empty string to remove the key.
/// - `reads_back` gets what YAML reads under `key` in the result. The splice is kept only when it
///   says yes, so a blank line or a comment inside the old block, or a value YAML would read
///   otherwise, makes the result `None`.
fn splice_key_block(
    doc: &str,
    key: &str,
    bounds_old_inline: impl Fn(&str) -> bool,
    render: impl FnOnce(&str, &str) -> String,
    reads_back: impl FnOnce(Option<&serde_json::Value>) -> bool,
) -> Option<String> {
    let (after_open, open_eol) = frontmatter_open(doc)?;
    let lines: Vec<&str> = doc[after_open..].split_inclusive('\n').collect();
    let mut offset = after_open;
    let mut found: Option<(usize, usize)> = None; // byte range of the key's block
    let mut closing: Option<(usize, &str)> = None; // byte start and line ending of `---`
    let mut old_inline = ""; // the text after the colon on the key's own line
    let mut i = 0;
    while i < lines.len() {
        let trimmed = lines[i].trim_end_matches(['\r', '\n']);
        if trimmed == "---" {
            closing = Some((offset, open_eol));
            break;
        }
        if let Some(value) = found.is_none().then(|| key_value(trimmed, key)).flatten() {
            let value = value.trim();
            if !bounds_old_inline(value) {
                return None;
            }
            old_inline = value;
            let start = offset;
            let mut end = offset + lines[i].len();
            let mut j = i + 1;
            while j < lines.len() {
                let next = lines[j].trim_end_matches(['\r', '\n']);
                if next == "---" || !(next.starts_with('-') || next.starts_with([' ', '\t'])) {
                    break;
                }
                end += lines[j].len();
                j += 1;
            }
            found = Some((start, end));
            offset = end;
            i = j;
            continue;
        }
        offset += lines[i].len();
        i += 1;
    }
    let (closing_at, eol) = closing?;
    let block = render(eol, old_inline);
    let (start, end) = found.unwrap_or((closing_at, closing_at));
    let mut out = String::with_capacity(doc.len() + block.len());
    out.push_str(&doc[..start]);
    out.push_str(&block);
    out.push_str(&doc[end..]);
    // Trust the splice only when YAML reads the result as what was written under `key` (a blank
    // line or a comment inside the old block, or a value YAML would not read as written, make it
    // read otherwise) and the frontmatter still parses. Else decline: the caller falls back.
    let (Some(fm), _) = parse(&out).ok()? else {
        return None;
    };
    reads_back(fm.extra.get(key)).then_some(out)
}

/// `value` as a one-line flow list `[a, b]` when it is a list whose every item is a plain word a
/// flow list can carry bare (no comma, bracket or brace, and [`scalar_can_be_bare`]); else `None`.
fn flow_list(value: &serde_json::Value) -> Option<String> {
    let items = value.as_array()?;
    let words: Option<Vec<&str>> = items
        .iter()
        .map(|v| {
            v.as_str()
                .filter(|s| scalar_can_be_bare(s) && !s.contains([',', '[', ']', '{', '}']))
        })
        .collect();
    Some(format!("[{}]", words?.join(", ")))
}

/// Set the top-level key `key` to `value`, a list or a map (`null` removes the key), touching no
/// other line of the document. The block is rendered by `serde_yml` as block style (a list of plain
/// words stays a one-line flow list when the old value was one), replaces the
/// key's old block in place, and is inserted above the closing delimiter when the key is absent.
/// Comments inside the replaced block go with it; comments, quotes and key order elsewhere survive,
/// which the normalizing writer does not guarantee.
///
/// `None` (the caller falls back to [`rewrite_frontmatter_normalizing`]) when there is no
/// frontmatter, when `value` is a scalar (that is [`replace_scalar_line`]), when the old value is a
/// scalar or a flow collection over several lines, or when YAML does not read the result as exactly
/// `value` under `key`.
pub fn splice_value_key(doc: &str, key: &str, value: &serde_json::Value) -> Option<String> {
    if !(value.is_array() || value.is_object() || value.is_null()) {
        return None;
    }
    splice_key_block(
        doc,
        key,
        // The old value is empty (a block follows) or a flow collection on one line.
        |old| {
            old.is_empty()
                || (old.starts_with('[') && old.ends_with(']'))
                || (old.starts_with('{') && old.ends_with('}'))
        },
        |eol, old_inline| {
            if value.is_null() {
                return String::new();
            }
            // A flow list of plain words stays one: putting the old value back then restores the
            // author's bytes, and a hand-written readme keeps its style.
            if let Some(flow) = old_inline
                .starts_with('[')
                .then(|| flow_list(value))
                .flatten()
            {
                return format!("{key}: {flow}{eol}");
            }
            let mut pair = serde_json::Map::new();
            pair.insert(key.to_string(), value.clone());
            let yaml = serde_yml::to_string(&serde_json::Value::Object(pair)).unwrap_or_default();
            if eol == "\n" {
                yaml
            } else {
                yaml.replace('\n', eol)
            }
        },
        |got| {
            if value.is_null() {
                got.is_none()
            } else {
                got == Some(value)
            }
        },
    )
}

/// Swap the document's body, leaving the frontmatter block byte-identical.
///
/// The twin of [`replace_scalar_line`] for the other half of the file. A body
/// overwrite has no business re-emitting the frontmatter, but
/// `write(&fm, new_body)` does exactly that — measured on a hostile fixture, a
/// `patch={body}` call reformatted six frontmatter lines it was never asked to
/// touch, including expanding `created: {YYYY-MM-DD}` into a nested null. BL-36.
///
/// `new_body` is written verbatim after the closing delimiter's line ending, so
/// the caller owns the leading blank line exactly as it does with [`write`].
/// Returns `None` when the document has no frontmatter block to preserve — there
/// is nothing to protect, and [`write`] is then the right call.
pub fn replace_body(doc: &str, new_body: &str) -> Option<String> {
    let bounds = scan_frontmatter(doc).ok()??;
    // Past the closing delimiter's own line ending: everything before this
    // point is the author's frontmatter, byte for byte.
    let mut out = String::with_capacity(bounds.body_start + new_body.len());
    out.push_str(&doc[..bounds.body_start]);
    out.push_str(new_body);
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_standard_frontmatter() {
        let doc = "---\nkind: spec\nstatus: active\ntitle: Example\n---\n\nBody here\n";
        let (fm, body) = parse(doc).unwrap();
        let fm = fm.expect("frontmatter present");
        assert_eq!(fm.kind.as_deref(), Some("spec"));
        assert_eq!(fm.status.as_deref(), Some("active"));
        assert_eq!(fm.title.as_deref(), Some("Example"));
        assert_eq!(body, "\nBody here\n");
    }

    #[test]
    fn returns_none_for_no_frontmatter() {
        let doc = "# just a heading\n\nbody\n";
        let (fm, body) = parse(doc).unwrap();
        assert!(fm.is_none());
        assert_eq!(body, doc);
    }

    #[test]
    fn handles_trailing_crlf() {
        let doc = "---\r\nkind: plan\r\n---\r\n\r\nbody\r\n";
        let (fm, _) = parse(doc).unwrap();
        assert_eq!(fm.unwrap().kind.as_deref(), Some("plan"));
    }

    #[test]
    fn rejects_missing_closing_delimiter() {
        let doc = "---\nkind: spec\n\nbody without close\n";
        let err = parse(doc).unwrap_err();
        assert!(err.to_string().to_lowercase().contains("closing"));
    }

    #[test]
    fn rejects_malformed_yaml() {
        let doc = "---\nkind: [unclosed\n---\nbody\n";
        assert!(parse(doc).is_err());
    }

    #[test]
    fn typed_parse_and_flat_edit_agree_on_every_framing_case() {
        let cases = [
            "# no frontmatter\nbody\n",
            "---\nkind: spec\nstatus: open\n---\n\nbody\n",
            "---\r\nkind: spec\r\nstatus: open\r\n---\r\n\r\nbody\r\n",
            "---\nkind: spec\n---",
            "---\n\n---\nbody\n",
            "---   \nkind: spec\n---\nbody\n",
            "---\nkind: spec\nno closing delimiter\n",
        ];
        for doc in cases {
            let typed = parse(doc);
            let flat = flat_edit::extract_frontmatter(doc);
            match (&typed, &flat) {
                (Ok((Some(_), typed_body)), Ok(Some(raw))) => {
                    assert_eq!(
                        &doc[raw.body_start..],
                        *typed_body,
                        "body mismatch: {doc:?}"
                    );
                }
                (Ok((None, typed_body)), Ok(None)) => {
                    assert_eq!(*typed_body, doc, "no-fm body mismatch: {doc:?}");
                }
                (Err(_), Err(_)) => {}
                other => panic!("framing diverged on {doc:?}: {other:?}"),
            }
        }
    }

    #[test]
    fn flat_edit_splice_back_preserves_crlf_and_eof_without_newline() {
        let crlf = "---\r\nstatus: open\r\n---\r\nbody\r\n";
        let raw = flat_edit::extract_frontmatter(crlf).unwrap().unwrap();
        let out = flat_edit::splice_back(crlf, &["status: fixed".to_string()], &raw);
        assert_eq!(out, "---\r\nstatus: fixed\r\n---\r\nbody\r\n");

        let eof_no_nl = "---\nstatus: open\n---";
        let raw = flat_edit::extract_frontmatter(eof_no_nl).unwrap().unwrap();
        let out = flat_edit::splice_back(eof_no_nl, &["status: fixed".to_string()], &raw);
        assert_eq!(out, "---\nstatus: fixed\n---");
    }

    /// docs/issues/2026-10-17-no-test-validates-the-frontmatter-of-docs-issues-files-a-glued-key-line-and-two-broken-archive-files-went-unnoticed.md
    ///
    /// The catalog does not read `docs/issues/*.md` with the line grammar of
    /// `tests/issue_frontmatter.rs`: it reads them with [`parse`], which deserialises the block
    /// into the typed [`Frontmatter`], and the derived index's builder takes
    /// `parse(..).unwrap_or((None, ""))`, so a block this rejects makes the file INVISIBLE to
    /// `doc(find)`. The line grammar is a dependency-free subset check for the lean lane and
    /// accepts shapes this refuses (see
    /// `the_catalog_reader_refuses_shapes_the_line_grammar_accepts`), so the real reader runs
    /// over the same tracked population here, archive included, and every file must parse with
    /// both `kind` and `status` present.
    #[test]
    fn every_tracked_issue_file_parses_with_the_catalog_reader() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let out = std::process::Command::new("git")
            .current_dir(root)
            .args(["ls-files", "-z", "--", "docs/issues"])
            .output()
            .expect("git ls-files must run");
        assert!(
            out.status.success(),
            "git ls-files failed: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        let paths: std::collections::BTreeSet<String> = String::from_utf8(out.stdout)
            .expect("tracked paths are UTF-8")
            .split('\0')
            .filter(|p| p.ends_with(".md"))
            .map(str::to_string)
            .collect();
        // Floor, not a total: measured 2026-10-18, 1189 tracked files. An empty or truncated
        // walk must not pass by checking nothing.
        assert!(
            paths.len() >= 1000,
            "the walk found only {} tracked issue files; it is not reading the population",
            paths.len()
        );
        let failures = catalog_reader_failures(root, &paths);
        assert!(
            failures.is_empty(),
            "the catalog reader refuses or half-reads {} of {} tracked issue files, which then \
             drop out of `doc(find)`. Repair the YAML in place; do not loosen the check:\n{}",
            failures.len(),
            paths.len(),
            failures.join("\n")
        );
    }

    /// Every file of `paths` (repo-relative, under `root`) the catalog reader refuses or half-reads,
    /// each prefixed with its path. Its own function so the walk can be tested on files it is handed.
    fn catalog_reader_failures(
        root: &std::path::Path,
        paths: &std::collections::BTreeSet<String>,
    ) -> Vec<String> {
        let mut failures = Vec::new();
        for p in paths {
            let content = std::fs::read_to_string(root.join(p))
                .unwrap_or_else(|e| panic!("tracked file {p} is unreadable: {e}"));
            match parse(&content) {
                Ok((Some(fm), _)) if fm.kind.is_some() && fm.status.is_some() => {}
                Ok((Some(fm), _)) => failures.push(format!(
                    "{p}: parsed, but kind={:?} status={:?}",
                    fm.kind, fm.status
                )),
                Ok((None, _)) => failures.push(format!("{p}: no frontmatter block")),
                Err(e) => failures.push(format!("{p}: {e}")),
            }
        }
        failures
    }

    /// The walk above, on files it is handed: the real tree is clean, so a walk that stopped
    /// reporting (or stopped requiring `kind` and `status`) would stay green there.
    #[test]
    fn the_reader_walk_names_each_file_the_reader_refuses_or_half_reads() {
        let tmp = tempfile::tempdir().unwrap();
        let write = |name: &str, doc: &str| {
            std::fs::write(tmp.path().join(name), doc).unwrap();
            name.to_string()
        };
        let good = write("good.md", "---\nkind: bug\nstatus: open\n---\n\nbody\n");
        let refused = write(
            "refused.md",
            "---\nkind: bug\nstatus: open\ntags: cluster/x\n---\n\nb\n",
        );
        let no_status = write("no-status.md", "---\nkind: bug\nstatus: null\n---\n\nb\n");
        let no_kind = write("no-kind.md", "---\nstatus: open\n---\n\nb\n");
        let no_block = write("no-block.md", "# just a heading\n");

        let only_good: std::collections::BTreeSet<String> = [good.clone()].into();
        assert!(catalog_reader_failures(tmp.path(), &only_good).is_empty());

        for (name, want) in [
            (&refused, "invalid type"),
            (&no_status, "status=None"),
            (&no_kind, "kind=None"),
            (&no_block, "no frontmatter block"),
        ] {
            let paths: std::collections::BTreeSet<String> = [good.clone(), name.clone()].into();
            let failures = catalog_reader_failures(tmp.path(), &paths);
            assert_eq!(failures.len(), 1, "{name}: {failures:#?}");
            assert!(
                failures[0].starts_with(&format!("{name}: ")) && failures[0].contains(want),
                "{name} must be named with `{want}`: {failures:#?}"
            );
        }
    }

    /// What the line grammar in `tests/issue_frontmatter.rs` lets through and the real reader
    /// does not, so the gap is recorded by a test and not only by prose. Measured 2026-10-18;
    /// PyYAML agrees with the reader on every `Err` row except the first four (`tags: x`,
    /// `owners: x`, `kind: [bug]` and a mapping as a `tags` item are valid YAML of the wrong
    /// TYPE, which only the typed struct refuses). The two `Ok` rows are the quiet ones: `status: null` parses to
    /// `status: None`, which the walk above catches through its `status.is_some()`, and a
    /// `!tag` is dropped silently, which nothing catches.
    #[test]
    fn the_catalog_reader_refuses_shapes_the_line_grammar_accepts() {
        let wrap = |block: &str| format!("---\n{block}---\n\nbody\n");
        for (what, block) in [
            (
                "a scalar where `tags` is a list",
                "kind: bug\nstatus: open\ntags: cluster/x\n",
            ),
            (
                "a scalar where `owners` is a list",
                "kind: bug\nstatus: open\nowners: marius\n",
            ),
            (
                "a list where `kind` is a string",
                "kind: [bug]\nstatus: open\n",
            ),
            (
                "a mapping as a `tags` item",
                "kind: bug\nstatus: open\ntags:\n- a: b\n",
            ),
            (
                "a flow sequence as a title",
                "kind: bug\nstatus: open\ntitle: [WIP] thing\n",
            ),
            (
                "a tab-indented list item",
                "kind: bug\nstatus: open\ntags:\n\t- x\n",
            ),
        ] {
            assert!(
                parse(&wrap(block)).is_err(),
                "the reader must refuse {what}"
            );
        }
        let (fm, _) = parse(&wrap("kind: bug\nstatus: null\n")).unwrap();
        assert_eq!(
            fm.unwrap().status,
            None,
            "`status: null` parses, to no status at all"
        );
        let (fm, _) = parse(&wrap("kind: bug\nstatus: open\ntitle: !important thing\n")).unwrap();
        assert_eq!(
            fm.unwrap().title.as_deref(),
            Some("thing"),
            "a `!tag` is read as its bare value, silently"
        );
        // Control: the same wrapper, a clean block, is read whole.
        let (fm, _) = parse(&wrap(
            "kind: bug\nstatus: open\ntitle: a fine title\ntags:\n- cluster/x\nowners:\n- marius\n",
        ))
        .unwrap();
        let fm = fm.unwrap();
        assert_eq!(fm.tags, vec!["cluster/x".to_string()]);
        assert_eq!(fm.owners, vec!["marius".to_string()]);
        // The block `tests/issue_frontmatter.rs` uses for "comments, blank lines and indented
        // lines are skipped, not judged": valid YAML, and read whole by the real reader.
        let (fm, _) = parse(&wrap(
            "kind: bug\nstatus: open\n# a comment\n\nrelated2:\n  - nested: item\nsummary: first line\n  and a continuation\n",
        ))
        .unwrap();
        assert_eq!(
            fm.unwrap().extra["summary"],
            serde_json::json!("first line and a continuation")
        );
    }

    #[test]
    fn round_trip_preserves_body() {
        let fm = Frontmatter {
            kind: Some("spec".into()),
            status: Some("active".into()),
            title: Some("X".into()),
            ..Default::default()
        };
        let body = "\nBody text\n";
        let doc = write(&fm, body);
        let (parsed, parsed_body) = parse(&doc).unwrap();
        assert_eq!(parsed.unwrap(), fm);
        assert_eq!(parsed_body, body);
    }

    #[test]
    fn captures_unknown_fields_into_extra() {
        // Custom keys must be captured (not dropped) so updates can't silently
        // wipe them; first-class fields still deserialize normally.
        let doc = "---\nkind: spec\norigin_session_id: abc123\nbranch: feature/x\n---\nbody\n";
        let (fm, _) = parse(doc).unwrap();
        let fm = fm.unwrap();
        assert_eq!(fm.kind.as_deref(), Some("spec"));
        assert_eq!(
            fm.extra.get("origin_session_id"),
            Some(&serde_json::json!("abc123"))
        );
        assert_eq!(
            fm.extra.get("branch"),
            Some(&serde_json::json!("feature/x"))
        );
    }

    #[test]
    fn round_trip_preserves_extra() {
        let mut extra = std::collections::BTreeMap::new();
        extra.insert("origin_session_id".to_string(), serde_json::json!("abc123"));
        extra.insert("branch".to_string(), serde_json::json!("feature/x"));
        let fm = Frontmatter {
            kind: Some("tracker".into()),
            extra,
            ..Default::default()
        };
        let doc = write(&fm, "\nbody\n");
        let (parsed, _) = parse(&doc).unwrap();
        let parsed = parsed.unwrap();
        assert_eq!(
            parsed.extra.get("origin_session_id"),
            fm.extra.get("origin_session_id")
        );
        assert_eq!(parsed.extra.get("branch"), fm.extra.get("branch"));
        // And the first-class fields survive alongside the flattened map.
        assert_eq!(parsed.kind.as_deref(), Some("tracker"));
    }

    #[test]
    fn a_reserved_key_in_extra_is_not_emitted_twice() {
        // The defect: `extra` carrying a key the struct already models emitted that key
        // a SECOND time into the same mapping. A duplicate key makes the whole block
        // unparseable, so the artifact lost kind, status, title, owners and tags
        // together and silently left its own ledger — one live casualty
        // (`docs/issues/archive/2026-08-08-edit-file-out-of-project-ack-handle-unresolvable.md`),
        // invisible for a working day because the file reads fine to a human.
        let mut extra = std::collections::BTreeMap::new();
        extra.insert("kind".to_string(), serde_json::json!("bug"));
        extra.insert("severity".to_string(), serde_json::json!("low"));
        let fm = Frontmatter {
            kind: Some("bug".into()),
            status: Some("open".into()),
            extra,
            ..Default::default()
        };

        let doc = write(&fm, "\nbody\n");
        assert_eq!(
            doc.matches("kind:").count(),
            1,
            "`kind:` emitted more than once:\n{doc}"
        );

        // The assertion that actually matters. The count above only says the symptom is
        // gone; this says the document still means something. A duplicate key is not a
        // cosmetic blemish — it costs every field in the block at once.
        let (parsed, body) = parse(&doc).expect("emitted frontmatter must re-parse");
        let parsed = parsed.expect("frontmatter present");
        assert_eq!(parsed.kind.as_deref(), Some("bug"));
        assert_eq!(parsed.status.as_deref(), Some("open"));
        assert_eq!(
            parsed.extra.get("severity"),
            Some(&serde_json::json!("low")),
            "a non-reserved extra key must still survive the round trip"
        );
        assert!(
            !parsed.extra.contains_key("kind"),
            "parse routes a modelled key to its typed field, never to `extra`"
        );
        assert_eq!(body, "\nbody\n");
    }

    #[test]
    fn reserved_keys_in_extra_reports_every_clash_and_nothing_else() {
        let mut extra = std::collections::BTreeMap::new();
        extra.insert("severity".to_string(), serde_json::json!("low"));
        assert!(
            reserved_keys_in_extra(&extra).is_empty(),
            "a custom key is what `extra` is for"
        );

        extra.insert("kind".to_string(), serde_json::json!("bug"));
        extra.insert("owners".to_string(), serde_json::json!(["marius"]));
        assert_eq!(reserved_keys_in_extra(&extra), vec!["kind", "owners"]);
    }

    #[test]
    fn extra_scalar_date_is_emitted_bare_not_quoted() {
        // BUG (docs/issues/archive/2026-07-17-artifact-extra-quotes-frontmatter-scalars.md):
        // serde_yml quoted date-like extra scalars ('2026-07-17'), breaking raw-text
        // regex consumers (the SessionStart next-sweep-due nudge tests
        // /^\d{4}-\d{2}-\d{2}$/). Date-like and plain strings must serialize BARE;
        // genuinely type-ambiguous strings (number/bool-like) stay quoted so their
        // string type still round-trips.
        let mut extra = std::collections::BTreeMap::new();
        extra.insert(
            "next-sweep-due".to_string(),
            serde_json::json!("2026-07-17"),
        );
        extra.insert("sweep-interval-days".to_string(), serde_json::json!(30));
        extra.insert("origin_session_id".to_string(), serde_json::json!("abc123"));
        extra.insert("numish".to_string(), serde_json::json!("30")); // string, looks numeric
        extra.insert("boolish".to_string(), serde_json::json!("true")); // string, looks bool
        let fm = Frontmatter {
            kind: Some("tracker".into()),
            extra,
            ..Default::default()
        };
        let doc = write(&fm, "\nbody\n");

        // Date-like + plain strings emit bare (the fix):
        assert!(
            doc.contains("next-sweep-due: 2026-07-17\n"),
            "date-like extra scalar must be bare, not quoted: {doc}"
        );
        assert!(
            doc.contains("origin_session_id: abc123\n"),
            "plain string extra scalar must be bare: {doc}"
        );
        // A real number is unchanged (still a bare number):
        assert!(
            doc.contains("sweep-interval-days: 30\n"),
            "numeric value must stay a bare number: {doc}"
        );
        // Type-ambiguous STRINGS stay quoted so they never round-trip as number/bool:
        assert!(
            doc.contains("numish: '30'") || doc.contains("numish: \"30\""),
            "numeric-looking string must stay quoted: {doc}"
        );
        assert!(
            doc.contains("boolish: 'true'") || doc.contains("boolish: \"true\""),
            "bool-looking string must stay quoted: {doc}"
        );

        // Idempotent round-trip: parse back yields the identical Frontmatter —
        // every extra value keeps its original type.
        let (parsed, _) = parse(&doc).unwrap();
        assert_eq!(
            parsed.unwrap(),
            fm,
            "round-trip must preserve every extra value's type"
        );
    }

    #[test]
    fn rewrite_frontmatter_normalizing_preserves_untouched_fields() {
        let doc = "---\nkind: spec\nstatus: draft\ntitle: Original\n---\n\nbody\n";
        let updated = rewrite_frontmatter_normalizing(doc, |fm| {
            fm.status = Some("active".into());
        })
        .unwrap();
        assert!(updated.contains("status: active"));
        assert!(updated.contains("title: Original"));
        assert!(updated.ends_with("\nbody\n"));
    }

    #[test]
    fn rewrite_frontmatter_normalizing_inserts_frontmatter_if_absent() {
        let doc = "# Heading\n\nbody\n";
        let updated = rewrite_frontmatter_normalizing(doc, |fm| {
            fm.kind = Some("doc".into());
        })
        .unwrap();
        assert!(updated.starts_with("---\n"));
        assert!(updated.contains("kind: doc"));
        assert!(updated.ends_with("# Heading\n\nbody\n"));
    }

    #[test]
    fn write_omits_unset_optional_fields_instead_of_emitting_null() {
        // Regression: `#[serde(default)]` governs deserialization only, so an
        // unset Option round-tripped back out as an explicit `null`, churning
        // the frontmatter of every file an update touched.
        // See docs/issues/archive/2026-07-13-artifact-update-frontmatter-null-churn.md.
        let fm = Frontmatter {
            kind: Some("bug".into()),
            status: Some("open".into()),
            ..Default::default()
        };
        let doc = write(&fm, "\nbody\n");
        for absent in ["id", "title", "topic", "time_scope"] {
            assert!(
                !doc.contains(&format!("{absent}: null")),
                "unset `{absent}` must be omitted, not emitted as null; got:\n{doc}"
            );
        }
        assert!(doc.contains("kind: bug"));
        assert!(doc.contains("status: open"));
    }

    #[test]
    fn rewrite_frontmatter_normalizing_does_not_introduce_null_keys() {
        // A real bug file's shape: no id/title/topic/time_scope keys at all.
        // Flipping `status` must not conjure those keys into existence.
        let doc = "---\nstatus: open\nseverity: medium\nkind: bug\n---\n\nbody\n";
        let updated = rewrite_frontmatter_normalizing(doc, |fm| {
            fm.status = Some("fixed".into());
        })
        .unwrap();
        assert!(updated.contains("status: fixed"));
        assert!(
            !updated.contains("null"),
            "update must not introduce explicit nulls; got:\n{updated}"
        );
    }

    #[test]
    fn rewrite_frontmatter_normalizing_is_idempotent_after_first_pass() {
        // Re-serializing through serde cannot preserve the source's key order or
        // inline-vs-block scalar style, so the FIRST update of a hand-written file
        // still normalizes its shape. What must hold is that the normalization is
        // one-time: updating an already-normalized file changes nothing but the
        // field being set. Otherwise every update would re-churn the same file.
        let doc = "---\nstatus: open\nseverity: medium\nkind: bug\ntags: [a, b]\n---\n\nbody\n";
        let once =
            rewrite_frontmatter_normalizing(doc, |fm| fm.status = Some("investigating".into()))
                .unwrap();
        let twice =
            rewrite_frontmatter_normalizing(&once, |fm| fm.status = Some("investigating".into()))
                .unwrap();
        assert_eq!(
            once, twice,
            "a second identical update must be a no-op; churn is not allowed to recur"
        );
    }

    /// BL-34 / `docs/issues/archive/2026-08-16-frontmatter-id-repair-reserializes-the-whole-block.md`.
    ///
    /// The fixture is deliberately hostile to normalization — a flow sequence, a
    /// double-quoted title, a `{Placeholder}` (valid YAML for a flow *mapping*),
    /// and two null/empty keys. Every one of those is something
    /// `rewrite_frontmatter_normalizing` rewrites, and the reason this needs a
    /// different primitive.
    ///
    /// The assertion is byte equality against the document with only that one line
    /// substituted. Asserting merely that the id changed is what let the
    /// re-serialization through in the first place.
    #[test]
    fn replace_scalar_line_touches_only_the_targeted_line() {
        let doc = concat!(
            "---\n",
            "kind: adr\n",
            "title: \"Unified Error Dialog System\"\n",
            "id: aaaaaaaaaaaaaaaa\n",
            "tags: [solver, iel, prod]\n",
            "created: {YYYY-MM-DD}\n",
            "topic: null\n",
            "owners: []\n",
            "---\n",
            "\n# Body\n\nSome prose with an id: like token.\n",
        );

        let out = replace_scalar_line(doc, "id", "bbbbbbbbbbbbbbbb")
            .expect("a top-level id: line exists");

        assert_eq!(
            out,
            doc.replace("id: aaaaaaaaaaaaaaaa", "id: bbbbbbbbbbbbbbbb"),
            "only the id line may change — the flow sequence, the double-quoted title, \
             the {{YYYY-MM-DD}} placeholder, the null keys and the body must all survive \
             verbatim"
        );
    }

    /// The one thing a line splice must not lose relative to `write`: an id YAML
    /// would resolve to a non-string still has to come back quoted.
    #[test]
    fn replace_scalar_line_quotes_a_value_yaml_would_misread() {
        let out = replace_scalar_line("---\nid: abc\nkind: bug\n---\n", "id", "1234567890123456")
            .expect("an id line exists");
        assert_eq!(
            out, "---\nid: '1234567890123456'\nkind: bug\n---\n",
            "an all-digit id must be quoted or YAML reads it back as a number"
        );
    }

    #[test]
    fn replace_scalar_line_declines_when_there_is_nothing_to_replace() {
        for (label, doc) in [
            (
                "no frontmatter at all",
                "# Just a doc\nid: aaaaaaaaaaaaaaaa\n",
            ),
            (
                "frontmatter without an id",
                "---\nkind: tracker\n---\n# x\n",
            ),
            (
                "indented id is a nested key, not the artifact's",
                "---\nmeta:\n  id: aaaaaaaaaaaaaaaa\n---\n",
            ),
            (
                "id after the closing delimiter is body text",
                "---\nkind: bug\n---\nid: aaaaaaaaaaaaaaaa\n",
            ),
        ] {
            assert!(
                replace_scalar_line(doc, "id", "bbbbbbbbbbbbbbbb").is_none(),
                "{label}: must decline rather than rewrite"
            );
        }
    }

    /// CRLF documents exist in this corpus (`handles_trailing_crlf` above), and a
    /// splice that assumed `\n` would eat the `\r` and corrupt every following line.
    #[test]
    fn replace_scalar_line_preserves_crlf_line_endings() {
        let out = replace_scalar_line(
            "---\r\nid: abc\r\nkind: bug\r\n---\r\n",
            "id",
            "ffffffffffffffff",
        )
        .expect("an id line exists");
        assert_eq!(out, "---\r\nid: ffffffffffffffff\r\nkind: bug\r\n---\r\n");
    }

    /// Generalizing from `id` to any key opened a hazard the ancestor could not
    /// reach: ids are hex, but a title or topic can carry an apostrophe. Emitted
    /// raw inside single quotes it closes the quote early and corrupts every
    /// following line of the block — a one-field write costing the whole document.
    #[test]
    fn replace_scalar_line_escapes_an_apostrophe_in_the_value() {
        let out = replace_scalar_line(
            "---\nid: abc\ntitle: old\n---\n# b\n",
            "title",
            "It's a #hash: colon",
        )
        .expect("a title line exists");

        let (fm, _) = parse(&out).expect("the block must still parse after the splice");
        assert_eq!(
            fm.expect("frontmatter").title.as_deref(),
            Some("It's a #hash: colon"),
            "the value must round-trip through YAML exactly; emitted: {out:?}"
        );
    }

    #[test]
    fn replace_scalar_line_declines_a_value_that_cannot_be_one_line() {
        assert!(
            replace_scalar_line("---\nid: abc\ntitle: old\n---\n", "title", "two\nlines").is_none(),
            "a newline cannot live on a spliced single line — decline so the caller re-serializes"
        );
    }

    #[test]
    fn upsert_int_line_splices_an_existing_key_in_place() {
        let doc = "---\nkind: tracker\nentry_prefix: HY\nentry_high_water_HY: 10\n---\n\n# Body\n";
        let out = upsert_int_line(doc, "entry_high_water_HY", 11).unwrap();
        assert_eq!(
            out,
            "---\nkind: tracker\nentry_prefix: HY\nentry_high_water_HY: 11\n---\n\n# Body\n"
        );
    }

    #[test]
    fn upsert_int_line_inserts_above_the_closing_delimiter_when_the_key_is_absent() {
        let doc = "---\nkind: tracker\nentry_prefix: HY\n---\n\n# Body\n";
        let out = upsert_int_line(doc, "entry_high_water_HY", 1).unwrap();
        assert_eq!(
            out,
            "---\nkind: tracker\nentry_prefix: HY\nentry_high_water_HY: 1\n---\n\n# Body\n"
        );
    }

    /// The reason this exists instead of reusing `replace_scalar_line`: that path
    /// runs the value through `scalar_can_be_bare`, whose round-trip check quotes
    /// `11` because `"11"` does not parse back as the STRING `"11"`. A quoted
    /// integer reads back as a string, and the allocator compares numbers.
    #[test]
    fn upsert_int_line_renders_the_value_bare_not_quoted() {
        let doc = "---\nkind: tracker\n---\n";
        let out = upsert_int_line(doc, "entry_high_water_R", 41).unwrap();
        assert!(
            out.contains("entry_high_water_R: 41"),
            "expected a bare integer, got: {out}"
        );
        assert!(!out.contains('\''), "must not quote an integer: {out}");
    }

    /// The insert must not land inside a block sequence. `entry_prefix` is the
    /// natural anchor for this key and is exactly the one that can be a sequence —
    /// a session log owns both F-N and W-N — so anchoring on the closing delimiter
    /// is what keeps the write valid YAML.
    #[test]
    fn upsert_int_line_does_not_insert_inside_a_block_sequence() {
        let doc = "---\nkind: tracker\nentry_prefix:\n  - F\n  - W\n---\n\n# Log\n";
        let out = upsert_int_line(doc, "entry_high_water_F", 33).unwrap();
        assert_eq!(
            out,
            "---\nkind: tracker\nentry_prefix:\n  - F\n  - W\nentry_high_water_F: 33\n---\n\n# Log\n"
        );
        // And it must still parse, with the sequence intact.
        let (fm, _) = parse(&out).unwrap();
        let fm = fm.unwrap();
        assert_eq!(
            fm.extra.get("entry_prefix"),
            Some(&serde_json::json!(["F", "W"])),
            "the sequence must survive the insert"
        );
        assert_eq!(
            fm.extra.get("entry_high_water_F"),
            Some(&serde_json::json!(33))
        );
    }

    #[test]
    fn upsert_int_line_preserves_crlf_line_endings_on_insert() {
        let doc = "---\r\nkind: tracker\r\n---\r\n\r\n# Body\r\n";
        let out = upsert_int_line(doc, "entry_high_water_HY", 7).unwrap();
        assert_eq!(
            out,
            "---\r\nkind: tracker\r\nentry_high_water_HY: 7\r\n---\r\n\r\n# Body\r\n"
        );
    }

    /// The assertion is byte equality: comments, quoting, key order and the body must all
    /// survive a change to the one list this function owns.
    #[test]
    fn splice_list_key_replaces_only_its_own_block() {
        let doc = concat!(
            "---\n",
            "# hand-written note\n",
            "title: \"Quoted: title\"\n",
            "anchors:\n",
            "- old/a.rs#a sha256:1\n",
            "- old/b.rs#b sha256:2\n",
            "status: active   # keep me\n",
            "tags: [x, y]\n",
            "---\n",
            "\n# Body\n\nanchors:\n- not this\n",
        );
        let items = vec!["new/c.rs#c sha256:3".to_string()];
        let out = splice_list_key(doc, "anchors", &items).expect("frontmatter exists");
        assert_eq!(
            out,
            doc.replace(
                "- old/a.rs#a sha256:1\n- old/b.rs#b sha256:2\n",
                "- new/c.rs#c sha256:3\n"
            ),
            "only the anchors items may change"
        );
    }

    #[test]
    fn splice_list_key_inserts_above_the_closing_delimiter_and_removes_when_empty() {
        let doc = "---\ntitle: T   # c\nstatus: active\n---\nbody\n";
        let items = vec!["a.rs#f sha256:1".to_string()];
        let added = splice_list_key(doc, "anchors", &items).unwrap();
        assert_eq!(
            added,
            "---\ntitle: T   # c\nstatus: active\nanchors:\n- a.rs#f sha256:1\n---\nbody\n"
        );
        let removed = splice_list_key(&added, "anchors", &[]).unwrap();
        assert_eq!(
            removed, doc,
            "removing the list restores the original bytes"
        );
        assert_eq!(
            splice_list_key(doc, "anchors", &[]).unwrap(),
            doc,
            "nothing to remove"
        );
    }

    #[test]
    fn splice_list_key_keeps_crlf_and_declines_without_frontmatter() {
        let doc = "---\r\ntitle: T\r\n---\r\nbody\r\n";
        let items = vec!["a.rs#f sha256:1".to_string()];
        assert_eq!(
            splice_list_key(doc, "anchors", &items).unwrap(),
            "---\r\ntitle: T\r\nanchors:\r\n- a.rs#f sha256:1\r\n---\r\nbody\r\n"
        );
        assert_eq!(splice_list_key("no frontmatter\n", "anchors", &items), None);
    }

    #[test]
    fn splice_list_key_replaces_a_one_line_flow_list_and_declines_a_multiline_one() {
        let items = vec!["a.rs#f sha256:1".to_string()];
        let flow = "---\nanchors: [x, y]\ntitle: T\n---\n";
        assert_eq!(
            splice_list_key(flow, "anchors", &items).unwrap(),
            "---\nanchors:\n- a.rs#f sha256:1\ntitle: T\n---\n"
        );
        let multi = "---\nanchors: [x,\n  y]\ntitle: T\n---\n";
        assert_eq!(splice_list_key(multi, "anchors", &items), None);
    }

    #[test]
    fn splice_list_key_takes_its_line_ending_from_the_opening_delimiter() {
        let doc = "---\r\ntitle: T\r\n---";
        let items = vec!["a.rs#f sha256:1".to_string()];
        assert_eq!(
            splice_list_key(doc, "anchors", &items).unwrap(),
            "---\r\ntitle: T\r\nanchors:\r\n- a.rs#f sha256:1\r\n---"
        );
    }

    #[test]
    fn splice_list_key_matches_the_key_in_its_yaml_spellings() {
        let items = vec!["a.rs#f sha256:1".to_string()];
        for key_line in ["anchors :", "\"anchors\":", "'anchors':"] {
            let doc = format!("---\n{key_line}\n- x.rs#g sha256:2\ntitle: T\n---\n");
            assert_eq!(
                splice_list_key(&doc, "anchors", &items).unwrap(),
                "---\nanchors:\n- a.rs#f sha256:1\ntitle: T\n---\n",
                "{key_line}"
            );
        }
    }

    /// A hand-written readme as `add --kind memory` meets it: a flow list, a block map, comments and
    /// quoting that the normalizing writer would reflow. The assertion is byte equality outside the
    /// two keys that change.
    const HAND_WRITTEN_README: &str = concat!(
        "---\n",
        "# hand-written\n",
        "kind: collection\n",
        "title: \"Quoted: title\"\n",
        "entry_kinds: [bug]\n",
        "statuses:\n",
        "  open: open   # keep me\n",
        "  done: terminal\n",
        "stale_after: 30d\n",
        "---\n",
        "\n# Body\n\nentry_kinds: [not, this]\n",
    );

    #[test]
    fn splice_value_key_changes_only_the_blocks_of_the_keys_it_is_given() {
        let kinds = serde_json::json!(["bug", "memory"]);
        let once = splice_value_key(HAND_WRITTEN_README, "entry_kinds", &kinds).unwrap();
        assert_eq!(
            once,
            HAND_WRITTEN_README.replace("entry_kinds: [bug]\n", "entry_kinds: [bug, memory]\n"),
            "a one-line flow list stays a flow list; no other byte changes"
        );
        let statuses = serde_json::json!({"open": "open", "done": "terminal", "kept": "deferred"});
        let twice = splice_value_key(&once, "statuses", &statuses).unwrap();
        assert_eq!(
            twice,
            once.replace("  done: terminal\n", "  done: terminal\n  kept: deferred\n")
                .replace("  open: open   # keep me\n", "  open: open\n"),
            "the map block is re-rendered whole, and nothing outside it changes"
        );
    }

    #[test]
    fn splice_value_key_keeps_a_flow_list_a_flow_list_and_so_restores_the_bytes() {
        let before = serde_json::json!(["bug"]);
        let after = serde_json::json!(["bug", "memory"]);
        let set = splice_value_key(HAND_WRITTEN_README, "entry_kinds", &after).unwrap();
        assert!(set.contains("entry_kinds: [bug, memory]\n"), "{set}");
        assert_eq!(
            splice_value_key(&set, "entry_kinds", &before).unwrap(),
            HAND_WRITTEN_README,
            "putting the old value back restores the original bytes"
        );
        // An item that a flow list cannot carry bare (a comma, a colon, a number-like word) makes
        // the block style the safe one; the read-back check still holds.
        let odd = serde_json::json!(["a, b", "c: d", "12"]);
        let out = splice_value_key(HAND_WRITTEN_README, "entry_kinds", &odd).unwrap();
        assert!(out.contains("entry_kinds:\n- "), "{out}");
        assert_eq!(
            parse(&out).unwrap().0.unwrap().extra.get("entry_kinds"),
            Some(&odd)
        );
    }

    #[test]
    fn splice_value_key_inserts_an_absent_key_and_removes_one_given_null() {
        let doc = "---\ntitle: T   # c\n---\nbody\n";
        let list = serde_json::json!(["a", "b"]);
        let added = splice_value_key(doc, "memory_kinds", &list).unwrap();
        assert_eq!(
            added,
            "---\ntitle: T   # c\nmemory_kinds:\n- a\n- b\n---\nbody\n"
        );
        assert_eq!(
            splice_value_key(&added, "memory_kinds", &serde_json::Value::Null).unwrap(),
            doc,
            "null removes the key and restores the original bytes"
        );
    }

    #[test]
    fn splice_value_key_keeps_the_line_ending_of_the_opening_delimiter() {
        let doc = "---\r\ntitle: T\r\n---\r\nbody\r\n";
        let map = serde_json::json!({"a": "b"});
        assert_eq!(
            splice_value_key(doc, "fields", &map).unwrap(),
            "---\r\ntitle: T\r\nfields:\r\n  a: b\r\n---\r\nbody\r\n"
        );
    }

    #[test]
    fn splice_value_key_declines_what_it_cannot_bound_or_read_back() {
        let list = serde_json::json!(["x"]);
        // A scalar under the key, a flow list over two lines, a comment inside the old block.
        for doc in [
            "---\nentry_kinds: bug\n---\n",
            "---\nentry_kinds: [a,\n  b]\n---\n",
            "---\nentry_kinds:\n- a\n# note\n- b\n---\n",
        ] {
            assert_eq!(splice_value_key(doc, "entry_kinds", &list), None, "{doc}");
        }
        // A scalar value is for `replace_scalar_line`, and no frontmatter means nothing to splice.
        assert_eq!(
            splice_value_key("---\na: b\n---\n", "a", &serde_json::json!("c")),
            None
        );
        assert_eq!(splice_value_key("body\n", "a", &list), None);
    }

    #[test]
    fn upsert_int_line_declines_when_there_is_no_frontmatter() {
        assert!(upsert_int_line("# Just a body\n", "entry_high_water_HY", 3).is_none());
    }

    /// `replace_body` is the mirror image of `replace_scalar_line`: the frontmatter
    /// block belongs to the author byte-for-byte, and only what follows the closing
    /// delimiter may change. Measured need — `patch={body}` re-emitted six
    /// frontmatter lines it was never asked to touch (BL-36).
    #[test]
    fn replace_body_preserves_the_frontmatter_block_verbatim() {
        let doc = concat!(
            "---\n",
            "title: \"Kept\"\n",
            "tags: [a, b]\n",
            "created: {YYYY-MM-DD}\n",
            "---\n",
            "\nold body\n",
        );

        assert_eq!(
            replace_body(doc, "\nnew body\n").expect("a frontmatter block exists"),
            concat!(
                "---\n",
                "title: \"Kept\"\n",
                "tags: [a, b]\n",
                "created: {YYYY-MM-DD}\n",
                "---\n",
                "\nnew body\n",
            ),
            "the flow sequence, the quoted title and the placeholder must all survive"
        );
        assert!(
            replace_body("# no frontmatter\n", "x").is_none(),
            "nothing to preserve means `write` is the right call, not a splice"
        );
    }

    #[test]
    fn replace_body_preserves_crlf_frontmatter() {
        assert_eq!(
            replace_body("---\r\nid: abc\r\n---\r\nold\n", "new\n").expect("block exists"),
            "---\r\nid: abc\r\n---\r\nnew\n"
        );
    }
}
