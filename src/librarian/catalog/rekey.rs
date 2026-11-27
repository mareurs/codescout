//! Move an entry-id namespace from one prefix to another: the text half of
//! `doc(action="rekey_prefix")`.
//!
//! The call is a file rewrite (the artifact-identity spec, § *Tools that change meaning*): the
//! ledger's headings, index rows, prose self-citations and frontmatter move through
//! [`rekey_ledger_text`], and the id patterns and prompt of the sidecar the ledger declares move
//! through [`rekey_sidecar`]. Both take text and give text; the tool reads and writes the files.
//! It exists because `update_entry` refuses `id` (a field patch cannot move the headings that
//! define an id and the citations that name it together): this is the surface that moves the
//! namespace as one unit.
//!
//! **What stays where it is.** The committed high-water mark `entry_high_water_<PREFIX>` is in the
//! ledger's frontmatter, which is where the allocator reads it, and it moves with the declaration
//! (`entry_prefix`) in [`rekey_frontmatter`]. The shape of a declared augmentation (`params_schema`,
//! `prompt`) is in the sidecar the ledger's `expects_augmentation:` names, and moves with it.
//! Citations of the ledger's entries in OTHER documents are not this module's to rewrite: the tool
//! refuses while one exists.

use crate::librarian::catalog::augmentation;
use crate::librarian::tools::LibrarianRecoverableError;
use anyhow::Result;
use regex::Regex;
use serde_json::Value;

/// Whether a rekey reports what it would do, or does it.
///
/// **A preview is not "run it and roll back".** The files are not in a transaction, so a rollback
/// would leave one rewritten and the other not. Nor is it a separate counting function: two
/// implementations of "what this rekey does" drift, and the preview is precisely the one nobody
/// notices has gone wrong. One code path, one flag: the caller computes every new text and every
/// refusal, and writes only in `Apply`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RekeyMode {
    /// Compute the full report and write nothing.
    Preview,
    /// Apply it.
    Apply,
}

/// What a rekey moved.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, serde::Serialize)]
pub struct RekeyReport {
    /// `pattern` strings in the sidecar's `params_schema` retargeted from the old prefix to the
    /// new one. Zero is normal for a ledger with no sidecar or a schema that pins no id.
    pub schema_patterns_repointed: usize,
    /// Whether the sidecar's `prompt` text mentioned the old prefix and was rewritten.
    pub prompt_rewritten: bool,
    /// Body lines whose text changed: defining headings, index rows and prose self-citations
    /// together, because one fence-aware pass handles all three and splitting the count would
    /// invite the reader to treat a heading and a mention as different kinds of edit. They are
    /// not: `link_scan` binds a citable token to a `## <ID> — <title>` heading, and everything
    /// else on the page is a citation of it.
    pub body_lines_rewritten: usize,
    /// Frontmatter lines rewritten: this ledger's own member of `entry_prefix`, and the key of
    /// its committed `entry_high_water_<PREFIX>`. Both are the allocator's inputs, so a rekey
    /// that moved the body without them left the ledger declaring the old prefix under
    /// headings that define the new one.
    pub frontmatter_lines_rewritten: usize,
    /// Whether the sidecar the ledger declares is rewritten (in a preview: would be). `false` is
    /// the normal case for a ledger that declares none, or whose sidecar holds no old prefix.
    pub sidecar_rewritten: bool,
}

/// Retarget one entry token, **preserving its numeric tail byte-for-byte**.
///
/// The verbatim tail is the whole point and is not incidental. `graft::split_id` parses the
/// suffix as a `u64`, which is right for allocating the next free id and wrong here: it maps
/// `T-001` to `1`, so re-formatting would silently emit `SRI-1` and change the id by more
/// than its prefix. This corpus has live zero-padded ids — `tool-usage-patterns` spells
/// `T-001`…`T-013` padded and `T-14`…`T-34` bare, in one ledger — and that padding is load
/// bearing: it is the only thing that kept the founding `T` collision disjoint.
///
/// Returns `None` unless `id` is exactly `<from_prefix>-<digits>`, so a token that merely
/// *starts with* the prefix (`TX-1` under `from="T"`) is left alone.
pub(crate) fn retarget_token(id: &str, from_prefix: &str, to_prefix: &str) -> Option<String> {
    let digits = id.strip_prefix(from_prefix)?.strip_prefix('-')?;
    if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    Some(format!("{to_prefix}-{digits}"))
}

/// Retarget `pattern` strings that pin the id namespace, recursively, returning how many
/// moved.
///
/// **Deliberately exact-match on the canonical form `^<prefix>-\d+$`, not a substring
/// replace.** A `pattern` may constrain something that merely contains the prefix's letters,
/// and rewriting it would corrupt a schema this rekey has no business touching. Recognising
/// only the one form the corpus actually uses, and letting the caller's validation catch
/// anything else, trades a silent wrong edit for a loud refusal — which is the trade this
/// whole module is about.
fn retarget_patterns(v: &mut Value, from_prefix: &str, to_prefix: &str) -> usize {
    let canonical = format!("^{from_prefix}-\\d+$");
    let replacement = format!("^{to_prefix}-\\d+$");
    let mut moved = 0;
    match v {
        Value::Object(map) => {
            for (key, val) in map.iter_mut() {
                if key == "pattern" && val.as_str() == Some(canonical.as_str()) {
                    *val = Value::String(replacement.clone());
                    moved += 1;
                    continue;
                }
                moved += retarget_patterns(val, from_prefix, to_prefix);
            }
        }
        Value::Array(arr) => {
            for val in arr.iter_mut() {
                moved += retarget_patterns(val, from_prefix, to_prefix);
            }
        }
        _ => {}
    }
    moved
}

