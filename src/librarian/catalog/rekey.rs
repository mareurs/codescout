//! Move an entry-id namespace from one prefix to another, atomically.
//!
//! This is the catalog half of `doc(action="rekey_prefix")`. It exists because
//! `update_entry` refuses `id` (`augmentation.rs:340`) and is *right* to: entry ids key
//! `entry_cite` rows, so re-keying one through a field patch would strand its citations.
//! The refusal's predicate was always correct; what was missing is a surface that moves the
//! citations WITH the id. This is that surface.
//!
//! **Two tables, and they are treated differently on purpose.**
//!
//! - `entry_reservation` — the catalog's own per-`(artifact, prefix)` high-water mark. Moved.
//!   It is a *second* copy of the committed frontmatter `entry_high_water_<PREFIX>` key, and
//!   moving only the frontmatter half leaves the allocator issuing ids under the old prefix.
//! - `entry_cite` — split by `origin`, because the two kinds are not the same kind of fact:
//!   - `origin='write'` rows come from `append_entry(cites=…)`. They are a human's assertion,
//!     nothing re-derives them, and `origin` sits outside the PK precisely so a later scan
//!     cannot clobber them (`entry_cite.rs:16-26`). **Re-pointed.**
//!   - `origin='scan'` rows are derived from prose by `link_scan`, which prunes and re-derives
//!     them per source on every write-mode pass. **Dropped, not re-pointed** — see below.
//!
//! **Why derived rows are DROPPED rather than rewritten**, which reads backwards until you
//! follow it through: rewriting them would assert edges the files on disk do not support. A
//! rekey moves the ledger's own ids; the prose in every *citing* file still says the old
//! token until someone repoints it. A rewritten scan row would claim those citations already
//! point at the new id. It would also be pointless — the next `link_scan(write=true)`
//! prunes by source and re-derives from the prose, silently reverting every rewritten row.
//! Dropping them makes the intermediate state honest: the citations genuinely are unresolved
//! until the prose sweep lands, and `doctor` says so instead of a stale row hiding it.

use crate::librarian::catalog::entry_cite;
use crate::librarian::catalog::{augmentation, Catalog};
use crate::librarian::tools::LibrarianRecoverableError;
use anyhow::Result;
use regex::Regex;
use rusqlite::{params, OptionalExtension};
use serde_json::Value;

/// Whether a rekey reports what it would do, or does it.
///
/// **A preview cannot be "run it and roll back".** `rekey_body` calls `fs::write`, and the
/// filesystem is not inside the transaction — a rollback would leave the markdown rewritten
/// with the catalog reverted, which is worse than either outcome alone. Nor is it a separate
/// counting function: two implementations of "what this rekey does" drift, and the preview is
/// precisely the one nobody notices has gone wrong. One code path, one flag.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RekeyMode {
    /// Compute the full report and write nothing — no file, no commit.
    Preview,
    /// Apply it.
    Apply,
}