/// Whether `b`, the byte just before a qualifier, shows the qualifier is not the start of its
/// name: it continues a longer name (ASCII alphanumeric, `_`, `-`) or follows a repo `/`.
fn continues_a_name(b: u8) -> bool {
    b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b'/')
}

/// Retarget namespace mentions in prose: concrete ids (`T-9`) **and the template form
/// `T-N`**, where `N` is the literal letter.
///
/// The template form is not a nicety — it is how augmentation prompts teach the entry shape.
/// The live `system-retrospective-improvements` prompt reads *"every task also keeps its own
/// `## T-N — <title>` body section (that heading is what makes T-N citable)"*, so a rewrite
/// that handled only digits would leave the ledger instructing its own maintainer to write
/// headings under the prefix it just abandoned.
///
/// `\b` on both sides is what keeps `TX-2` and `FT-1` out of a rekey of `T`: the first has no
/// `-` where one is required, and the second has no word boundary before its `T`.
///
/// **`\b` is NOT sufficient for the qualified form, which is why `own_slug` exists.** In
/// `tool-usage-patterns:T-14` the character before `T` is `:` — a non-word character — so a
/// word boundary matches there exactly as it does at the start of a bare token. Four ledgers
/// share the `T` namespace across three repos in this corpus, so a rewriter blind to the
/// qualifier silently re-points a CORRECT citation of someone else's ledger at a token they
/// do not define, and no rescan repairs it because the prose itself is now wrong. Observed
/// before it was fixed: the test below asserted the defective output and passed.
/// § *Parsers Over a Namespace* — the qualifier is the disambiguator the grammar owes.
///
/// `own_slug = None` therefore means "leave every qualified token alone", which is the safe
/// reading when the caller cannot say which ledger it is.
///
/// **`own_key` is the second name a ledger answers to.** A ledger writes its own citations in the
/// citation grammar, `[[key:F-3]]`, and its key (the stem of its file) need not equal its slug, so
/// a qualifier equal to either one is the ledger's own and moves with the prefix. `None` means the
/// ledger has no key (it lies in no repository, or its name is not a canonical key), so only the
/// slug is recognised.
///
/// **A qualifier starts a name, a letter or a digit, and a match whose preceding byte continues a
/// name or follows a repo `/` is left alone.** A key segment may start with a digit
/// (`2026-08-18-x`), so the qualifier group takes `[a-z0-9][a-z0-9_-]*`. When the byte before it is
/// ASCII alphanumeric, `_` or `-`, the group caught only the tail of a longer name
/// (`[[Foo-ledger:F-1]]` yields `oo-ledger`), a cite of another document. A digit-leading name
/// stays whole in the group (`[[2026-11-ledger:F-1]]` yields `2026-11-ledger`), so it is a
/// qualifier naming someone else and the arm below leaves it alone. When it is `/`, the cite is repo-qualified (`[[repo/key:F-1]]`), and several
/// repositories hold a ledger of the same key and prefix. Either way the rekey cannot show the
/// cite is its own and has no authority over it. The check reads bytes of `text`, so it cannot
/// split a character.
///
/// **Accepted gap: a qualifier is recognised by its shape alone.** Prose such as `at 12:F-1` or
/// `v2:F-1` has a run before the colon that fits the qualifier group, and it is neither this
/// ledger's slug nor its key, so the token stays when `F` is rekeyed. The grammar has no escape
/// for a number or version tag before a colon, and the rewriter cannot tell one from the slug of
/// another ledger. Moving a cite that belongs to another ledger is the worse error (nothing
/// repairs it, because the prose itself is then wrong), so the rewriter keeps the token. The
/// maintainer of the ledger rewrites such a mention by hand.
fn retarget_prose(
    text: &str,
    from_prefix: &str,
    to_prefix: &str,
    own_slug: Option<&str>,
    own_key: Option<&str>,
) -> Result<String> {
    let re = Regex::new(&format!(
        r"(?:(?P<q>[a-z0-9][a-z0-9_-]*):)?\b{}-(?P<n>\d+|N)\b",
        regex::escape(from_prefix)
    ))?;
    Ok(re
        .replace_all(text, |c: &regex::Captures| {
            let n = &c["n"];
            match c.name("q") {
                // A qualifier that is the tail of a longer name (the byte before it continues
                // one) or the key of a repo-qualified cite (`[[repo/key:F-1]]`) names a document
                // this rekey cannot prove is its own. Leave the whole match byte-for-byte.
                Some(q) if q.start() > 0 && continues_a_name(text.as_bytes()[q.start() - 1]) => {
                    c.get(0).map_or(String::new(), |m| m.as_str().to_string())
                }
                // A qualifier naming someone else is a citation of THEIR namespace. Leave the
                // whole match byte-for-byte; this rekey has no authority over it.
                Some(q) if Some(q.as_str()) != own_slug && Some(q.as_str()) != own_key => {
                    c.get(0).map_or(String::new(), |m| m.as_str().to_string())
                }
                // Our own slug or our own key: the token moves, the qualifier stays correct.
                Some(q) => format!("{}:{to_prefix}-{n}", q.as_str()),
                // Unqualified: belongs to this ledger by definition.
                None => format!("{to_prefix}-{n}"),
            }
        })
        .into_owned())
}

/// Move the namespace through the ledger's text: defining headings, index rows and prose
/// self-citations in one fence-aware pass, and the frontmatter's declaration and committed mark.
/// Pure: the text goes in, the new text comes out, and no file is touched, so a preview and an
/// apply run this one function and differ only in whether the caller writes the result. `Ok(None)`
/// when the text has nothing to move. `shown` names the ledger in a refusal (its path below the
/// git root, never an absolute path); `own_key` is the key the ledger's own `[[key:T-1]]`
/// citations carry, `None` for a ledger no key names.
///
/// **Fenced blocks are skipped using the scanner's own idiom** (`entry_token.rs:57-58`), and
/// that sharing is load-bearing rather than tidy. A rewriter that disagreed with `link_scan`
/// about what counts as a citation would edit text the scanner never treats as one, or leave
/// text it does — and the disagreement would be invisible until a rescan produced edges the
/// prose does not support.
///
/// **Unbalanced fences are REFUSED, which is the opposite of what the reading side does with
/// the same fact.** `fences_balanced`'s own doc comment explains that an *editor* facing an
/// unclosed fence would rather treat it as plain text so trailing headings stay addressable
/// (`archive/2026-05-21-edit-markdown-last-heading-unaddressable.md`). That is right for
/// addressing and wrong for rewriting: treating an unclosed fence as prose means editing
/// tokens inside what the author wrote as code, destroying the one escape this namespace has
/// (§ *Parsers Over a Namespace* — the fence IS the escape). Reading a heading you should not
/// have is recoverable; rewriting a token you should not have is not.
pub(crate) fn rekey_ledger_text(
    text: &str,
    shown: &str,
    from_prefix: &str,
    to_prefix: &str,
    own_key: Option<&str>,
    report: &mut RekeyReport,
) -> Result<Option<String>> {
    let (frontmatter, body) = crate::librarian::frontmatter::parse(text)?;

    // A target the ledger already declares would name a prefix twice and merge two counters into
    // one. Refused in a preview as in an apply, before anything is computed.
    if let Some(fm) = frontmatter.as_ref() {
        let declares_target = augmentation::raw_declared_prefixes(Some(fm))
            .iter()
            .any(|p| p == to_prefix)
            || fm
                .extra
                .contains_key(&augmentation::entry_high_water_key(to_prefix));
        if declares_target {
            return Err(LibrarianRecoverableError::with_hint(
                format!("rekey_prefix: `{shown}` already declares `{to_prefix}`"),
                "Moving its declaration onto a prefix it already lists would name the prefix \
                 twice and merge two counters into one. Pick a target this ledger does not \
                 declare. Nothing has been written."
                    .to_string(),
            ));
        }
    }

    if !crate::util::markdown_fence::fences_balanced(body.lines()) {
        return Err(LibrarianRecoverableError::with_hint(
            format!("rekey_prefix: `{shown}` leaves a code fence unclosed"),
            "Fence tracking is not trustworthy past an unclosed fence, and a fenced block is \
             the only way this corpus can MENTION an entry id without citing it. Rewriting \
             blind would edit tokens the author deliberately escaped. Close the fence and \
             re-run; nothing has been written."
                .to_string(),
        ));
    }

    let ends_with_newline = body.ends_with('\n');
    let mut fence = crate::util::markdown_fence::FenceState::new();
    let mut out = String::with_capacity(body.len());
    for line in body.lines() {
        let is_delimiter = fence.feed(line);
        if is_delimiter || fence.in_fence() {
            out.push_str(line);
        } else {
            // The ledger's slug was a row's column; the file names the ledger by its key alone,
            // so a qualifier other than `own_key` is another document's.
            let rewritten = retarget_prose(line, from_prefix, to_prefix, None, own_key)?;
            if rewritten != line {
                report.body_lines_rewritten += 1;
            }
            out.push_str(&rewritten);
        }
        out.push('\n');
    }
    if !ends_with_newline {
        out.pop();
    }

    let (with_frontmatter, fm_changed) = rekey_frontmatter(text, from_prefix, to_prefix);
    report.frontmatter_lines_rewritten = fm_changed;

    if report.body_lines_rewritten == 0 && fm_changed == 0 {
        return Ok(None);
    }

    // `replace_body` preserves the frontmatter block byte-for-byte — here the block
    // `rekey_frontmatter` just rewrote — and returns `None` when there is none to preserve,
    // in which case the body IS the document.
    let new_doc = if frontmatter.is_some() {
        crate::librarian::frontmatter::replace_body(&with_frontmatter, &out).ok_or_else(|| {
            LibrarianRecoverableError::new(format!(
                "rekey_prefix: `{shown}` parsed as having frontmatter but its block could not be \
                 preserved"
            ))
        })?
    } else {
        out
    };
    Ok(Some(new_doc))
}

/// Move the sidecar's half of the namespace: the id pattern in `params_schema` and the `prompt`
/// text, in place. The rest of the shape (collection, template, `owner`) is not an id and stays.
///
/// **Why the schema moves with the ledger.** `params_schema` validates the entries a ledger
/// allocates, so a ledger whose headings say `SRI-1` under a schema pinning `^T-\d+$` refuses its
/// own next id. Neither is a step that can follow the other in a second call.
///
/// **The check at the end is a safety net over this function's own pattern recognition, not a
/// formality.** The canonical `^<prefix>-\d+$` is retargeted; a hand-rolled equivalent
/// (`^(T)-[0-9]+$`, say) is not recognised. Left there, the schema would reject every id of the
/// ledger and nothing would notice until the next `append_entry`, far from this rekey. A pattern
/// that accepts an id of the old prefix and not the same id of the new one is the old namespace
/// still pinned, and it is refused naming the pattern: a miss is then a refusal at the one moment
/// anyone has the context to act on it. `shown` names the sidecar in the refusal.
pub(crate) fn rekey_sidecar(
    shape: &mut crate::librarian::augmentation_sidecar::AugmentationSidecar,
    shown: &str,
    from_prefix: &str,
    to_prefix: &str,
    own_key: Option<&str>,
    report: &mut RekeyReport,
) -> Result<()> {
    if let Some(schema) = shape.params_schema.as_mut() {
        report.schema_patterns_repointed += retarget_patterns(schema, from_prefix, to_prefix);
        let mut unreached = Vec::new();
        patterns_on_the_old_prefix(schema, from_prefix, to_prefix, &mut unreached);
        if let Some(pattern) = unreached.first() {
            return Err(LibrarianRecoverableError::with_hint(
                format!(
                    "rekey_prefix: the `params_schema` of the sidecar `{shown}` pins \
                     `{from_prefix}` in the pattern `{pattern}`, which the rewrite does not move"
                ),
                format!(
                    "Only the canonical `^{from_prefix}-\\d+$` is retargeted automatically. \
                     Change that pattern to accept `{to_prefix}` by hand, then repeat the call. \
                     Nothing has been written."
                ),
            ));
        }
    }
    let new_prompt = retarget_prose(&shape.prompt, from_prefix, to_prefix, None, own_key)?;
    report.prompt_rewritten = new_prompt != shape.prompt;
    shape.prompt = new_prompt;
    Ok(())
}