/// What a rekey moved. Counted separately because they are different kinds of fact —
/// a dropped derived row is not a loss, a re-pointed durable one is a migration.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, serde::Serialize)]
pub struct RekeyReport {
    /// `origin='write'` rows where this ledger is the CITER, re-pointed to the new `src_local`.
    pub durable_outbound_repointed: usize,
    /// `origin='write'` rows where this ledger is the CITED, re-pointed to the new `dst_ref`.
    pub durable_inbound_repointed: usize,
    /// `origin='scan'` rows dropped for re-derivation by the next write-mode `link_scan`.
    pub derived_rows_dropped: usize,
    /// Durable rows whose re-point was refused because the destination key already held the
    /// same edge, and which were therefore dropped as duplicates rather than left stranded.
    /// Non-zero is unusual and worth reporting to the caller, not an error.
    pub duplicates_merged: usize,
    /// Whether an `entry_reservation` row existed and moved. `false` is normal, not a failure:
    /// a params-backed ledger never allocates through `allocate_entry_id` and so has no row.
    pub reservation_moved: bool,
    /// Entry ids rewritten inside the augmentation's `entry_collection` array.
    pub params_ids_repointed: usize,
    /// `pattern` strings in `params_schema` retargeted from the old prefix to the new one.
    /// **Zero alongside a non-zero `params_ids_repointed` is not automatically wrong** — a
    /// ledger may pin no id pattern at all — but it is the shape that would ship a schema
    /// rejecting every id, which is why the validation below is not optional.
    pub schema_patterns_repointed: usize,
    /// Whether the augmentation's `prompt` text mentioned the old prefix and was rewritten.
    pub prompt_rewritten: bool,
    /// Body lines whose text changed — defining headings, index rows and prose self-citations    /// together, because one fence-aware pass handles all three and splitting the count would
    /// invite the reader to treat a heading and a mention as different kinds of edit. They are
    /// not: `link_scan` binds a citable token to a `## <ID> — <title>` heading, and everything
    /// else on the page is a citation of it.
    pub body_lines_rewritten: usize,
    /// Frontmatter lines rewritten: this ledger's own member of `entry_prefix`, and the key of
    /// its committed `entry_high_water_<PREFIX>`. Both are the allocator's inputs, so a rekey
    /// that moved the body without them left the ledger declaring the old prefix under
    /// headings that define the new one.
    pub frontmatter_lines_rewritten: usize,
    /// Whether the COMMITTED sidecar under `docs/augmentations/` was republished. `false` is
    /// the normal case for a ledger that declares none — but `false` on a ledger that DOES
    /// declare one means the two halves have parted, which is why the apply path refuses
    /// rather than reporting it.
    pub sidecar_republished: bool,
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

/// Delete a durable row whose re-point was refused because the destination key already
/// holds the same edge. Returns rows removed.
///
/// **This is the cleanup `graft` does not need and a rekey does.** `graft::repoint_history`
/// also re-points with `UPDATE OR IGNORE`, and it can leave the ignored row where it lies
/// because its caller's final `DELETE FROM artifact` cascades the leftover away
/// (`graft.rs:112-120`). A rekey deletes no artifact, so the same idiom would strand a row
/// keyed to a token the ledger no longer defines — which is exactly `doctor`'s
/// `entry_without_definition`, the state `rekey_prefix` exists to repair. Borrowing the
/// statement without borrowing what made it safe is how this feature would have inflicted
/// its own bug.
///
/// Dropping is lossless here and that is why it is a delete rather than a refusal: the
/// destination row asserts the same `(citer, cited, rel)` fact under the new token, so the
/// source row is a duplicate of a fact already recorded, not a second fact.
fn drop_superseded(
    tx: &rusqlite::Transaction<'_>,
    src_slug: &str,
    src_local: &str,
    dst_ref: &str,
    rel: &str,
) -> Result<usize> {
    Ok(tx.execute(
        "DELETE FROM entry_cite WHERE src_slug=?1 AND src_local=?2 AND dst_ref=?3 AND rel=?4",
        params![src_slug, src_local, dst_ref, rel],
    )?)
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

/// Move the augmentation's half of the namespace: the `entry_collection` row ids, the
/// `params_schema` id pattern, and the `prompt` text — in the caller's transaction.
///
/// **Why this cannot be a separate call from the row work, and why the schema cannot be a
/// separate call from the ids.** `params_schema` is validated against the MERGED params
/// (`augment.rs:36-52` `validate_merged_against_schema`), so a ledger pinning
/// `pattern: ^T-\d+$` refuses `SRI-1` on the first row written. Ids and schema are therefore
/// not two steps that happen to be adjacent; either both move or neither can. This is not a
/// deduction — it is the recorded experience of `d3282868`, the one time this was done by
/// hand: *"Schema is validated against the merged params, so schema and ids had to move in
/// one atomic call."*
///
/// **The validation at the end is a safety net over this function's own pattern rewriting,
/// not a formality.** Recognising which schema strings constrain an id is a heuristic — the
/// canonical `^<prefix>-\d+$` is recognised, and a hand-rolled equivalent
/// (`^(T)-[0-9]+$`, say) is not. Left there, an unrecognised pattern would ship a schema
/// that rejects every id in the ledger, and nothing would notice until the next
/// `append_entry` failed for reasons pointing nowhere near this rekey. Validating the new
/// params against the new schema converts that silent trap into a refusal at the moment of
/// the rekey, which is the only moment anyone has the context to act on it.
fn rekey_augmentation(
    tx: &rusqlite::Transaction<'_>,
    artifact_id: &str,
    from_prefix: &str,
    to_prefix: &str,
    own_slug: Option<&str>,
    own_key: Option<&str>,
    report: &mut RekeyReport,
) -> Result<()> {
    let Some(row) = augmentation::get_by_conn(tx, artifact_id)? else {
        return Ok(());
    };

    // --- 1. Entry ids in the declared collection.
    let mut params: Value = serde_json::from_str(&row.params).map_err(|e| {
        LibrarianRecoverableError::new(format!(
            "rekey_prefix: `{artifact_id}`'s stored params are not valid JSON: {e}"
        ))
    })?;
    if let Some(coll) = row.entry_collection.as_deref() {
        if let Some(arr) = params.get_mut(coll).and_then(|v| v.as_array_mut()) {
            for entry in arr.iter_mut() {
                let Some(id) = entry.get("id").and_then(|v| v.as_str()) else {
                    continue;
                };
                let Some(new_id) = retarget_token(id, from_prefix, to_prefix) else {
                    continue;
                };
                entry["id"] = Value::String(new_id);
                report.params_ids_repointed += 1;
            }
        }
    }

    // --- 2. The id pattern in `params_schema`.
    let mut schema: Option<Value> = match row.params_schema.as_deref() {
        Some(text) => Some(serde_json::from_str(text).map_err(|e| {
            LibrarianRecoverableError::new(format!(
                "rekey_prefix: `{artifact_id}`'s stored params_schema is not valid JSON: {e}"
            ))
        })?),
        None => None,
    };
    if let Some(s) = schema.as_mut() {
        report.schema_patterns_repointed += retarget_patterns(s, from_prefix, to_prefix);
    }

    // --- 3. The augmentation prompt, which teaches the entry shape by quoting it.
    let new_prompt = retarget_prose(&row.prompt, from_prefix, to_prefix, own_slug, own_key)?;
    report.prompt_rewritten = new_prompt != row.prompt;

    // --- 4. The safety net. See this function's doc comment: pattern recognition is a
    // heuristic, and the cost of a miss is a ledger that refuses its own ids at some later
    // `append_entry`, far from anything naming this rekey.
    if let Some(s) = schema.as_ref() {
        crate::librarian::tools::schema_validate::validate(s, &params).map_err(|e| {
            LibrarianRecoverableError::with_hint(
                format!(
                    "rekey_prefix: the rewritten ids violate `{artifact_id}`'s params_schema: {e}"
                ),
                format!(
                    "The schema pins the old namespace in a form this rekey does not \
                     recognise — only the canonical `^{from_prefix}-\\d+$` is retargeted \
                     automatically. Nothing has been written. Update the pattern to accept \
                     `{to_prefix}` and re-run, so the ids and the schema still move in one \
                     transaction."
                ),
            )
        })?;
    }

    tx.execute(
        "UPDATE artifact_augmentation
            SET params=?1, params_schema=?2, prompt=?3,
                updated_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now')
          WHERE artifact_id=?4",
        params![
            params.to_string(),
            schema.as_ref().map(|s| s.to_string()),
            new_prompt,
            artifact_id
        ],
    )?;
    Ok(())
}

/// Move the namespace through the ledger's markdown: defining headings, index rows and prose
/// self-citations, in one fence-aware pass, written before the caller commits.
///
/// **Writing the file inside the transaction is the established shape here, not an
/// improvisation** — `allocate_entry_id` (`augmentation.rs:1495-1510`) writes frontmatter
/// before `tx.commit()` for the same reason: a failed file write must roll the catalog back,
/// or the two disagree and nothing notices.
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
#[allow(clippy::too_many_arguments)] // one transaction's worth of context; a struct would only rename it
fn rekey_body(
    tx: &rusqlite::Transaction<'_>,
    roots: &[std::path::PathBuf],
    artifact_id: &str,
    from_prefix: &str,
    to_prefix: &str,
    own_slug: Option<&str>,
    own_key: Option<&str>,
    mode: RekeyMode,
    report: &mut RekeyReport,
) -> Result<()> {
    let abs_path: Option<String> = tx
        .query_row(
            "SELECT abs_path FROM artifact WHERE id=?1",
            [artifact_id],
            |r| r.get(0),
        )
        .optional()?;
    let Some(abs_path) = abs_path else {
        return Ok(());
    };

    // The write door's refusal BEFORE the read (`ReadDoor::text_for_write`). A refusal fails the
    // call, as the write door did when it refused the body WRITE; an unreadable file is handled
    // below.
    let text = match crate::librarian::read_door::ReadDoor::new(roots.to_vec())
        .text_for_write(std::path::Path::new(&abs_path))
    {
        Ok(t) => t,
        Err(crate::librarian::read_door::ReadError::Refused(e)) => return Err(e),
        Err(e) => {
            // Nothing in params moved, so nothing on disk has to stay in step with the
            // catalog: an unreadable file is `doctor`'s `missing_file` to report, not a
            // reason to refuse a citation-only rekey.
            if report.params_ids_repointed == 0 {
                return Ok(());
            }
            return Err(LibrarianRecoverableError::with_hint(
                format!("rekey_prefix: cannot read `{abs_path}` to move its headings: {e}"),
                "This ledger's params ids were rewritten earlier in this same transaction. \
                 Letting the body keep the old headings would leave every params row \
                 anchoring an id the body no longer defines — `doctor`'s \
                 `entry_without_definition`, one per entry, which the bug this feature \
                 exists for calls trading one finding for seventeen. Nothing has been \
                 written."
                    .to_string(),
            ));
        }
    };

    let (frontmatter, body) = crate::librarian::frontmatter::parse(&text)?;

    // Refused in `Preview` as well — the check precedes the mode test below. The catalog
    // reservation refusal cannot see this case on a fresh clone, which holds no reservation.
    if let Some(fm) = frontmatter.as_ref() {
        let declares_target = augmentation::raw_declared_prefixes(Some(fm))
            .iter()
            .any(|p| p == to_prefix)
            || fm
                .extra
                .contains_key(&augmentation::entry_high_water_key(to_prefix));
        if declares_target {
            return Err(LibrarianRecoverableError::with_hint(
                format!("rekey_prefix: `{abs_path}` already declares `{to_prefix}`"),
                "Moving its declaration onto a prefix it already lists would name the prefix \
                 twice and merge two counters into one. Pick a target this ledger does not \
                 declare. Nothing has been written."
                    .to_string(),
            ));
        }
    }

    if !crate::util::markdown_fence::fences_balanced(body.lines()) {
        return Err(LibrarianRecoverableError::with_hint(
            format!("rekey_prefix: `{abs_path}` leaves a code fence unclosed"),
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
            let rewritten = retarget_prose(line, from_prefix, to_prefix, own_slug, own_key)?;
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

    let (with_frontmatter, fm_changed) = rekey_frontmatter(&text, from_prefix, to_prefix);
    report.frontmatter_lines_rewritten = fm_changed;

    if (report.body_lines_rewritten == 0 && fm_changed == 0) || mode == RekeyMode::Preview {
        return Ok(());
    }

    // `replace_body` preserves the frontmatter block byte-for-byte — here the block
    // `rekey_frontmatter` just rewrote — and returns `None` when there is none to preserve,
    // in which case the body IS the document.
    let new_doc = if frontmatter.is_some() {
        crate::librarian::frontmatter::replace_body(&with_frontmatter, &out).ok_or_else(|| {
            LibrarianRecoverableError::new(format!(
                "rekey_prefix: `{abs_path}` parsed as having frontmatter but its block could \
                 not be preserved"
            ))
        })?
    } else {
        out
    };
    // `abs_path` is the catalog's: a row can be an in-root link to a file outside the repository,
    // and a plain write follows it. `write_catalogued_file` refuses a link; past the refusals
    // above so a preview and a no-op never fail on it, and inside the transaction so a refusal
    // rolls the params rewrite back with it.
    crate::librarian::util::write_catalogued_file(roots, std::path::Path::new(&abs_path), new_doc)?;
    Ok(())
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

/// The key of the document at `abs_path`: its path below the git root run through
/// [`key_of`](crate::librarian::identity::key::key_of). `None` when the file lies in no
/// repository or its name is not a canonical key, so no `[[key]]` form names it.
fn key_of_document(abs_path: &str) -> Option<String> {
    let path = std::path::Path::new(abs_path);
    let root = crate::librarian::current_project::lookup_git_root(path)?;
    let rel = path.strip_prefix(root).ok()?;
    crate::librarian::identity::key::key_of(&rel.to_string_lossy())
        .ok()
        .map(|key| key.as_str().to_string())
}

/// The documents, other than the ledger, that cite one of its `<from_prefix>-N` entries in
/// grammar text, each named by [`document_label`](crate::librarian::catalog::dual_write::document_label).
///
/// A candidate is a document with an inbound `origin = 'write'` row naming the old prefix. It is
/// a citer when its text, read through the read door, holds a `[[ledger_key:<from>-N]]` citation
/// (`Reference::Entry`, qualified by a repository or not). A rekey moves ids and the ledger's own
/// prose, never another document's text, so a grammar citation in a citer would keep naming an
/// entry the ledger no longer defines.
///
/// Fails closed: a candidate whose file the door refuses, or that cannot be read, is a citer.
/// `roots` are taken before `tx` opened; the door is never rebuilt from the catalog inside it.
/// A row whose slug no catalogued document carries names no file to read and is not a candidate.
fn grammar_citers_of(
    tx: &rusqlite::Transaction<'_>,
    roots: &[std::path::PathBuf],
    ledger_slug: &str,
    ledger_key: &str,
    from_prefix: &str,
) -> Result<Vec<String>> {
    let mut stmt = tx.prepare(
        "SELECT DISTINCT a.abs_path FROM entry_cite c JOIN artifact a ON a.slug = c.src_slug \
         WHERE c.origin = 'write' AND c.src_slug <> ?1 AND c.dst_ref LIKE ?2 \
         ORDER BY a.abs_path",
    )?;
    let pattern = format!("{ledger_slug}:{from_prefix}-%");
    let candidates: Vec<String> = stmt
        .query_map(params![ledger_slug, pattern], |r| r.get(0))?
        .collect::<std::result::Result<_, _>>()?;
    drop(stmt);

    let door = crate::librarian::read_door::ReadDoor::new(roots.to_vec());
    let mut labels = std::collections::BTreeSet::new();
    for abs_path in candidates {
        let path = std::path::Path::new(&abs_path);
        let cites_the_ledger = match door.text(path) {
            Ok(text) => crate::librarian::identity::grammar::extract(&text)
                .iter()
                .any(|c| {
                    matches!(
                        &c.reference,
                        crate::librarian::identity::grammar::Reference::Entry { key, token, .. }
                            if key.as_str() == ledger_key
                                && retarget_token(token, from_prefix, from_prefix).is_some()
                    )
                }),
            Err(_) => true,
        };
        if cites_the_ledger {
            labels.insert(crate::librarian::catalog::dual_write::document_label(path));
        }
    }
    Ok(labels.into_iter().collect())
}

/// Move every `<from_prefix>-N` entry id owned by `artifact_id` to `<to_prefix>-N`, across the
/// catalog tables keyed on it.
///
/// Runs in a single `IMMEDIATE` transaction: either the whole rekey lands or none of it does,
/// so a mid-rekey failure can never leave half the citations pointing at a token the ledger
/// no longer defines.
pub fn rekey_prefix_rows(
    cat: &mut Catalog,
    artifact_id: &str,
    from_prefix: &str,
    to_prefix: &str,
    mode: RekeyMode,
) -> Result<RekeyReport> {
    if from_prefix == to_prefix {
        return Err(LibrarianRecoverableError::new(
            "rekey_prefix: `from` and `to` are the same prefix — nothing to move",
        ));
    }
    // The target must be FREE — this ledger's schema text said so and nothing checked it.
    // Before the transaction, so `Preview` reports the collision too rather than a clean plan.
    let own_path: Option<String> = cat
        .conn
        .query_row(
            "SELECT abs_path FROM artifact WHERE id=?1",
            [artifact_id],
            |r| r.get(0),
        )
        .optional()?;
    if let Some(p) = own_path.as_deref() {
        augmentation::refuse_taken_prefixes(
            &cat.conn,
            std::path::Path::new(p),
            &[to_prefix.to_string()],
        )?;
    }
    // The name the ledger's own grammar citations carry (`[[key:F-3]]`); `None` for a ledger no
    // key names, which cannot be cited in the grammar at all.
    let ledger_key: Option<String> = own_path.as_deref().and_then(key_of_document);

    let roots = cat.write_roots();
    // The sidecar publication after the commit would be refused for a declared path that is a
    // link or leaves the repository; ask first, in `Preview` too (an Ok preview promises the
    // apply succeeds), so the refusal comes with nothing rewritten and no half-committed rekey.
    crate::librarian::augmentation_sidecar::preflight_write_through(cat, artifact_id)?;
    let tx = cat
        .conn
        .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
    let mut report = RekeyReport::default();

    // A ledger with no slug has no entry-grain citations at all — `entry_cite` is keyed on
    // the slug, and `ensure_slug` mints one lazily on the first `append_entry(cites=…)`.
    // Its reservation row still has to move, so this is a skip and not an early return.
    let slug: Option<String> = tx
        .query_row(
            "SELECT slug FROM artifact WHERE id=?1",
            [artifact_id],
            |r| r.get(0),
        )
        .optional()?
        .flatten();

    // Another document's `**Cites:**` text is not this rekey's to rewrite, so while one cites an
    // entry under the old prefix the rekey refuses. Before any write below and in `Preview` as
    // in `Apply`: dropping `tx` on the way out rolls back, and an Ok preview stays a promise.
    if let (Some(slug), Some(key)) = (slug.as_deref(), ledger_key.as_deref()) {
        let citers = grammar_citers_of(&tx, &roots, slug, key, from_prefix)?;
        if !citers.is_empty() {
            return Err(LibrarianRecoverableError::with_hint(
                format!(
                    "rekey_prefix: grammar citations of this ledger's `{from_prefix}` entries remain in {}",
                    citers.join(", ")
                ),
                format!(
                    "Each of those documents holds a `**Cites:**` citation of an entry that \
                     `{from_prefix}` names; a rekey moves this ledger's ids and its own text, not \
                     theirs. Rewrite that text first, then run the rekey again. Nothing has been \
                     written."
                ),
            ));
        }
    }

    if let Some(slug) = slug.as_deref() {
        // --- Outbound: this ledger is the CITER, and the token sits in `src_local`.
        let mut stmt =
            tx.prepare("SELECT src_local, dst_ref, rel, origin FROM entry_cite WHERE src_slug=?1")?;
        let outbound: Vec<(String, String, String, String)> = stmt
            .query_map([&slug], |r| {
                Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?))
            })?
            .collect::<std::result::Result<_, _>>()?;
        drop(stmt);

        for (src_local, dst_ref, rel, origin) in outbound {
            // `None` means a different namespace in the same ledger (`W-4` under a rekey of
            // `F`). Leaving it alone is the whole reason this is a per-token check rather
            // than a `LIKE 'F%'` sweep.
            let Some(new_local) = retarget_token(&src_local, from_prefix, to_prefix) else {
                continue;
            };
            if origin == entry_cite::ORIGIN_SCAN {
                report.derived_rows_dropped += tx.execute(
                    "DELETE FROM entry_cite \
                     WHERE src_slug=?1 AND src_local=?2 AND dst_ref=?3 AND rel=?4",
                    params![slug, src_local, dst_ref, rel],
                )?;
                continue;
            }
            let moved = tx.execute(
                "UPDATE OR IGNORE entry_cite SET src_local=?1 \
                 WHERE src_slug=?2 AND src_local=?3 AND dst_ref=?4 AND rel=?5",
                params![new_local, slug, src_local, dst_ref, rel],
            )?;
            report.durable_outbound_repointed += moved;
            if moved == 0 {
                report.duplicates_merged += drop_superseded(&tx, slug, &src_local, &dst_ref, &rel)?;
            }
        }

        // --- Inbound: someone else is the citer, and the token is PACKED into `dst_ref` as
        // `<slug>:<local>`. Same rekey, different column and different string surgery — which
        // is why this cannot be one query over both directions.
        let mut stmt = tx.prepare(
            "SELECT src_slug, src_local, dst_ref, rel, origin FROM entry_cite WHERE dst_ref LIKE ?1",
        )?;
        let pattern = format!("{slug}:{from_prefix}-%");
        let inbound: Vec<(String, String, String, String, String)> = stmt
            .query_map([&pattern], |r| {
                Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?))
            })?
            .collect::<std::result::Result<_, _>>()?;
        drop(stmt);

        for (src_slug, src_local, dst_ref, rel, origin) in inbound {
            // Re-derive rather than trusting the LIKE: `_` is a single-character wildcard in
            // SQL LIKE, so the pattern above is a prefilter and never the predicate.
            let Some(local) = dst_ref.strip_prefix(&format!("{slug}:")) else {
                continue;
            };
            let Some(new_local) = retarget_token(local, from_prefix, to_prefix) else {
                continue;
            };
            if origin == entry_cite::ORIGIN_SCAN {
                report.derived_rows_dropped += tx.execute(
                    "DELETE FROM entry_cite \
                     WHERE src_slug=?1 AND src_local=?2 AND dst_ref=?3 AND rel=?4",
                    params![src_slug, src_local, dst_ref, rel],
                )?;
                continue;
            }
            let moved = tx.execute(
                "UPDATE OR IGNORE entry_cite SET dst_ref=?1 \
                 WHERE src_slug=?2 AND src_local=?3 AND dst_ref=?4 AND rel=?5",
                params![
                    format!("{slug}:{new_local}"),
                    src_slug,
                    src_local,
                    dst_ref,
                    rel
                ],
            )?;
            report.durable_inbound_repointed += moved;
            if moved == 0 {
                report.duplicates_merged +=
                    drop_superseded(&tx, &src_slug, &src_local, &dst_ref, &rel)?;
            }
        }
    }

    // --- The catalog's own high-water mark. Two independent things are going on here.
    //
    // `AND prefix=?3` is load-bearing: the PK is `(artifact_id, prefix)` and a ledger may own
    // two namespaces at once (`session-log-bug-fix-work-stream` holds `F` and `W`), so an
    // unqualified UPDATE drags the untouched one along.
    //
    // The destination check is what makes that predicate TESTABLE, and it is a real guard in
    // its own right. Written as `UPDATE OR IGNORE`, a rekey onto an already-occupied prefix
    // silently discards the destination's high-water mark — and, worse, the `OR IGNORE` then
    // absorbs the missing-predicate bug too: the first row moves, the second collides and is
    // dropped, and the end state is byte-identical to the correct one. Measured 2026-09-17 by
    // mutation: `AND prefix=?3` -> `AND ?3=?3` SURVIVED an 8-test suite under `OR IGNORE`, and
    // KILLS once the refusal below replaces it. `graft` meets the same collision and merges by
    // MAX (`graft.rs:179-189`), which is right for a merge and wrong here — a rekey that
    // silently folded two counters could re-issue a live id.
    let occupied: bool = tx
        .query_row(
            "SELECT 1 FROM entry_reservation WHERE artifact_id=?1 AND prefix=?2",
            params![artifact_id, to_prefix],
            |_| Ok(()),
        )
        .optional()?
        .is_some();
    if occupied {
        return Err(LibrarianRecoverableError::with_hint(
            format!(
                "rekey_prefix: `{artifact_id}` already holds an entry reservation for `{to_prefix}`"
            ),
            format!(
                "Moving `{from_prefix}` onto it would discard one of the two high-water marks, \
                 and the allocator would then re-issue ids that are already live. Pick a free \
                 prefix, or rekey `{to_prefix}` out of the way first."
            ),
        ));
    }
    report.reservation_moved = tx.execute(
        "UPDATE entry_reservation SET prefix=?1 WHERE artifact_id=?2 AND prefix=?3",
        params![to_prefix, artifact_id, from_prefix],
    )? > 0;

    rekey_augmentation(
        &tx,
        artifact_id,
        from_prefix,
        to_prefix,
        slug.as_deref(),
        ledger_key.as_deref(),
        &mut report,
    )?;
    rekey_body(
        &tx,
        &roots,
        artifact_id,
        from_prefix,
        to_prefix,
        slug.as_deref(),
        ledger_key.as_deref(),
        mode,
        &mut report,
    )?;

    // Preview drops the transaction unread. Every refusal above has already fired, so a
    // preview that returns Ok is a statement that the apply would too — which is the only
    // thing that makes a dry run worth reading. Bounded, and the bound is stated: the sidecar
    // preflight at the top runs in both modes, but the door that guards the ledger's own BODY
    // rewrite (`write_catalogued_file` inside `rekey_body`) is skipped in a preview, so an Ok
    // preview does NOT promise the apply clears a body refusal (a ledger below a link out of its
    // repo).
    if mode == RekeyMode::Apply {
        tx.commit()?;
    } else {
        return Ok(report);
    }

    // --- The COMMITTED projection of the augmentation row, published AFTER the commit.
    //
    // The catalog is machine-local and gitignored; the sidecar under `docs/augmentations/` is
    // what travels in git, and `reindex` re-attaches a declared shape from it. A rekey that
    // moved only the row is correct on the machine that ran it and reverts on every other —
    // restoring the old `pattern` over ids that have all moved, then failing at some later
    // `append_entry` naming a pattern nobody there changed. Shipped that way and repaired by
    // hand once:
    // `docs/issues/archive/2026-09-17-rekey-prefix-leaves-the-committed-augmentation-sidecar-on-the-old-shape.md`.
    //
    // `write_through` is the mechanism `doc(action="augment")` already uses and was built for
    // this exact hazard — its own worked example is a `params_schema` edit that reported
    // success while the committed YAML kept the superseded shape. Reusing it rather than
    // adding a second publisher is the point: it never CREATES a sidecar (a rekey must not
    // start committing files a repo never asked for), it byte-compares so an unchanged shape
    // leaves the file and its mtime alone, and `Authored::Only` makes it refuse to republish a
    // field this call did not author — which is what stops a stale row overwriting a correct
    // committed value on some OTHER field.
    //
    // **After the commit, not inside it, and the cost is real**: `write_through` needs a
    // `&Catalog` and the transaction holds that borrow. So a failure here leaves the catalog
    // moved and the file not — the harmful state its doc comment names. That is why the error
    // below says so explicitly rather than reporting a generic write failure: the reader has
    // to know the halves have parted, and which one is ahead.
    let published = crate::librarian::augmentation_sidecar::write_through(
        cat,
        artifact_id,
        crate::librarian::augmentation_sidecar::Authored::Only(&["params_schema", "prompt"]),
    )
    .map_err(|e| {
        LibrarianRecoverableError::with_hint(
            format!("rekey_prefix: the catalog moved but its committed sidecar did not: {e}"),
            "The rekey itself is COMMITTED — ids, schema and body have all moved. Only the \
             sidecar under `docs/augmentations/` is behind, which matters on other machines \
             because `reindex` re-attaches the declared shape from it. If the error above says \
             the sidecar path is a symbolic link or leaves the repository, fix THAT first (the \
             file behind a link is not yours to delete). For an ordinary stale file, remove it \
             and republish with librarian(action=\"doctor\", fix=\"export_augmentations\"); that \
             fix creates rather than refreshes."
                .to_string(),
        )
    })?;
    if !published.refused.is_empty() {
        return Err(LibrarianRecoverableError::with_hint(
            format!(
                "rekey_prefix: the catalog moved, and the committed sidecar disagrees on {:?} — \
                 fields this rekey did not author, so it will not publish over them",
                published.refused
            ),
            "Which side is right is not decidable here; that is `sidecar_shape_drift`'s \
             position. Reconcile those fields, then republish the sidecar."
                .to_string(),
        ));
    }
    report.sidecar_republished = published.written.is_some();
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::librarian::catalog::artifact::TestArtifactRowBuilder;
    use crate::librarian::catalog::entry_cite::{self, EntryCiteRow, ORIGIN_SCAN};
    use crate::librarian::catalog::Catalog;

    fn art(cat: &Catalog, id: &str, path: &str, slug: &str) {
        let row = TestArtifactRowBuilder::new(id)
            .with_abs_path(path)
            .with_kind("tracker")
            .build();
        crate::librarian::catalog::artifact::upsert(cat, &row).unwrap();
        cat.conn
            .execute("UPDATE artifact SET slug=?1 WHERE id=?2", params![slug, id])
            .unwrap();
    }

    fn cite(cat: &Catalog, src_slug: &str, src_local: &str, dst_ref: &str, origin: &str) {
        entry_cite::insert_with(
            &cat.conn,
            &EntryCiteRow {
                src_slug: src_slug.into(),
                src_local: src_local.into(),
                dst_ref: dst_ref.into(),
                rel: "cites".into(),
                origin: origin.into(),
                created_at: 1,
            },
        )
        .unwrap();
    }

    fn reserve(cat: &Catalog, artifact_id: &str, prefix: &str, max_allocated: i64) {
        cat.conn
            .execute(
                "INSERT INTO entry_reservation (artifact_id, prefix, max_allocated, updated_at)
                 VALUES (?1, ?2, ?3, '2026-01-01T00:00:00.000Z')",
                params![artifact_id, prefix, max_allocated],
            )
            .unwrap();
    }

    fn locals(cat: &Catalog, slug: &str) -> Vec<String> {
        let mut stmt = cat
            .conn
            .prepare("SELECT src_local FROM entry_cite WHERE src_slug=?1 ORDER BY src_local")
            .unwrap();
        let v = stmt
            .query_map([slug], |r| r.get::<_, String>(0))
            .unwrap()
            .collect::<std::result::Result<Vec<_>, _>>()
            .unwrap();
        v
    }

    fn dsts(cat: &Catalog) -> Vec<String> {
        let mut stmt = cat
            .conn
            .prepare("SELECT dst_ref FROM entry_cite ORDER BY dst_ref")
            .unwrap();
        let v = stmt
            .query_map([], |r| r.get::<_, String>(0))
            .unwrap()
            .collect::<std::result::Result<Vec<_>, _>>()
            .unwrap();
        v
    }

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

    // ---- rekey_prefix_rows ----

    /// `tool-usage-patterns:T-19` is the real shape of this: a durable row written by
    /// `append_entry(cites=…)` that no scan will ever rebuild.
    #[test]
    fn a_durable_outbound_row_follows_the_entry_to_its_new_prefix() {
        let mut cat = Catalog::open_in_memory().unwrap();
        art(&cat, "led", "/repo/ledger.md", "my-ledger");
        cite(&cat, "my-ledger", "T-19", "4059035cf39e6aab", "write");

        let report = rekey_prefix_rows(&mut cat, "led", "T", "SRI", RekeyMode::Apply).unwrap();

        assert_eq!(report.durable_outbound_repointed, 1);
        assert_eq!(locals(&cat, "my-ledger"), vec!["SRI-19".to_string()]);
    }

    #[test]
    fn a_durable_inbound_row_is_repointed_at_the_new_token() {
        let mut cat = Catalog::open_in_memory().unwrap();
        art(&cat, "led", "/repo/ledger.md", "my-ledger");
        art(&cat, "other", "/repo/other.md", "other-log");
        cite(&cat, "other-log", "F-3", "my-ledger:T-7", "write");

        let report = rekey_prefix_rows(&mut cat, "led", "T", "SRI", RekeyMode::Apply).unwrap();

        assert_eq!(report.durable_inbound_repointed, 1);
        assert_eq!(dsts(&cat), vec!["my-ledger:SRI-7".to_string()]);
    }
    /// A durable citation that collides on re-point must be DROPPED, not left behind.
    ///
    /// `graft` re-points with the same `UPDATE OR IGNORE` and can safely leave the ignored
    /// row, because its caller's `DELETE FROM artifact` cascades it away. A rekey deletes
    /// nothing. Leaving it would strand `my-ledger:T-5` — a citation keyed to a token the
    /// ledger no longer defines — which is `doctor`'s `entry_without_definition`, the exact
    /// state this whole feature exists to repair.
    ///
    /// The fixture's load-bearing detail is that BOTH `T-5` and `SRI-5` cite the same target,
    /// so the re-point genuinely collides on the PK `(src_slug, src_local, dst_ref, rel)`.
    /// Point them at different targets and there is no collision, the `OR IGNORE` never
    /// fires, and this test passes while guarding nothing.
    #[test]
    fn a_durable_row_that_collides_on_repoint_is_dropped_not_stranded() {
        let mut cat = Catalog::open_in_memory().unwrap();
        art(&cat, "led", "/repo/ledger.md", "my-ledger");
        cite(&cat, "my-ledger", "T-5", "abcdef0123456789", "write");
        cite(&cat, "my-ledger", "SRI-5", "abcdef0123456789", "write");

        let report = rekey_prefix_rows(&mut cat, "led", "T", "SRI", RekeyMode::Apply).unwrap();

        assert_eq!(report.duplicates_merged, 1);
        assert_eq!(report.durable_outbound_repointed, 0, "the move was refused");
        assert_eq!(
            locals(&cat, "my-ledger"),
            vec!["SRI-5".to_string()],
            "no row may survive under the old token — that is entry_without_definition"
        );
    }

    /// Derived rows are DROPPED, never rewritten. A rewritten scan row would assert that the
    /// citing prose already says the new token — which it does not until the sweep lands —
    /// and the next `link_scan(write=true)` would revert it anyway.
    #[test]
    fn derived_rows_are_dropped_rather_than_rewritten() {
        let mut cat = Catalog::open_in_memory().unwrap();
        art(&cat, "led", "/repo/ledger.md", "my-ledger");
        art(&cat, "other", "/repo/other.md", "other-log");
        cite(&cat, "my-ledger", "T-3", "abcdef0123456789", ORIGIN_SCAN);
        cite(&cat, "other-log", "F-1", "my-ledger:T-3", ORIGIN_SCAN);

        let report = rekey_prefix_rows(&mut cat, "led", "T", "SRI", RekeyMode::Apply).unwrap();

        assert_eq!(report.derived_rows_dropped, 2);
        assert_eq!(report.durable_outbound_repointed, 0);
        assert_eq!(report.durable_inbound_repointed, 0);
        assert!(
            dsts(&cat).is_empty(),
            "derived rows must be gone, not renamed — link_scan re-derives them from prose"
        );
    }

    /// The real target of the motivating repair has no `entry_reservation` row at all: it is
    /// params-backed, so it allocates through `augmentation::append_entry`, which persists its
    /// high-water mark nowhere but the params array. Erroring here would block the one case
    /// this feature exists for.
    ///
    /// **The durable row is what makes this test non-vacuous, and it is the point of the
    /// fixture.** `assert!(!reservation_moved)` is an absence assertion, monotone under
    /// removal — a `rekey_prefix_rows` that did nothing at all satisfies it, and this test
    /// passed against exactly that stub before the implementation landed. The paired positive
    /// is what distinguishes "ran, found no reservation row" from "never ran". Delete the
    /// citation and its assertion and the test keeps passing while guarding nothing.
    #[test]
    fn a_ledger_with_no_reservation_row_is_not_an_error() {
        let mut cat = Catalog::open_in_memory().unwrap();
        art(&cat, "led", "/repo/ledger.md", "my-ledger");
        cite(&cat, "my-ledger", "T-4", "abcdef0123456789", "write");

        let report = rekey_prefix_rows(&mut cat, "led", "T", "SRI", RekeyMode::Apply).unwrap();

        assert_eq!(
            report.durable_outbound_repointed, 1,
            "the rekey must have run — without this the absence assertion below is vacuous"
        );
        assert!(!report.reservation_moved);
    }

    /// `session-log-bug-fix-work-stream` really holds `F:172` and `W:144` — the PK is
    /// `(artifact_id, prefix)`, so a reservation UPDATE that forgets `AND prefix = ?` would
    /// drag the untouched namespace along. This is the test that catches that.
    #[test]
    fn rekeying_one_prefix_leaves_the_ledgers_other_prefix_untouched() {
        let mut cat = Catalog::open_in_memory().unwrap();
        art(&cat, "led", "/repo/session-log.md", "session-log");
        reserve(&cat, "led", "F", 172);
        reserve(&cat, "led", "W", 144);
        cite(&cat, "session-log", "F-9", "abcdef0123456789", "write");
        cite(&cat, "session-log", "W-4", "abcdef0123456789", "write");

        let report = rekey_prefix_rows(&mut cat, "led", "F", "FRX", RekeyMode::Apply).unwrap();

        assert!(report.reservation_moved);
        assert_eq!(report.durable_outbound_repointed, 1, "only the F row moves");
        assert_eq!(
            locals(&cat, "session-log"),
            vec!["FRX-9".to_string(), "W-4".to_string()]
        );
        let w: i64 = cat
            .conn
            .query_row(
                "SELECT max_allocated FROM entry_reservation WHERE artifact_id='led' AND prefix='W'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(w, 144, "W's reservation must survive a rekey of F");
        let f: i64 = cat
            .conn
            .query_row(
                "SELECT max_allocated FROM entry_reservation WHERE artifact_id='led' AND prefix='FRX'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(
            f, 172,
            "F's high-water mark follows the prefix it belongs to"
        );
    }

    #[test]
    fn rekeying_a_prefix_onto_itself_is_refused() {
        let mut cat = Catalog::open_in_memory().unwrap();
        art(&cat, "led", "/repo/ledger.md", "my-ledger");

        let err = rekey_prefix_rows(&mut cat, "led", "T", "T", RekeyMode::Apply).unwrap_err();

        assert!(err.to_string().contains("same prefix"), "got: {err}");
    }

    /// `rekey_prefix` onto a prefix ANOTHER ledger owns is refused before anything moves —
    /// the third guarded site. Its schema already said the target "must be free" and nothing
    /// checked: the only refusal was a prefix this SAME ledger reserves. Refused in `Preview`
    /// too, so the dry run a caller is told to take first reports the collision instead of
    /// a clean plan.
    ///
    /// Load-bearing: real files in a temp repository, unlike this module's `/repo/…` paths —
    /// ownership is read from frontmatter on disk, so a fixture with no file would make the
    /// owner invisible and the refusal vacuous.
    #[test]
    fn rekeying_onto_a_prefix_another_ledger_owns_is_refused() {
        let tmp = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(tmp.path().join(".git")).unwrap();
        let owner = tmp.path().join("owner.md");
        let ledger = tmp.path().join("ledger.md");
        std::fs::write(&owner, "---\nentry_prefix: SRX\n---\n\n## SRX-1 — theirs\n").unwrap();
        std::fs::write(&ledger, "---\nentry_prefix: T\n---\n\n## T-1 — mine\n").unwrap();
        let mut cat = Catalog::open_in_memory().unwrap();
        art(&cat, "own", owner.to_str().unwrap(), "owner-slug");
        art(&cat, "led", ledger.to_str().unwrap(), "my-ledger");

        for mode in [RekeyMode::Preview, RekeyMode::Apply] {
            let err = rekey_prefix_rows(&mut cat, "led", "T", "SRX", mode).unwrap_err();
            assert!(
                err.to_string().contains("owner.md"),
                "must name the owner: {err}"
            );
        }
        assert!(
            std::fs::read_to_string(&ledger)
                .unwrap()
                .contains("## T-1 — mine"),
            "refused means the ledger's headings did not move"
        );
    }

    /// `rekey_prefix` onto a prefix the token grammar cannot express is refused, in `Preview`
    /// too — the rename that REPAIRS an uncitable ledger must not be able to create one. The
    /// target is free here, so the ownership refusal above cannot be what fires.
    #[test]
    fn rekeying_onto_an_uncitable_prefix_is_refused() {
        let tmp = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(tmp.path().join(".git")).unwrap();
        let ledger = tmp.path().join("ledger.md");
        std::fs::write(&ledger, "---\nentry_prefix: T\n---\n\n## T-1 — mine\n").unwrap();
        let mut cat = Catalog::open_in_memory().unwrap();
        art(&cat, "led", ledger.to_str().unwrap(), "my-ledger");

        for mode in [RekeyMode::Preview, RekeyMode::Apply] {
            let err = rekey_prefix_rows(&mut cat, "led", "T", "DCTX", mode).unwrap_err();
            assert!(err.to_string().contains("cannot be cited"), "got: {err}");
        }
        assert!(
            std::fs::read_to_string(&ledger)
                .unwrap()
                .contains("## T-1 — mine"),
            "refused means the ledger's headings did not move"
        );
        rekey_prefix_rows(&mut cat, "led", "T", "DCX", RekeyMode::Preview)
            .expect("a free three-letter target must preview cleanly");
    }

    /// A rekey onto a prefix this ledger already reserves would discard one of the two
    /// high-water marks and let the allocator re-issue live ids. `graft` merges by MAX in the
    /// same situation, which is right for a merge and wrong for a rename.
    ///
    /// This refusal is also what makes `AND prefix=?3` above testable at all — see that site's
    /// comment for the measured mutation it un-masks.
    #[test]
    fn rekeying_onto_a_prefix_this_ledger_already_reserves_is_refused() {
        let mut cat = Catalog::open_in_memory().unwrap();
        art(&cat, "led", "/repo/session-log.md", "session-log");
        reserve(&cat, "led", "F", 172);
        reserve(&cat, "led", "W", 144);

        let err = rekey_prefix_rows(&mut cat, "led", "F", "W", RekeyMode::Apply).unwrap_err();

        assert!(
            err.to_string()
                .contains("already holds an entry reservation"),
            "got: {err}"
        );
        let f: i64 = cat
            .conn
            .query_row(
                "SELECT max_allocated FROM entry_reservation WHERE artifact_id='led' AND prefix='F'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(f, 172, "the refusal must leave both counters intact");
    }
    // ---- augmentation: params ids, schema pattern, prompt ----

    /// Minimal augmentation row. `entry_collection` names the params array holding the rows
    /// whose `id` field is the citable token.
    fn aug(
        cat: &Catalog,
        artifact_id: &str,
        coll: Option<&str>,
        params: serde_json::Value,
        schema: Option<serde_json::Value>,
        prompt: &str,
    ) {
        let row = crate::librarian::catalog::augmentation::AugmentationRow {
            artifact_id: artifact_id.into(),
            prompt: prompt.into(),
            params: params.to_string(),
            last_refreshed_at: None,
            refresh_count: 0,
            created_at: "2026-01-01T00:00:00.000Z".into(),
            updated_at: "2026-01-01T00:00:00.000Z".into(),
            render_template: None,
            params_schema: schema.map(|s| s.to_string()),
            append_mode: false,
            history_cap: None,
            entry_collection: coll.map(|c| c.into()),
            refreshed_at_commit: None,
        };
        crate::librarian::catalog::augmentation::upsert(cat, &row).unwrap();
    }

    fn params_of(cat: &Catalog, artifact_id: &str) -> serde_json::Value {
        let row = crate::librarian::catalog::augmentation::get(cat, artifact_id)
            .unwrap()
            .unwrap();
        serde_json::from_str(&row.params).unwrap()
    }

    fn schema_of(cat: &Catalog, artifact_id: &str) -> serde_json::Value {
        let row = crate::librarian::catalog::augmentation::get(cat, artifact_id)
            .unwrap()
            .unwrap();
        serde_json::from_str(&row.params_schema.unwrap()).unwrap()
    }

    /// The canonical id pattern this corpus uses, in the exact stored form: read off the live
    /// `system-retrospective-improvements` augmentation, where it is `"^T-\\d+$"` in JSON.
    fn id_schema(prefix: &str) -> serde_json::Value {
        serde_json::json!({
            "type": "object",
            "properties": {
                "tasks": {
                    "type": "array",
                    "items": {
                        "type": "object",
                        "properties": { "id": { "type": "string", "pattern": format!("^{prefix}-\\d+$") } }
                    }
                }
            }
        })
    }

    #[test]
    fn params_entry_ids_move_with_the_prefix() {
        let mut cat = Catalog::open_in_memory().unwrap();
        let _l = led(&cat, "led", "my-ledger", LEDGER_DOC);
        aug(
            &cat,
            "led",
            Some("tasks"),
            serde_json::json!({"tasks": [{"id": "T-1", "task": "a"}, {"id": "T-2", "task": "b"}]}),
            Some(id_schema("T")),
            "keep the table",
        );

        let report = rekey_prefix_rows(&mut cat, "led", "T", "SRI", RekeyMode::Apply).unwrap();

        assert_eq!(report.params_ids_repointed, 2);
        let p = params_of(&cat, "led");
        assert_eq!(p["tasks"][0]["id"], "SRI-1");
        assert_eq!(p["tasks"][1]["id"], "SRI-2");
        assert_eq!(p["tasks"][0]["task"], "a", "sibling fields are untouched");
    }

    #[test]
    fn the_id_pattern_in_params_schema_moves_in_the_same_write() {
        let mut cat = Catalog::open_in_memory().unwrap();
        let _l = led(&cat, "led", "my-ledger", LEDGER_DOC);
        aug(
            &cat,
            "led",
            Some("tasks"),
            serde_json::json!({"tasks": [{"id": "T-1"}]}),
            Some(id_schema("T")),
            "p",
        );

        let report = rekey_prefix_rows(&mut cat, "led", "T", "SRI", RekeyMode::Apply).unwrap();

        assert_eq!(report.schema_patterns_repointed, 1);
        let s = schema_of(&cat, "led");
        assert_eq!(
            s["properties"]["tasks"]["items"]["properties"]["id"]["pattern"],
            "^SRI-\\d+$"
        );
    }

    /// **This is the atomicity requirement made executable**, and it is a claim about the
    /// domain rather than about this function's internals: the ids this rekey just wrote are
    /// rejected by the schema it replaced. So ids and schema are not two adjacent steps that
    /// could be split into two calls — either both move or the ledger is left refusing its
    /// own rows. `d3282868` learned this by hand; this pins it.
    #[test]
    fn the_new_ids_would_violate_the_old_schema_which_is_why_both_must_move_together() {
        let mut cat = Catalog::open_in_memory().unwrap();
        let _l = led(&cat, "led", "my-ledger", LEDGER_DOC);
        aug(
            &cat,
            "led",
            Some("tasks"),
            serde_json::json!({"tasks": [{"id": "T-1"}]}),
            Some(id_schema("T")),
            "p",
        );

        rekey_prefix_rows(&mut cat, "led", "T", "SRI", RekeyMode::Apply).unwrap();

        let new_params = params_of(&cat, "led");
        let err = crate::librarian::tools::schema_validate::validate(&id_schema("T"), &new_params)
            .unwrap_err();
        assert!(
            err.to_string().contains("pattern") || err.to_string().contains("SRI-1"),
            "the OLD schema must reject the NEW ids — that is the whole reason for one write; got: {err}"
        );
        crate::librarian::tools::schema_validate::validate(&id_schema("SRI"), &new_params)
            .expect("and the NEW schema must accept them");
    }

    /// The safety net over this function's own pattern-recognition heuristic. `^(T)-[0-9]+$`
    /// constrains the id exactly as the canonical form does and is not recognised by it. Left
    /// unrewritten, the ledger would ship a schema rejecting every one of its ids, and the
    /// failure would surface at some later `append_entry` pointing nowhere near this rekey.
    ///
    /// The fixture's load-bearing detail is that the pattern is *equivalent to* the canonical
    /// one but not *equal to* it. Replace it with `^T-\d+$` and the rewrite succeeds, the
    /// validation passes, and this test silently stops testing anything.
    #[test]
    fn a_schema_pattern_the_rewrite_cannot_reach_is_refused_rather_than_shipped_broken() {
        let mut cat = Catalog::open_in_memory().unwrap();
        art(&cat, "led", "/repo/ledger.md", "my-ledger");
        let hand_rolled = serde_json::json!({
            "type": "object",
            "properties": {
                "tasks": {
                    "type": "array",
                    "items": {
                        "type": "object",
                        "properties": { "id": { "type": "string", "pattern": "^(T)-[0-9]+$" } }
                    }
                }
            }
        });
        aug(
            &cat,
            "led",
            Some("tasks"),
            serde_json::json!({"tasks": [{"id": "T-1"}]}),
            Some(hand_rolled),
            "p",
        );

        let err = rekey_prefix_rows(&mut cat, "led", "T", "SRI", RekeyMode::Apply).unwrap_err();

        assert!(
            err.to_string().contains("params_schema"),
            "the refusal must name the schema as the thing that needs a human; got: {err}"
        );
        assert_eq!(
            params_of(&cat, "led")["tasks"][0]["id"],
            "T-1",
            "and the transaction must have rolled back — a refused rekey leaves nothing moved"
        );
    }

    #[test]
    fn the_prompt_text_follows_the_prefix() {
        let mut cat = Catalog::open_in_memory().unwrap();
        let _l = led(&cat, "led", "my-ledger", LEDGER_DOC);
        aug(
            &cat,
            "led",
            Some("tasks"),
            serde_json::json!({"tasks": [{"id": "T-1"}]}),
            Some(id_schema("T")),
            "every task keeps its own `## T-N — <title>` body section; see T-3 for the shape",
        );

        let report = rekey_prefix_rows(&mut cat, "led", "T", "SRI", RekeyMode::Apply).unwrap();

        assert!(report.prompt_rewritten);
        let row = crate::librarian::catalog::augmentation::get(&cat, "led")
            .unwrap()
            .unwrap();
        assert!(
            row.prompt.contains("## SRI-N —") && row.prompt.contains("see SRI-3"),
            "both the literal-N template form and a concrete id must move; got: {}",
            row.prompt
        );
        assert!(!row.prompt.contains("T-N"), "no old token may survive");
    }

    /// A ledger owning two namespaces must keep the one not being rekeyed. Same law as the
    /// `entry_reservation` case, one layer up.
    #[test]
    fn a_params_id_under_a_different_prefix_is_left_alone() {
        let mut cat = Catalog::open_in_memory().unwrap();
        let _l = led(&cat, "led", "my-ledger", LEDGER_DOC);
        aug(
            &cat,
            "led",
            Some("items"),
            serde_json::json!({"items": [{"id": "T-1"}, {"id": "W-4"}, {"id": "TX-2"}]}),
            None,
            "p",
        );

        let report = rekey_prefix_rows(&mut cat, "led", "T", "SRI", RekeyMode::Apply).unwrap();

        assert_eq!(report.params_ids_repointed, 1);
        let p = params_of(&cat, "led");
        assert_eq!(p["items"][0]["id"], "SRI-1");
        assert_eq!(p["items"][1]["id"], "W-4", "a different namespace");
        assert_eq!(p["items"][2]["id"], "TX-2", "shares a leading letter only");
    }

    #[test]
    fn a_ledger_with_no_augmentation_is_not_an_error() {
        let mut cat = Catalog::open_in_memory().unwrap();
        art(&cat, "led", "/repo/ledger.md", "my-ledger");
        cite(&cat, "my-ledger", "T-4", "abcdef0123456789", "write");

        let report = rekey_prefix_rows(&mut cat, "led", "T", "SRI", RekeyMode::Apply).unwrap();

        assert_eq!(
            report.durable_outbound_repointed, 1,
            "the rekey must have run — without this the absences below are vacuous"
        );
        assert_eq!(report.params_ids_repointed, 0);
        assert!(!report.prompt_rewritten);
    }
    // ---- body: headings, index rows, prose self-citations ----

    /// A ledger backed by a REAL file, because a body rewriter cannot be tested against a
    /// fabricated path. Holds its `TempDir` so the file outlives the call.
    struct Led {
        _dir: tempfile::TempDir,
        path: String,
    }

    fn led(cat: &Catalog, id: &str, slug: &str, doc: &str) -> Led {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("ledger.md");
        std::fs::write(&path, doc).unwrap();
        let path = path.to_string_lossy().into_owned();
        let row = TestArtifactRowBuilder::new(id)
            .with_abs_path(&path)
            .with_kind("tracker")
            .build();
        crate::librarian::catalog::artifact::upsert(cat, &row).unwrap();
        cat.conn
            .execute("UPDATE artifact SET slug=?1 WHERE id=?2", params![slug, id])
            .unwrap();
        Led { _dir: dir, path }
    }

    fn body_of(l: &Led) -> String {
        std::fs::read_to_string(&l.path).unwrap()
    }

    /// The body every params-bearing fixture gets. **A params test needs a real file on
    /// purpose, and that is the invariant showing up in the fixture rather than two
    /// conventions in one module:** once params ids move, the body must move with them or the
    /// ledger is left with rows anchoring ids it no longer defines, so `rekey_prefix_rows`
    /// refuses when it cannot read the file. A fixture with a fabricated path would be
    /// asserting against a state the code is designed to reject.
    const LEDGER_DOC: &str = "---\nkind: tracker\n---\n\n## T-1 — first\n\nbody\n";

    #[test]
    fn defining_headings_and_index_rows_and_prose_all_move_in_one_pass() {
        let mut cat = Catalog::open_in_memory().unwrap();
        let l = led(
            &cat,
            "led",
            "my-ledger",
            "---\nkind: tracker\n---\n\n# Title\n\n| ID | What |\n|---|---|\n| T-1 | first |\n\n## T-1 — first\n\nClosed by T-2, see also my-ledger:T-1.\n\n## T-2 — second\n\ntail\n",
        );

        let report = rekey_prefix_rows(&mut cat, "led", "T", "SRI", RekeyMode::Apply).unwrap();

        let out = body_of(&l);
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
        let mut cat = Catalog::open_in_memory().unwrap();
        let l = led(
            &cat,
            "led",
            "my-ledger",
            "---\nkind: tracker\n---\n\n## T-1 — real\n\n````markdown\nAn example teaching the syntax:\n\n```\n## T-9 — not a definition\n```\n\nstill inside: T-8\n````\n\nafter the fence: T-7\n",
        );

        rekey_prefix_rows(&mut cat, "led", "T", "SRI", RekeyMode::Apply).unwrap();

        let out = body_of(&l);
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
        let mut cat = Catalog::open_in_memory().unwrap();
        let l = led(
            &cat,
            "led",
            "my-ledger",
            "---\nkind: tracker\n---\n\n## T-1 — real\n\n```\nunclosed, and below it: T-5\n",
        );

        let err = rekey_prefix_rows(&mut cat, "led", "T", "SRI", RekeyMode::Apply).unwrap_err();

        assert!(
            err.to_string().contains("fence"),
            "the refusal must name the fence; got: {err}"
        );
        assert!(
            body_of(&l).contains("## T-1 — real"),
            "and nothing may have been written"
        );
    }

    /// Params and body must never diverge: a params row anchoring an id the body no longer
    /// defines is `doctor`'s `entry_without_definition`, which the motivating bug calls
    /// trading one finding for seventeen. If the ids moved and the body could not, refuse.
    #[test]
    fn params_moving_while_the_body_cannot_be_read_is_refused() {
        let mut cat = Catalog::open_in_memory().unwrap();
        art(&cat, "led", "/nonexistent/ledger.md", "my-ledger");
        aug(
            &cat,
            "led",
            Some("tasks"),
            serde_json::json!({"tasks": [{"id": "T-1"}]}),
            None,
            "p",
        );

        let err = rekey_prefix_rows(&mut cat, "led", "T", "SRI", RekeyMode::Apply).unwrap_err();

        assert!(err.to_string().contains("cannot read"), "got: {err}");
        assert_eq!(
            params_of(&cat, "led")["tasks"][0]["id"],
            "T-1",
            "the transaction must have rolled the params back"
        );
    }

    /// The mirror of the case above, and the reason that refusal is conditional rather than
    /// absolute: with no params to keep in step, an unreadable file is `doctor`'s
    /// `missing_file` to report, not grounds to refuse a citation-only rekey.
    #[test]
    fn a_missing_file_with_no_params_to_keep_in_step_is_not_an_error() {
        let mut cat = Catalog::open_in_memory().unwrap();
        art(&cat, "led", "/nonexistent/ledger.md", "my-ledger");
        cite(&cat, "my-ledger", "T-4", "abcdef0123456789", "write");

        let report = rekey_prefix_rows(&mut cat, "led", "T", "SRI", RekeyMode::Apply).unwrap();

        assert_eq!(report.durable_outbound_repointed, 1);
        assert_eq!(report.body_lines_rewritten, 0);
    }

    /// A file with no frontmatter block has no frontmatter to preserve, and `replace_body`
    /// correctly returns `None` for it — the body IS the document. Without the branch that
    /// handles this, a bug file or plain markdown ledger would refuse.
    #[test]
    fn a_document_without_frontmatter_is_rewritten_whole() {
        let mut cat = Catalog::open_in_memory().unwrap();
        let l = led(
            &cat,
            "led",
            "my-ledger",
            "# Notes\n\n## T-3 — a\n\nsee T-4\n",
        );

        rekey_prefix_rows(&mut cat, "led", "T", "SRI", RekeyMode::Apply).unwrap();

        let out = body_of(&l);
        assert!(out.contains("## SRI-3 — a"), "got:\n{out}");
        assert!(out.contains("see SRI-4"), "got:\n{out}");
        assert!(out.starts_with("# Notes\n"), "got:\n{out}");
    }

    /// `abs_path` comes from the catalog row, and a row can name an in-root link whose target is
    /// outside the root (a catalogued file replaced by one), so `fs::write` here would rewrite a
    /// file the repository does not own. Refused inside the transaction: the params rewrite done earlier in the same
    /// transaction must roll back with it, or the ids and the body part ways.
    #[cfg(unix)]
    #[test]
    fn a_body_rewrite_is_refused_when_the_ledger_is_a_link_to_a_file_outside_the_repo() {
        let mut cat = Catalog::open_in_memory().unwrap();
        let text = "# Notes\n\n## T-3 — a\n\nsee T-4\n";
        let l = led(&cat, "led", "my-ledger", text);
        aug(
            &cat,
            "led",
            Some("tasks"),
            serde_json::json!({"tasks": [{"id": "T-3"}]}),
            None,
            "p",
        );
        let outside = tempfile::tempdir().unwrap();
        let victim = outside.path().join("victim.md");
        std::fs::write(&victim, text).unwrap();
        std::fs::remove_file(&l.path).unwrap();
        std::os::unix::fs::symlink(&victim, &l.path).unwrap();

        let err = rekey_prefix_rows(&mut cat, "led", "T", "SRI", RekeyMode::Apply)
            .expect_err("the body write must not follow the link");

        assert!(format!("{err:#}").contains("symbolic link"), "got: {err:#}");
        assert_eq!(std::fs::read_to_string(&victim).unwrap(), text);
        assert_eq!(
            params_of(&cat, "led")["tasks"][0]["id"],
            "T-3",
            "the transaction must have rolled the params back with the refused write"
        );
    }

    /// A body with nothing to move must not be rewritten at all — an unnecessary `fs::write`
    /// churns mtime for every watcher and every peer's `git status`.
    #[test]
    fn a_body_with_no_tokens_is_left_untouched() {
        let mut cat = Catalog::open_in_memory().unwrap();
        let l = led(
            &cat,
            "led",
            "my-ledger",
            "---\nkind: tracker\n---\n\n# Nothing here\n",
        );
        let before = std::fs::metadata(&l.path).unwrap().modified().unwrap();

        let report = rekey_prefix_rows(&mut cat, "led", "T", "SRI", RekeyMode::Apply).unwrap();

        assert_eq!(report.body_lines_rewritten, 0);
        assert_eq!(
            std::fs::metadata(&l.path).unwrap().modified().unwrap(),
            before,
            "no write may have happened"
        );
    }
    /// A preview must report the real numbers and write NOTHING — not the file, not the
    /// catalog. Both halves are asserted because they fail independently: the transaction
    /// rollback covers the catalog, and only the explicit mode check covers the file, which
    /// is not inside the transaction at all.
    #[test]
    fn preview_reports_the_full_report_and_writes_nothing() {
        let mut cat = Catalog::open_in_memory().unwrap();
        let l = led(
            &cat,
            "led",
            "my-ledger",
            "---\nkind: tracker\n---\n\n## T-1 — first\n\nsee T-2\n",
        );
        aug(
            &cat,
            "led",
            Some("tasks"),
            serde_json::json!({"tasks": [{"id": "T-1"}]}),
            Some(id_schema("T")),
            "keeps `## T-N — <title>`",
        );
        cite(&cat, "my-ledger", "T-1", "abcdef0123456789", "write");
        let before_body = body_of(&l);

        let report = rekey_prefix_rows(&mut cat, "led", "T", "SRI", RekeyMode::Preview).unwrap();

        // The report is the real thing, not a separate estimate.
        assert_eq!(report.params_ids_repointed, 1);
        assert_eq!(report.schema_patterns_repointed, 1);
        assert_eq!(report.durable_outbound_repointed, 1);
        assert_eq!(report.body_lines_rewritten, 2);
        assert!(report.prompt_rewritten);

        // And nothing moved, on either side of the transaction boundary.
        assert_eq!(body_of(&l), before_body, "the FILE must be untouched");
        assert_eq!(
            params_of(&cat, "led")["tasks"][0]["id"],
            "T-1",
            "the CATALOG must be untouched"
        );
        assert_eq!(
            locals(&cat, "my-ledger"),
            vec!["T-1".to_string()],
            "and so must the citations"
        );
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
            let mut cat = Catalog::open_in_memory().unwrap();
            let doc = format!(
                "---\nkind: tracker\n{decl}entry_high_water_{from}: 1\n---\n\n## {from}-1 — first\n"
            );
            let l = led(&cat, "led", "my-ledger", &doc);

            rekey_prefix_rows(&mut cat, "led", from, to, RekeyMode::Apply).unwrap();

            let out = std::fs::read_to_string(&l.path).unwrap();
            let report = rekey_prefix_rows(&mut cat, "led", to, "ZQ", RekeyMode::Preview).unwrap();
            assert_eq!(
                report.frontmatter_lines_rewritten, 2,
                "{label}: the moved declaration and high-water key are what a further rekey \
                 finds to move — counted, not only written"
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

    /// A rekey onto a prefix this ledger already DECLARES is refused, in `Preview` too.
    /// Rewriting the declaration would otherwise turn `[F, W]` into `[W, W]` and merge two
    /// counters. The catalog-reservation refusal cannot see this case — a fresh clone holds no
    /// reservation — which is why these fixtures have none.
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
            let mut cat = Catalog::open_in_memory().unwrap();
            let l = led(&cat, "led", "session-log", doc);
            for mode in [RekeyMode::Preview, RekeyMode::Apply] {
                let err = rekey_prefix_rows(&mut cat, "led", "F", "W", mode).unwrap_err();
                assert!(err.to_string().contains("already declares"), "got: {err}");
            }
            assert_eq!(
                std::fs::read_to_string(&l.path).unwrap(),
                doc,
                "nothing written"
            );
        }
    }

    /// A ledger with NO entries yet has no body line to rewrite, and the write used to be
    /// gated on body lines alone — so the only lines that needed to move were silently
    /// skipped. Load-bearing: the body carries no `T-N` token at all.
    #[test]
    fn a_ledger_with_no_entries_yet_still_moves_its_declaration() {
        let mut cat = Catalog::open_in_memory().unwrap();
        let l = led(
            &cat,
            "led",
            "fresh",
            "---\nentry_prefix: T\nentry_high_water_T: 0\n---\n\n# Empty ledger\n",
        );
        rekey_prefix_rows(&mut cat, "led", "T", "SRI", RekeyMode::Apply).unwrap();
        assert_eq!(
            std::fs::read_to_string(&l.path).unwrap(),
            "---\nentry_prefix: SRI\nentry_high_water_SRI: 0\n---\n\n# Empty ledger\n"
        );
    }

    /// A preview that returned `Ok` while the apply would refuse is worse than no preview:
    /// it is a green light for a call that cannot succeed. Every refusal fires in both modes.
    #[test]
    fn preview_refuses_exactly_where_apply_would() {
        let mut cat = Catalog::open_in_memory().unwrap();
        let _l = led(
            &cat,
            "led",
            "my-ledger",
            "---\nkind: tracker\n---\n\n```\nunclosed T-5\n",
        );

        let err = rekey_prefix_rows(&mut cat, "led", "T", "SRI", RekeyMode::Preview).unwrap_err();

        assert!(err.to_string().contains("fence"), "got: {err}");
    }
    /// A rekey must keep the COMMITTED sidecar true, not only the catalog row.
    ///
    /// The catalog is machine-local and gitignored; the sidecar under `docs/augmentations/` is
    /// what travels in git, and `reindex` re-attaches a declared shape from it. A rekey that
    /// moves only the row is correct on the machine that ran it and reverts on every other —
    /// restoring `pattern: ^T-\d+$` over ids that are all now `SRI-N`, and failing at some
    /// later `append_entry` naming a pattern nobody there changed.
    ///
    /// **This is a regression test for a shipped defect, not a hypothetical** —
    /// `docs/issues/archive/2026-09-17-rekey-prefix-leaves-the-committed-augmentation-sidecar-on-the-old-shape.md`,
    /// found on the action's first real use and repaired by hand.
    ///
    /// The fixture's load-bearing detail is the `expects_augmentation:` frontmatter key AND a
    /// real file at that path: `write_through` publishes only to a sidecar the artifact
    /// DECLARES and that already exists, so dropping either turns this test green while
    /// guarding nothing. That is also why no existing test here catches this — they all build
    /// their augmentation straight into the catalog and none has a sidecar on disk.
    #[test]
    fn the_committed_sidecar_follows_the_rekey() {
        let mut cat = Catalog::open_in_memory().unwrap();
        let dir = tempfile::tempdir().unwrap();
        let aug_dir = dir.path().join("docs/augmentations");
        std::fs::create_dir_all(&aug_dir).unwrap();
        std::fs::create_dir_all(dir.path().join("docs/trackers")).unwrap();
        std::fs::write(dir.path().join(".git"), "gitdir: x").ok();
        std::process::Command::new("git")
            .args(["init", "-q"])
            .current_dir(dir.path())
            .status()
            .unwrap();

        let led_path = dir.path().join("docs/trackers/led.md");
        std::fs::write(
            &led_path,
            "---\nkind: tracker\nexpects_augmentation: docs/augmentations/led.yaml\n---\n\n## T-1 — first\n",
        )
        .unwrap();
        let sidecar = aug_dir.join("led.yaml");

        let row = TestArtifactRowBuilder::new("led")
            .with_abs_path(&led_path)
            .with_kind("tracker")
            .build();
        crate::librarian::catalog::artifact::upsert(&cat, &row).unwrap();
        cat.conn
            .execute(
                "UPDATE artifact SET slug='my-ledger' WHERE id='led'",
                params![],
            )
            .unwrap();
        aug(
            &cat,
            "led",
            Some("tasks"),
            serde_json::json!({"tasks": [{"id": "T-1"}]}),
            Some(id_schema("T")),
            "keeps `## T-N — <title>`",
        );

        // The committed projection, as `doctor(fix="export_augmentations")` would have written it.
        let augrow = crate::librarian::catalog::augmentation::get(&cat, "led")
            .unwrap()
            .unwrap();
        crate::librarian::augmentation_sidecar::write(
            &sidecar,
            &crate::librarian::augmentation_sidecar::AugmentationSidecar::from_row(&augrow),
        )
        .unwrap();
        assert!(
            std::fs::read_to_string(&sidecar).unwrap().contains("^T-"),
            "fixture must start on the OLD shape or this test proves nothing"
        );

        rekey_prefix_rows(&mut cat, "led", "T", "SRI", RekeyMode::Apply).unwrap();

        let on_disk = std::fs::read_to_string(&sidecar).unwrap();
        assert!(
            on_disk.contains(r"^SRI-\d+$"),
            "the committed schema pattern must move with the catalog; got:\n{on_disk}"
        );
        assert!(
            !on_disk.contains("^T-"),
            "no trace of the old pattern may survive; got:\n{on_disk}"
        );
        assert!(
            on_disk.contains("## SRI-N"),
            "and the prompt too — it teaches the heading shape; got:\n{on_disk}"
        );
    }
    // ---- grammar citations of the prefix (Plan C1, Task 9) ----

    /// A temp repository: a `.git` directory so `document_label` and `key_of` see a root, and a
    /// `docs/` folder for the documents.
    fn repo() -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir(dir.path().join(".git")).unwrap();
        std::fs::create_dir(dir.path().join("docs")).unwrap();
        dir
    }

    /// Write `text` at `rel` under `dir` and catalogue it as artifact `id` with `slug`.
    fn doc_in(
        cat: &Catalog,
        dir: &tempfile::TempDir,
        id: &str,
        rel: &str,
        slug: &str,
        text: &str,
    ) -> std::path::PathBuf {
        let path = dir.path().join(rel);
        std::fs::write(&path, text).unwrap();
        art(cat, id, &path.to_string_lossy(), slug);
        path
    }

    const GRAMMAR_LEDGER: &str = "---\nkind: tracker\n---\n\n## F-1 — first\n\nbody\n";

    /// The refusal precedes every write, so a refused rekey leaves the ledger file and the
    /// citer's row exactly as they were. `Preview` is the dry run: it refuses the same way as
    /// `Apply`, because an Ok preview is a promise that the apply succeeds.
    ///
    /// Oracle: the returned error and the bytes read back from disk. Mutation: make
    /// `grammar_citers_of` return an empty `Vec` and the rekey applies, so both calls return Ok.
    #[test]
    fn a_rekey_is_refused_while_another_document_cites_the_prefix_in_grammar_text() {
        let mut cat = Catalog::open_in_memory().unwrap();
        let dir = repo();
        let ledger = doc_in(
            &cat,
            &dir,
            "led",
            "docs/ledger.md",
            "ledger-slug",
            GRAMMAR_LEDGER,
        );
        doc_in(
            &cat,
            &dir,
            "oth",
            "docs/other.md",
            "other-slug",
            "## R-1 — a review\n\n**Cites:** [[ledger:F-1]]\n",
        );
        cite(&cat, "other-slug", "R-1", "ledger-slug:F-1", "write");

        for mode in [RekeyMode::Preview, RekeyMode::Apply] {
            let err = rekey_prefix_rows(&mut cat, "led", "F", "G", mode).unwrap_err();
            let text = format!("{err:#}");
            assert!(text.contains("[[other]]"), "names the citer; got: {text}");
            assert!(
                !text.contains(&*dir.path().to_string_lossy()),
                "no absolute path; got: {text}"
            );
        }

        assert!(std::fs::read_to_string(&ledger).unwrap().contains("## F-1"));
        assert_eq!(
            dsts(&cat),
            ["ledger-slug:F-1"],
            "the citer's row did not move"
        );
    }

    /// A write row alone does not block: a legacy row whose citer text carries no grammar
    /// citation of the ledger has nothing to rewrite first.
    ///
    /// Oracle: the report and the catalog row. Mutation: refuse on the rows alone (skip the text
    /// check) and this returns an error.
    #[test]
    fn a_write_row_with_no_grammar_text_does_not_block() {
        let mut cat = Catalog::open_in_memory().unwrap();
        let dir = repo();
        doc_in(
            &cat,
            &dir,
            "led",
            "docs/ledger.md",
            "ledger-slug",
            GRAMMAR_LEDGER,
        );
        doc_in(
            &cat,
            &dir,
            "oth",
            "docs/other.md",
            "other-slug",
            "## R-1 — a review\n\n**Cites:** ledger-slug:F-1 and a plain F-1\n",
        );
        cite(&cat, "other-slug", "R-1", "ledger-slug:F-1", "write");

        let report = rekey_prefix_rows(&mut cat, "led", "F", "G", RekeyMode::Apply).unwrap();

        assert_eq!(report.durable_inbound_repointed, 1);
        assert_eq!(dsts(&cat), ["ledger-slug:G-1"]);
    }

    /// A citer whose file cannot be read is a citer the rekey cannot clear, so it refuses and
    /// names the citer. The file is missing here; the next test uses a file the read door
    /// refuses.
    ///
    /// Oracle: the returned error. Mutation: skip a citer whose text cannot be read and this
    /// returns Ok.
    #[test]
    fn an_unreadable_citer_refuses_the_rekey() {
        let mut cat = Catalog::open_in_memory().unwrap();
        let dir = repo();
        doc_in(
            &cat,
            &dir,
            "led",
            "docs/ledger.md",
            "ledger-slug",
            GRAMMAR_LEDGER,
        );
        let gone = dir.path().join("docs/gone.md");
        art(&cat, "oth", &gone.to_string_lossy(), "other-slug");
        cite(&cat, "other-slug", "R-1", "ledger-slug:F-1", "write");

        let err = rekey_prefix_rows(&mut cat, "led", "F", "G", RekeyMode::Apply).unwrap_err();

        assert!(format!("{err:#}").contains("[[gone]]"), "got: {err:#}");
    }

    /// The read door's refusal is a refusal of the rekey too: a citer that is a link out of its
    /// repository, whose target holds no grammar text, still refuses. Were the door's refusal
    /// read as "no citation", this would return Ok.
    ///
    /// Oracle: the returned error. Mutation: skip a citer the door refuses and this returns Ok.
    #[cfg(unix)]
    #[test]
    fn a_citer_the_read_door_refuses_refuses_the_rekey() {
        let mut cat = Catalog::open_in_memory().unwrap();
        let dir = repo();
        let outside = tempfile::tempdir().unwrap();
        std::fs::write(outside.path().join("target.md"), "nothing to see\n").unwrap();
        doc_in(
            &cat,
            &dir,
            "led",
            "docs/ledger.md",
            "ledger-slug",
            GRAMMAR_LEDGER,
        );
        let link = dir.path().join("docs/escape.md");
        std::os::unix::fs::symlink(outside.path().join("target.md"), &link).unwrap();
        art(&cat, "oth", &link.to_string_lossy(), "other-slug");
        cite(&cat, "other-slug", "R-1", "ledger-slug:F-1", "write");

        let err = rekey_prefix_rows(&mut cat, "led", "F", "G", RekeyMode::Apply).unwrap_err();

        assert!(format!("{err:#}").contains("[[escape]]"), "got: {err:#}");
    }

    /// A ledger's own self-citation is written in grammar form (`[[key:F-n]]`), and its key is
    /// not its slug, so the slug-only qualifier check leaves it on the old prefix.
    ///
    /// Oracle: the bytes read back from disk. Mutation: ignore `own_key` in `retarget_prose` and
    /// `[[ledger:F-1]]` stays. Mutation for the repo-qualified half: remove the `/` guard arm in
    /// `retarget_prose` and `[[otherrepo/ledger:F-1]]` becomes `[[otherrepo/ledger:G-1]]`.
    #[test]
    fn a_ledgers_own_grammar_citation_moves_with_the_prefix() {
        let mut cat = Catalog::open_in_memory().unwrap();
        let dir = repo();
        let ledger = doc_in(
            &cat,
            &dir,
            "led",
            "docs/ledger.md",
            "ledger-slug",
            "---\nkind: tracker\n---\n\n## F-1 — first\n\nbody\n\n## F-2 — second\n\n**Cites:** [[ledger:F-1]] and [[elsewhere:F-1]] and [[otherrepo/ledger:F-1]]\n",
        );

        rekey_prefix_rows(&mut cat, "led", "F", "G", RekeyMode::Apply).unwrap();

        let out = std::fs::read_to_string(&ledger).unwrap();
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
}