/// Collect the `pattern` strings of `v`, recursively, that accept an entry id of `from_prefix` and
/// reject the same id of `to_prefix`: the old namespace still pinned after a rewrite. Judged by
/// asking the pattern, so a spelling no textual rule anticipates is caught, and a pattern of
/// another namespace (`^TX-\d+$`) or one that accepts both is not. A pattern the regex engine
/// cannot compile is judged by its text (see [`pins_the_old_prefix`]).
fn patterns_on_the_old_prefix(
    v: &Value,
    from_prefix: &str,
    to_prefix: &str,
    out: &mut Vec<String>,
) {
    match v {
        Value::Object(map) => {
            for (key, val) in map {
                match (key.as_str(), val.as_str()) {
                    ("pattern", Some(pattern)) => {
                        if pins_the_old_prefix(pattern, from_prefix, to_prefix) {
                            out.push(pattern.to_string());
                        }
                    }
                    _ => patterns_on_the_old_prefix(val, from_prefix, to_prefix, out),
                }
            }
        }
        Value::Array(items) => {
            for item in items {
                patterns_on_the_old_prefix(item, from_prefix, to_prefix, out);
            }
        }
        _ => {}
    }
}

/// Whether `pattern` accepts `<from>-<n>` and rejects `<to>-<n>` for one of three tails: bare,
/// two-digit and zero-padded. A pattern the `regex` crate cannot compile (ECMA-only syntax, such
/// as a lookahead or a backreference) cannot be asked, so it is judged by its text: it pins the
/// old prefix when it holds `<from>-`.
fn pins_the_old_prefix(pattern: &str, from_prefix: &str, to_prefix: &str) -> bool {
    let Ok(re) = Regex::new(pattern) else {
        return pattern.contains(&format!("{from_prefix}-"));
    };
    ["1", "12", "001"].iter().any(|n| {
        re.is_match(&format!("{from_prefix}-{n}")) && !re.is_match(&format!("{to_prefix}-{n}"))
    })
}

/// `doc` with `from` moved to `to` in its frontmatter: the member of `entry_prefix`, and the
/// key of `entry_high_water_<from>`. Returns the document and how many lines changed.
///
/// These are the allocator's two committed inputs, and the body pass cannot reach them —
/// before this, a rekey left a ledger declaring `DCTX` under headings defining `DCX-1`, so
/// the allocator issued the old prefix and refused the new one.
///
/// Line-surgical rather than a serde round-trip for BL-34's reason: re-emitting the block
/// reformats a hand-authored file. A block sequence ends at the first line that is not a
/// `- ` item, the same rule the guard's reader uses
/// (`crate::util::librarian_guard::declared_entry_prefixes`), so a sibling key after the
/// list is never read as a member.
fn rekey_frontmatter(doc: &str, from: &str, to: &str) -> (String, usize) {
    let Some(rest) = doc
        .strip_prefix("---\n")
        .or_else(|| doc.strip_prefix("---\r\n"))
    else {
        return (doc.to_string(), 0);
    };
    let hw_from = format!("{}:", augmentation::entry_high_water_key(from));
    let hw_to = format!("{}:", augmentation::entry_high_water_key(to));
    let mut out = String::with_capacity(doc.len());
    out.push_str(&doc[..doc.len() - rest.len()]);
    let mut changed = 0;
    let mut in_sequence = false;
    let mut closed = false;
    for line in rest.split_inclusive('\n') {
        let bare = line.trim_end_matches(['\n', '\r']);
        if closed || bare == "---" {
            closed = true;
            out.push_str(line);
            continue;
        }
        let new = if let Some(val) = bare.strip_prefix("entry_prefix:") {
            in_sequence = val.trim().is_empty();
            format!("entry_prefix:{}", replace_token(val, from, to))
        } else if in_sequence && bare.trim_start().starts_with("- ") {
            replace_token(bare, from, to)
        } else {
            in_sequence = false;
            match bare.strip_prefix(hw_from.as_str()) {
                Some(value) => format!("{hw_to}{value}"),
                None => bare.to_string(),
            }
        };
        if new != bare {
            changed += 1;
        }
        out.push_str(&new);
        out.push_str(&line[bare.len()..]);
    }
    (out, changed)
}

/// `s` with every whole-token occurrence of `from` replaced by `to`, a token being a maximal
/// run of ASCII alphanumerics and `_` — so renaming `T` never touches `TX`, and quotes,
/// brackets and commas around a member survive as written.
fn replace_token(s: &str, from: &str, to: &str) -> String {
    let is_word = |c: char| c.is_ascii_alphanumeric() || c == '_';
    let mut out = String::with_capacity(s.len());
    let mut word = String::new();
    for c in s.chars() {
        if is_word(c) {
            word.push(c);
            continue;
        }
        out.push_str(if word == from { to } else { &word });
        word.clear();
        out.push(c);
    }
    out.push_str(if word == from { to } else { &word });
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    // ---- retarget_token ----

    /// The zero-padded fixture is load-bearing: `tool-usage-patterns` really does hold
    /// `T-001` and `T-14` in one ledger. Parse-then-reformat (what `graft::split_id` does,
    /// correctly, for allocation) would emit `SRI-1` here and change the id by more than its
    /// prefix. Replace `T-001` with a bare id and this test passes against that bug.
    #[test]
    fn the_numeric_tail_is_preserved_verbatim_so_zero_padding_survives() {
        assert_eq!(
            retarget_token("T-001", "T", "SRI").as_deref(),
            Some("SRI-001")
        );
        assert_eq!(
            retarget_token("T-14", "T", "SRI").as_deref(),
            Some("SRI-14")
        );
    }

    /// `TX-1` shares a leading `T` with the prefix being moved and is a different namespace.
    /// A `starts_with` check without the `-` would rename it to `SRI-1` and collide.
    #[test]
    fn a_token_that_merely_starts_with_the_prefix_is_left_alone() {
        assert_eq!(retarget_token("TX-1", "T", "SRI"), None);
        assert_eq!(retarget_token("T1", "T", "SRI"), None);
        assert_eq!(retarget_token("T-", "T", "SRI"), None);
        assert_eq!(retarget_token("T-1a", "T", "SRI"), None);
    }
    /// A QUALIFIED citation naming a different ledger must survive a rekey untouched.
    ///
    /// `tool-usage-patterns:T-14` cites *another* ledger's `T-14`, and four ledgers share the
    /// `T` namespace across three repos here. Rewriting it re-points a correct citation at a
    /// token that ledger does not define and never will — silent, and unrecoverable by any
    /// rescan, because the prose itself is now wrong.
    ///
    /// **Observed before it was fixed.** This test first asserted the defective output
    /// (`tool-usage-patterns:SRI-14`) and passed, against code already committed at
    /// `f45301f6`. `\b` does not save you: the character before `T` is `:`, a non-word
    /// character, so a word boundary matches there exactly as at the start of a bare token.
    ///
    /// The three cases sit in one fixture on purpose — they are the three branches of a
    /// single decision, and splitting them lets one rot while the others pass.
    #[test]
    fn a_qualified_citation_of_another_ledger_is_not_rewritten() {
        let text = "see tool-usage-patterns:T-14, and my-ledger:T-3, and bare T-7";

        let out = retarget_prose(text, "T", "SRI", Some("my-ledger"), None).unwrap();

        assert!(
            out.contains("tool-usage-patterns:T-14"),
            "a foreign ledger's token must survive verbatim; got: {out}"
        );
        assert!(
            out.contains("my-ledger:SRI-3"),
            "the ledger's own qualified self-citation must move; got: {out}"
        );
        assert!(
            out.contains("bare SRI-7"),
            "an unqualified token belongs to this ledger; got: {out}"
        );
    }
    /// A key segment may start with a digit, so a ledger keyed `2026-08-18-x` writes its own
    /// citation as `[[2026-08-18-x:F-3]]` and that citation moves with the prefix.
    ///
    /// Oracle: the returned text. Mutation: revert the qualifier group to `[a-z][a-z0-9_-]*` and
    /// the group catches only `x` (preceded by `-`), so the cite stays `F-3`.
    #[test]
    fn a_digit_leading_own_key_is_recognised_as_a_qualifier() {
        let out = retarget_prose(
            "see [[2026-08-18-x:F-3]] and 2026-08-18-x:F-4",
            "F",
            "G",
            Some("a-slug"),
            Some("2026-08-18-x"),
        )
        .unwrap();

        assert_eq!(out, "see [[2026-08-18-x:G-3]] and 2026-08-18-x:G-4");
    }

    /// A qualifier that is only the tail of a longer name, or follows a repo `/`, is another
    /// document's cite and stays byte-for-byte; the ledger's own `[[ledger:F-1]]` in the same
    /// text still moves, as does one that follows `[[`, a space or the start of the text.
    ///
    /// Oracle: the returned text. Mutation: remove the preceding-byte guard arm in
    /// `retarget_prose` and `[[XYledger:F-1]]` (q = `ledger`, preceded by `Y`), `[[FOO-ledger:F-1]]`,
    /// `[[FOO_ledger:F-1]]` and `[[ab/ledger:F-1]]` become `...:G-1`. The digit-leading names stay
    /// whole in the group, so they are left alone with or without the guard.
    #[test]
    fn a_qualifier_that_continues_a_longer_name_is_left_alone() {
        let text =
            "[[2026-11-ledger:F-1]] [[ab/2026-ledger:F-1]] [[Foo-ledger:F-1]] [[XYledger:F-1]] \
             [[FOO-ledger:F-1]] [[FOO_ledger:F-1]] [[ab/ledger:F-1]] [[ledger:F-1]]";

        let out = retarget_prose(text, "F", "G", Some("a-slug"), Some("ledger")).unwrap();

        assert_eq!(
            out,
            "[[2026-11-ledger:F-1]] [[ab/2026-ledger:F-1]] [[Foo-ledger:F-1]] [[XYledger:F-1]] \
             [[FOO-ledger:F-1]] [[FOO_ledger:F-1]] [[ab/ledger:F-1]] [[ledger:G-1]]"
        );
        let edges = retarget_prose("ledger:F-1 x ledger:F-2", "F", "G", None, Some("ledger"));
        assert_eq!(edges.unwrap(), "ledger:G-1 x ledger:G-2");
    }

    /// The accepted gap, pinned so it stays a decision and not an accident: a number or version
    /// tag before the colon fits the qualifier group, names no known ledger, and its token stays.
    /// The same text with the ledger's own slug before the colon moves. Mutation: treat every
    /// qualifier as own → the first three come out as `X-1`, and a foreign ledger's cite moves.
    #[test]
    fn a_number_or_version_tag_before_the_colon_is_left_alone_as_a_foreign_qualifier() {
        let text = "see v2:F-1 and at 12:F-1 and T9:F-1 and mine:F-1";

        let out = retarget_prose(text, "F", "X", Some("mine"), None).unwrap();

        assert_eq!(out, "see v2:F-1 and at 12:F-1 and T9:F-1 and mine:X-1");
    }

    /// With no slug known, every qualified token is someone else's as far as this rewriter
    /// can tell, and the safe reading is to leave it alone. Bare tokens still move.
    #[test]
    fn without_a_known_slug_every_qualified_token_is_left_alone() {
        let out = retarget_prose("my-ledger:T-3 and bare T-7", "T", "SRI", None, None).unwrap();

        assert!(out.contains("my-ledger:T-3"), "got: {out}");
        assert!(out.contains("bare SRI-7"), "got: {out}");
    }

    // ---- the ledger's text: headings, index rows, prose, frontmatter ----

    /// Rekey `text` as `rekey_ledger_text` does for a ledger keyed `my-ledger`, returning the new
    /// text (`None` when nothing moves) and the counts.
    fn rekey_text(text: &str, from: &str, to: &str) -> Result<(Option<String>, RekeyReport)> {
        let mut report = RekeyReport::default();
        rekey_ledger_text(
            text,
            "docs/ledger.md",
            from,
            to,
            Some("my-ledger"),
            &mut report,
        )
        .map(|out| (out, report))
    }

    #[test]
    fn defining_headings_and_index_rows_and_prose_all_move_in_one_pass() {
        let (out, report) = rekey_text(
            "---\nkind: tracker\n---\n\n# Title\n\n| ID | What |\n|---|---|\n| T-1 | first |\n\n## T-1 — first\n\nClosed by T-2, see also my-ledger:T-1.\n\n## T-2 — second\n\ntail\n",
            "T",
            "SRI",
        )
        .unwrap();

        let out = out.unwrap();
        assert!(out.contains("## SRI-1 — first"), "heading; got:\n{out}");
        assert!(out.contains("## SRI-2 — second"), "heading; got:\n{out}");
        assert!(out.contains("| SRI-1 | first |"), "index row; got:\n{out}");
        assert!(out.contains("Closed by SRI-2"), "prose; got:\n{out}");
        assert!(
            out.contains("my-ledger:SRI-1"),
            "own qualified; got:\n{out}"
        );
        assert!(!out.contains("T-1") && !out.contains("T-2"), "got:\n{out}");
        assert_eq!(report.body_lines_rewritten, 4);
        assert!(
            out.starts_with("---\nkind: tracker\n---\n"),
            "the frontmatter block must survive byte-for-byte; got:\n{out}"
        );
    }

    /// A fenced block is the ONLY way this corpus can mention an entry id without citing it
    /// (CLAUDE.md § *Parsers Over a Namespace*). A rewriter that edits inside one destroys
    /// that escape — and the example it destroys is usually documentation teaching the very
    /// syntax being rekeyed.
    ///
    /// The fixture's load-bearing detail is the FOUR-backtick outer fence wrapping a
    /// three-backtick inner one. A parity counter reads the inner fence as closing the outer
    /// and resumes rewriting mid-block; `FenceState` tracks the opening run length instead.
    /// Flatten this to a single plain fence and the test still passes while no longer
    /// discriminating between the two implementations.
    #[test]
    fn tokens_inside_a_fence_are_not_rewritten_even_across_a_nested_fence() {
        let (out, _) = rekey_text(
            "---\nkind: tracker\n---\n\n## T-1 — real\n\n````markdown\nAn example teaching the syntax:\n\n```\n## T-9 — not a definition\n```\n\nstill inside: T-8\n````\n\nafter the fence: T-7\n",
            "T",
            "SRI",
        )
        .unwrap();

        let out = out.unwrap();
        assert!(out.contains("## SRI-1 — real"), "real heading moves");
        assert!(
            out.contains("## T-9 — not a definition"),
            "a token inside the nested fence must survive; got:\n{out}"
        );
        assert!(
            out.contains("still inside: T-8"),
            "the outer fence is not closed by the inner one; got:\n{out}"
        );
        assert!(
            out.contains("after the fence: SRI-7"),
            "and rewriting resumes once the outer fence really closes; got:\n{out}"
        );
    }

    /// The reading side treats an unclosed fence as plain text so trailing headings stay
    /// addressable. A REWRITER must not inherit that: past the unclosed fence it cannot tell
    /// escaped text from prose, and editing an escaped token is unrecoverable.
    #[test]
    fn an_unbalanced_fence_is_refused_rather_than_rewritten_blind() {
        let err = rekey_text(
            "---\nkind: tracker\n---\n\n## T-1 — real\n\n```\nunclosed, and below it: T-5\n",
            "T",
            "SRI",
        )
        .unwrap_err();

        assert!(
            err.to_string().contains("fence"),
            "the refusal must name the fence; got: {err}"
        );
        assert!(
            err.to_string().contains("`docs/ledger.md`"),
            "and name the ledger by the path it is shown under; got: {err}"
        );
    }

    /// A file with no frontmatter block has no frontmatter to preserve, and `replace_body`
    /// correctly returns `None` for it — the body IS the document. Without the branch that
    /// handles this, a bug file or plain markdown ledger would refuse.
    #[test]
    fn a_document_without_frontmatter_is_rewritten_whole() {
        let (out, _) = rekey_text("# Notes\n\n## T-3 — a\n\nsee T-4\n", "T", "SRI").unwrap();

        let out = out.unwrap();
        assert!(out.contains("## SRI-3 — a"), "got:\n{out}");
        assert!(out.contains("see SRI-4"), "got:\n{out}");
        assert!(out.starts_with("# Notes\n"), "got:\n{out}");
    }

    /// A body with nothing to move has no new text at all, so the caller writes nothing: an
    /// unnecessary write churns mtime for every watcher and every peer's `git status`.
    #[test]
    fn a_body_with_no_tokens_has_no_new_text() {
        let (out, report) =
            rekey_text("---\nkind: tracker\n---\n\n# Nothing here\n", "T", "SRI").unwrap();

        assert_eq!(out, None);
        assert_eq!(report.body_lines_rewritten, 0);
    }

    /// The declaration and the committed high-water mark live in FRONTMATTER, which the body
    /// pass cannot reach — and moving the body without them split a live ledger: its heading
    /// read `DCX-1` while `entry_prefix` still read `DCTX`, so the allocator issued the OLD
    /// prefix to the next caller and refused the new one (measured 2026-09-24 on
    /// `docs/trackers/deep-agent-context-observations.md`).
    ///
    /// Every YAML form, because the declaration's form is an accident of whichever writer
    /// last emitted the file. The `[T, TX]` case is load-bearing: `T` is a leading substring
    /// of its sibling and of the sibling's high-water key, so a substring replace passes the
    /// other three cases and corrupts this one.
    #[test]
    fn the_declaration_and_high_water_mark_move_with_the_body() {
        for (label, from, to, decl, want_decl, untouched) in [
            (
                "block sequence",
                "DCTX",
                "DCX",
                "entry_prefix:\n- DCTX\n",
                "entry_prefix:\n- DCX\n",
                "",
            ),
            (
                "quoted scalar",
                "DCTX",
                "DCX",
                "entry_prefix: 'DCTX'\n",
                "entry_prefix: 'DCX'\n",
                "",
            ),
            (
                "flow list beside a sibling that is a longer prefix",
                "T",
                "SRI",
                "entry_prefix: [T, TX]\nentry_high_water_TX: 5\n",
                "entry_prefix: [SRI, TX]\n",
                "entry_high_water_TX: 5\n",
            ),
        ] {
            let doc = format!(
                "---\nkind: tracker\n{decl}entry_high_water_{from}: 1\n---\n\n## {from}-1 — first\n"
            );

            let (out, report) = rekey_text(&doc, from, to).unwrap();

            let out = out.unwrap();
            assert_eq!(
                report.frontmatter_lines_rewritten, 2,
                "{label}: the declaration and the high-water key are counted, not only written"
            );
            assert!(
                out.contains(want_decl),
                "{label}: declaration must move:\n{out}"
            );
            assert!(
                out.contains(&format!("entry_high_water_{to}: 1\n")),
                "{label}: the high-water key must move:\n{out}"
            );
            assert!(
                !out.contains(&format!("entry_high_water_{from}:")),
                "{label}: the old high-water key must not survive:\n{out}"
            );
            assert!(
                out.contains(untouched),
                "{label}: a sibling must be left alone:\n{out}"
            );
        }
    }

    /// A rekey onto a prefix this ledger already DECLARES is refused. Rewriting the declaration
    /// would otherwise turn `[F, W]` into `[W, W]` and merge two counters.
    ///
    /// Second fixture: the target is RECORDED (a high-water key) but not declared — a rename
    /// would write the same key twice, which is invalid YAML. It exercises the other half of
    /// the refusal's disjunction; the first fixture never reaches it.
    #[test]
    fn rekeying_onto_a_prefix_this_ledger_already_declares_is_refused() {
        for doc in [
            "---\nentry_prefix: [F, W]\n---\n\n## F-1 — a\n\n## W-1 — b\n",
            "---\nentry_prefix: F\nentry_high_water_W: 3\n---\n\n## F-1 — a\n",
        ] {
            let err = rekey_text(doc, "F", "W").unwrap_err();
            assert!(err.to_string().contains("already declares"), "got: {err}");
        }
    }

    /// A ledger with NO entries yet has no body line to rewrite, and the write used to be
    /// gated on body lines alone — so the only lines that needed to move were silently
    /// skipped. Load-bearing: the body carries no `T-N` token at all.
    #[test]
    fn a_ledger_with_no_entries_yet_still_moves_its_declaration() {
        let (out, _) = rekey_text(
            "---\nentry_prefix: T\nentry_high_water_T: 0\n---\n\n# Empty ledger\n",
            "T",
            "SRI",
        )
        .unwrap();

        assert_eq!(
            out.unwrap(),
            "---\nentry_prefix: SRI\nentry_high_water_SRI: 0\n---\n\n# Empty ledger\n"
        );
    }

    /// A ledger's own self-citation is written in grammar form (`[[key:F-n]]`), and its key is
    /// not its slug, so the slug-only qualifier check leaves it on the old prefix.
    ///
    /// Oracle: the returned text. Mutation: ignore `own_key` in `retarget_prose` and
    /// `[[ledger:F-1]]` stays. Mutation for the repo-qualified half: remove the `/` guard arm in
    /// `retarget_prose` and `[[otherrepo/ledger:F-1]]` becomes `[[otherrepo/ledger:G-1]]`.
    #[test]
    fn a_ledgers_own_grammar_citation_moves_with_the_prefix() {
        let mut report = RekeyReport::default();
        let out = rekey_ledger_text(
            "---\nkind: tracker\n---\n\n## F-1 — first\n\nbody\n\n## F-2 — second\n\n**Cites:** [[ledger:F-1]] and [[elsewhere:F-1]] and [[otherrepo/ledger:F-1]]\n",
            "docs/ledger.md",
            "F",
            "G",
            Some("ledger"),
            &mut report,
        )
        .unwrap()
        .unwrap();

        assert!(out.contains("[[ledger:G-1]]"), "got:\n{out}");
        assert!(
            out.contains("[[elsewhere:F-1]]"),
            "another document's entry is not this ledger's to move; got:\n{out}"
        );
        assert!(
            out.contains("[[otherrepo/ledger:F-1]]"),
            "a repo-qualified cite names another repository's ledger; got:\n{out}"
        );
        assert!(!out.contains("otherrepo/ledger:G-1"), "got:\n{out}");
    }

    // ---- the sidecar: id pattern and prompt ----

    /// A sidecar whose `params_schema` pins `pattern` on the id of the collection `tasks`.
    fn sidecar(
        pattern: &str,
        prompt: &str,
    ) -> crate::librarian::augmentation_sidecar::AugmentationSidecar {
        crate::librarian::augmentation_sidecar::AugmentationSidecar {
            schema_version: crate::librarian::augmentation_sidecar::SCHEMA_VERSION,
            prompt: prompt.into(),
            entry_collection: Some("tasks".into()),
            params_schema: Some(serde_json::json!({
                "type": "object",
                "properties": {"tasks": {"type": "array", "items": {
                    "type": "object",
                    "properties": {"id": {"type": "string", "pattern": pattern}}
                }}}
            })),
            render_template: None,
            append_mode: false,
            history_cap: None,
            owner: None,
        }
    }

    fn pattern_of(shape: &crate::librarian::augmentation_sidecar::AugmentationSidecar) -> Value {
        shape.params_schema.as_ref().unwrap()["properties"]["tasks"]["items"]["properties"]["id"]
            ["pattern"]
            .clone()
    }

    /// The canonical id pattern this corpus uses, in the exact stored form: read off the live
    /// `system-retrospective-improvements` augmentation, where it is `"^T-\\d+$"` in JSON.
    #[test]
    fn the_id_pattern_in_params_schema_moves() {
        let mut shape = sidecar("^T-\\d+$", "p");
        let mut report = RekeyReport::default();

        rekey_sidecar(
            &mut shape,
            "docs/augmentations/led.yaml",
            "T",
            "SRI",
            None,
            &mut report,
        )
        .unwrap();

        assert_eq!(report.schema_patterns_repointed, 1);
        assert_eq!(pattern_of(&shape), "^SRI-\\d+$");
        assert_eq!(shape.entry_collection.as_deref(), Some("tasks"));
    }

    #[test]
    fn the_prompt_text_follows_the_prefix() {
        let mut shape = sidecar(
            "^T-\\d+$",
            "every task keeps its own `## T-N — <title>` body section; see T-3 for the shape",
        );
        let mut report = RekeyReport::default();

        rekey_sidecar(
            &mut shape,
            "docs/augmentations/led.yaml",
            "T",
            "SRI",
            None,
            &mut report,
        )
        .unwrap();

        assert!(report.prompt_rewritten);
        assert!(
            shape.prompt.contains("## SRI-N —") && shape.prompt.contains("see SRI-3"),
            "both the literal-N template form and a concrete id must move; got: {}",
            shape.prompt
        );
        assert!(!shape.prompt.contains("T-N"), "no old token may survive");
    }

    /// The safety net over this module's own pattern-recognition heuristic. `^(T)-[0-9]+$`
    /// constrains the id exactly as the canonical form does and is not recognised by it. Left
    /// unrewritten, the ledger would ship a schema rejecting every one of its ids, and the
    /// failure would surface at some later `append_entry` pointing nowhere near this rekey.
    ///
    /// The fixture's load-bearing detail is that the pattern is *equivalent to* the canonical
    /// one but not *equal to* it. Replace it with `^T-\d+$` and the rewrite succeeds, the
    /// refusal never fires, and this test silently stops testing anything.
    #[test]
    fn a_schema_pattern_the_rewrite_cannot_reach_is_refused_rather_than_shipped_broken() {
        for hand_rolled in ["^(T)-[0-9]+$", "^T-[0-9]+$", "^T-\\d{3}$"] {
            let mut shape = sidecar(hand_rolled, "p");
            let mut report = RekeyReport::default();

            let err = rekey_sidecar(
                &mut shape,
                "docs/augmentations/led.yaml",
                "T",
                "SRI",
                None,
                &mut report,
            )
            .unwrap_err();

            let text = format!("{err:#}");
            assert!(text.contains("params_schema"), "{hand_rolled}: {text}");
            assert!(text.contains(hand_rolled), "names the pattern: {text}");
            assert!(
                text.contains("`docs/augmentations/led.yaml`"),
                "names the sidecar: {text}"
            );
        }
    }

    /// Patterns that do not pin the old namespace are not refused: another namespace that
    /// shares its leading letter, a pattern that accepts both prefixes, and a string that is no
    /// regular expression.
    #[test]
    fn a_pattern_of_another_namespace_is_neither_rewritten_nor_refused() {
        for other in ["^TX-\\d+$", "^[A-Z]+-\\d+$", "^FT-\\d+$", "(unclosed"] {
            let mut shape = sidecar(other, "p");
            let mut report = RekeyReport::default();

            rekey_sidecar(
                &mut shape,
                "docs/augmentations/led.yaml",
                "T",
                "SRI",
                None,
                &mut report,
            )
            .unwrap_or_else(|e| panic!("{other}: {e:#}"));

            assert_eq!(pattern_of(&shape), other, "{other} is left as written");
            assert_eq!(report.schema_patterns_repointed, 0);
        }
    }
}
