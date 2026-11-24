/// Guard that rejects direct reads/edits on librarian-managed artifact files.
///
/// Librarian artifacts have YAML frontmatter with an `id: <16-hex>` field. Agents
/// should use `doc(action="get"/"update")` instead of reading/editing the
/// backing file directly — the raw file lacks catalog metadata (link graph,
/// augmentation state, event history).
use crate::tools::RecoverableError;

/// What the caller is about to do, so the guard can refuse the narrowest thing that is
/// actually unsafe rather than everything.
///
/// The guard has three refusal reasons and they do **not** share a scope, which is what
/// this type exists to express:
///
/// | reason | what lives elsewhere | read | body write | frontmatter write |
/// |---|---|---|---|---|
/// | augmented | the `params` — the file is a rendered snapshot | unsafe | unsafe | unsafe |
/// | ledger | the `PREFIX-N` counter | refused | refused | refused |
/// | stamped | nothing — the catalog *indexes* the frontmatter | safe | safe | **unsafe** |
///
/// Only `augmented` makes a *read* wrong, because only there does the file hold something
/// other than the truth. `stamped`'s real concern is BL-48 — a direct frontmatter edit
/// never reaches the catalog, so `status` / `tags` / `title` drift between disk and index —
/// and that is a frontmatter-write concern which the guard used to apply to reads and body
/// writes as well.
///
/// `ledger` is deliberately left refusing everything in this change: narrowing it is a
/// separate question about `PREFIX-N` allocation, and mixing the two would make neither
/// reviewable.
/// docs/issues/archive/2026-09-01-artifact-create-stamps-an-id-that-guard-locks-the-file.md
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Access {
    /// A read. Cannot desynchronise anything, so only a stale-snapshot file refuses it.
    Read,
    /// A write the caller knows is confined to the body — no frontmatter key is touched.
    BodyWrite,
    /// A write that touches frontmatter, **or one whose extent the caller cannot bound**.
    /// The conservative value: `edit_file` replaces raw text anywhere in the file, so it
    /// passes this rather than proving a negative about where its `old_string` matched.
    FrontmatterWrite,
}

/// Returns a `RecoverableError` if `text` is a librarian-managed artifact that this
/// `access` would be unsafe on. Call it after the file has been read, before any read or
/// mutation logic.
///
/// `access` is what narrows the refusal — see [`Access`] for which reason refuses which
/// operation, and why only `augmented` makes a read wrong.
pub fn guard_not_librarian_managed(
    path: &str,
    text: &str,
    abs_path: Option<&std::path::Path>,
    access: Access,
) -> Result<(), anyhow::Error> {
    // Clone the Arc out first — see `read_from` on why the lock must not be held
    // across `is_augmented`.
    let oracle = oracle();
    guard_with_oracle(path, text, abs_path, oracle.as_deref(), access)
}

/// Answers whether a path is an **augmented** librarian artifact — one whose
/// structured `params` live in the catalog while the file holds only a rendered
/// snapshot of them.
///
/// Augmentation, not catalog membership, is the property that makes a direct read
/// or edit wrong. Measured 2026-08-16: the catalog holds 500+ rows including
/// `docs/RELEASE.md`, `CONTRIBUTING.md` and every ADR, but only **16** artifacts
/// are augmented, all of them trackers. Guarding by membership would refuse the
/// entire documentation set; guarding by augmentation refuses exactly the files
/// whose state does not live in the file.
pub trait AugmentedArtifactOracle: Send + Sync {
    fn is_augmented(&self, abs_path: &std::path::Path) -> bool;
}

/// The slot an oracle lives in. Named so a test can own one and prove the
/// install semantics without touching the process-wide `ORACLE`.
type OracleSlot = std::sync::RwLock<Option<std::sync::Arc<dyn AugmentedArtifactOracle>>>;

/// Last-writer-wins, mirroring `src/heartbeat.rs`'s `CURRENT_OP` — this project's
/// only other global mutable state, which chose those semantics deliberately.
///
/// The value is per-**server**, not per-process, and the difference is observable:
/// one test binary builds many servers, each with its own catalog. Every caller of
/// `CodeScoutServer::from_parts_with_env` outside its two production wrappers
/// (`CodeScoutServer::new_with_env` and `CodeScoutServer::from_parts`) is test code —
/// `server.rs`'s `tests`, `test_support` and `guide_hint_tests` modules and
/// `server/config_reload_tests.rs`; `references` counted 33 such call sites on
/// 2026-11-04. A first-writer-wins `OnceLock` pinned whichever ran first and silently
/// discarded every later install, so a safety guard's behaviour depended on test
/// ordering. Production is unaffected either way — one server per process: `run`'s
/// stdio and HTTP arms each call `CodeScoutServer::from_parts` once (HTTP then clones
/// it per session), and peer-serve's `peer::server::build_server_for_with_env` calls
/// `CodeScoutServer::new_with_env` once. F-51 in `docs/trackers/archive/bug-fix-session-log.md`.
static ORACLE: OracleSlot = std::sync::RwLock::new(None);

/// Install the process-wide oracle. Called when the librarian runtime is built; a
/// later call replaces the earlier oracle (last-writer-wins, see `ORACLE`). Left
/// unset (tests, `--no-default-features`)
/// the guard degrades to its frontmatter check rather than failing open loudly.
pub fn install_augmented_oracle(oracle: std::sync::Arc<dyn AugmentedArtifactOracle>) {
    install_into(&ORACLE, oracle);
}

/// Write an oracle into `slot`. Split out from [`install_augmented_oracle`] so the
/// replacement semantics can be tested against a caller-owned slot — no test ever
/// mutates the process-wide `ORACLE`, so no test can perturb another.
fn install_into(slot: &OracleSlot, oracle: std::sync::Arc<dyn AugmentedArtifactOracle>) {
    if let Ok(mut current) = slot.write() {
        *current = Some(oracle);
    }
}

/// Read the oracle out of `slot`, cloning the `Arc` so the lock is released before
/// the caller uses it. Load-bearing: `is_augmented` takes the catalog lock, and
/// holding this one across that call would nest two locks for no reason.
fn read_from(slot: &OracleSlot) -> Option<std::sync::Arc<dyn AugmentedArtifactOracle>> {
    slot.read().ok().and_then(|current| current.clone())
}

fn oracle() -> Option<std::sync::Arc<dyn AugmentedArtifactOracle>> {
    read_from(&ORACLE)
}

/// The testable core: same decision, with the oracle passed explicitly so a test
/// never has to install into the process-wide `ORACLE` slot.
fn guard_with_oracle(
    path: &str,
    text: &str,
    abs_path: Option<&std::path::Path>,
    oracle: Option<&dyn AugmentedArtifactOracle>,
    access: Access,
) -> Result<(), anyhow::Error> {
    // Three independent reasons a file is off-limits, and none implies another: a
    // stamped frontmatter id says the librarian wrote this file; augmentation says
    // the file is not where its state lives; a declared `entry_prefix` says the file
    // owns an id namespace whose counter only the server may advance. An augmented
    // tracker can carry no id at all, a plain bug file carries one without being
    // augmented, and a prose ledger is routinely neither.
    let augmented = matches!((abs_path, oracle), (Some(p), Some(o)) if o.is_augmented(p));
    let stamped = is_librarian_artifact(text);
    let ledger = !declared_entry_prefixes(text).is_empty();
    if !augmented && !ledger && !stamped {
        return Ok(());
    }

    // The three reasons do not share a scope, so neither should the refusal.
    //
    // `stamped` ALONE — not augmented, not a ledger — means only that the catalog
    // indexes this file's frontmatter. Nothing about the body or about reading is
    // unsafe: the file is where its state lives. What is unsafe is a direct
    // frontmatter edit, which never reaches the catalog and drifts `status` / `tags` /
    // `title` between disk and index (BL-48).
    //
    // Refusing reads here cost more than it bought, twice over. `read_file` carries no
    // guard at all, so a read of a stamped markdown file was always one tool away —
    // the refusal did not prevent the read, it pushed the caller off the
    // heading-addressed tool Iron Law 4 sends them to. And the population is selected
    // by creation route rather than by any property of the file:
    // `docs/issues/_TEMPLATE.md` carries no `id:`, so every bug file created the
    // documented way is unstamped, while `doc(action="create")` stamps everything
    // it writes. Measured 2026-09-01: 57 of 120 tracked files under `docs/trackers/`
    // and 206 across `docs/issues/`.
    //
    // `ledger` keeps refusing every access on purpose. Narrowing it is a separate
    // question about who may advance a `PREFIX-N` counter, and answering both in one
    // change would make neither reviewable.
    // docs/issues/archive/2026-09-01-artifact-create-stamps-an-id-that-guard-locks-the-file.md
    let stamped_only = stamped && !augmented && !ledger;
    if stamped_only && access != Access::FrontmatterWrite {
        return Ok(());
    }

    let why = if augmented {
        " (augmented — its params live in the catalog, and this file is only a \
             rendered snapshot of them)"
    } else if ledger {
        " (a ledger — it declares an entry_prefix, and its PREFIX-N ids are \
             allocated by the server)"
    } else {
        // The `stamped` arm carried the empty string until 2026-09-01, so the one
        // reason most likely to fire UNINTENDED was also the only one that did not say
        // why. A refusal is a negative result, and
        // `docs/trackers/ledgers/adr/2026-11-23-a-negative-result-names-the-scope-it-examined-and-stays.md` requires it to
        // name its scope. Naming the mechanism is also what lets a reader judge whether
        // the refusal is protecting anything on THIS file.
        " (stamped — it carries a librarian `id:`, so its frontmatter is catalog-indexed \
             and a direct frontmatter edit would not reach the catalog)"
    };
    // A ledger that is NEITHER augmented nor stamped is the class this guard newly
    // covers, and it is the only one whose file is still where its state lives — so
    // its refusal must route two different intents, not one. An entry goes through
    // the allocator; anything else (prose, a typo, a heading) is an ordinary edit
    // that `body_edits` performs section-scoped. Naming only the first would send
    // every prose edit to the wrong tool, and a guard whose hint cannot be followed
    // is what trains callers to route around it.
    // The id the hint tells the caller to type. The file's own frontmatter carries it when it
    // is stamped; a ledger or an augmented tracker may carry none, and then the hint must say
    // how to FIND it by the path the refused call named, because a literal `<id>` reads as the
    // value to type. `find`'s `rel_path` is repo-relative and matched by substring, so an
    // absolute path would never match it: the file name does, and is distinctive.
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
    let hint = if ledger && !augmented && !stamped {
        // A READ is refused by this arm too, and the write routes below do not show the body.
        // The ledger is not augmented, so `get` is a true read route for it.
        let read_step = if access == Access::Read {
            format!("• Read it:  doc(action=\"get\", {id_arg})\n")
        } else {
            String::new()
        };
        format!(
            "This file is a ledger — it owns a PREFIX-N id namespace.\n\
             {find_step}{read_step}\
             • Add an entry:  doc(action=\"append_entry\", {id_arg}, id_prefix=\"<PREFIX>\")\n\
             \x20 then write the section yourself with the id it returns.\n\
             • Edit anything else (prose, a heading, a typo):\n\
             \x20 doc(action=\"update\", {id_arg}, patch={{body_edits: [{{heading: \"## X\", \
             action: \"edit\", old_string: \"...\", new_string: \"...\"}}]}})"
        )
    } else if stamped_only {
        // Reached only by a FrontmatterWrite, since every other access returned Ok
        // above. So the hint can name the one route that does reach the catalog,
        // instead of the generic three-line menu — and say what is now allowed, or the
        // caller has no way to learn that the body was never the problem.
        //
        // **The real discriminator is grammar, not the `frontmatter` param** — this hint
        // used to say "edit_file without its `frontmatter` param" works, which is false:
        // `edit_file`'s plain text grammar (old_string/new_string, insert, or a
        // non-heading edits[] item) reaches this guard as `FrontmatterWrite`
        // unconditionally, because it cannot prove its own extent stays out of the
        // frontmatter block — see `read_edit_target` in `src/tools/edit_file/mod.rs`.
        // Only the markdown heading grammar (`heading` + `action`, no `frontmatter` key)
        // is structurally scoped to one section, so only it is passed `BodyWrite` and
        // only it reaches here successfully.
        // docs/issues/archive/2026-09-03-librarian-guard-refuses-text-grammar-while-promising-it-works.md
        format!(
            "This call is refused because it cannot prove its edit stays out of the \
             frontmatter, which is catalog-indexed. To change the BODY of this file:\n\
             {find_step}\
             • doc(action=\"update\", {id_arg}, patch={{body_edits: [{{heading: \"## X\", \
             action: \"edit\", old_string: \"...\", new_string: \"...\"}}]}})\n\
             • or edit_file with the markdown heading grammar (`heading` + `action`), which is \
             scoped to one section. Its plain text grammar (`old_string`/`new_string`, \
             `insert`, or a non-heading `edits[]` item) cannot bound its own extent and is \
             refused here even with no `frontmatter` param.\n\
             To change the FRONTMATTER: doc(action=\"update\", {id_arg}, \
             patch={{status: \"...\", tags: [...]}}).\n\
             Reads are never refused on this file: read_file works."
        )
    } else {
        format!(
            "Use artifact tools instead:\n\
             {find_step}\
             • Read:   doc(action=\"get\", {id_arg})\n\
             • Find:   doc(action=\"find\", semantic=\"<topic>\")\n\
             • Edit:   doc(action=\"update\", {id_arg}, patch={{...}})\n\
             Full guide: resources/read doc://librarian-guide"
        )
    };
    // The trailing clause is a claim about SCOPE, and for `stamped_only` the blanket form is
    // now false: reads and body edits both returned `Ok` above, so "do not read or edit it
    // directly" contradicts this refusal's own hint two lines below. Found by probe
    // 2026-09-01, after the narrowing had already shipped and been reviewed — `why` and
    // `hint` were made access-aware in the same change and this sentence was not, because it
    // is a `format!` literal rather than one of the two fields under edit. Read a refusal
    // end-to-end, not by the field you just touched.
    let scope = if stamped_only {
        "do not edit its frontmatter directly"
    } else {
        "do not read or edit it directly"
    };
    Err(RecoverableError::with_hint(
        format!("'{path}' is a librarian-managed artifact{why} — {scope}"),
        hint,
    )
    .into())
}

/// Returns `true` when the file begins with YAML frontmatter that contains
/// an `id:` field matching the 16-char lowercase hex format used by librarian.
pub fn is_librarian_artifact(text: &str) -> bool {
    frontmatter_id(text).is_some()
}

/// The librarian id the file's frontmatter carries, unquoted, or `None` when it carries none
/// (a ledger or an augmented tracker routinely has no `id:`). Hand-parsed for the reason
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
/// A **ledger** — an artifact owning a `PREFIX-N` id namespace — is the third
/// reason a markdown file is librarian-managed, and it is orthogonal to the other
/// two. It carries no stamped `id:` (the catalog derives ids from the path and does
/// not need one) and needs no augmentation: `allocate_entry_id`'s own error hint
/// tells authors "No augmentation and no entry_collection are needed". So the
/// documented way to create a ledger produced a file both existing predicates were
/// blind to, and its entry headings could be hand-written straight past the
/// allocator — which is how the R-N ledger came to reuse nine ids.
///
/// **Hand-parsed, not `serde_yml`, on purpose.** This guard sits in `util`, which does not
/// import from `src/librarian/`, so it cannot call `crate::librarian::frontmatter`. The librarian
/// is compiled into every build, `--no-default-features` included; the split is a layering choice
/// that no lane enforces.
/// That is also why [`is_librarian_artifact`] hand-parses `id:`.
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
/// This is only half the guard, and the cheaper half. It validates *shape*, never
/// *value*, so a well-formed but stale id keeps the guard on — the safe direction
/// to be wrong in — and a file carrying no `id:` at all is invisible to it. The
/// dangerous case it misses is an **augmented** tracker with no stamped id, where
/// the file is merely a snapshot of params held in the catalog; that is what
/// [`AugmentedArtifactOracle`] covers.
///
/// The two together are a union, not a fallback: a stamped id says the librarian
/// *wrote* this file, augmentation says the file is not where its state *lives*,
/// and neither implies the other.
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

    #[test]
    fn detects_librarian_artifact() {
        let text = "---\nid: 79a6276776a1b5da\nkind: tracker\n---\n# Body\n";
        assert!(is_librarian_artifact(text));
    }

    #[test]
    fn ignores_non_frontmatter_file() {
        let text = "# Just a heading\nNo frontmatter here.\n";
        assert!(!is_librarian_artifact(text));
    }

    #[test]
    fn ignores_wrong_id_length() {
        let text = "---\nid: abc123\nkind: spec\n---\n";
        assert!(!is_librarian_artifact(text));
    }

    #[test]
    fn ignores_uppercase_hex_id() {
        let text = "---\nid: 79A6276776A1B5DA\nkind: tracker\n---\n";
        assert!(!is_librarian_artifact(text));
    }

    #[test]
    fn ignores_non_hex_id() {
        let text = "---\nid: xxxxxxxxxxxxxxxx\nkind: spec\n---\n";
        assert!(!is_librarian_artifact(text));
    }

    #[test]
    fn guard_returns_recoverable_error_for_artifact() {
        let text = "---\nid: abc513d3ee0f0b50\nkind: tracker\n---\n";
        let err = guard_not_librarian_managed(
            "docs/trackers/foo.md",
            text,
            None,
            Access::FrontmatterWrite,
        )
        .unwrap_err();
        let re = err.downcast_ref::<RecoverableError>().unwrap();
        assert!(re.message.contains("librarian-managed artifact"));
        assert!(re.hint().unwrap().contains("doc(action="));
    }

    #[test]
    fn guard_passes_for_plain_markdown() {
        let text = "# A plain markdown file\nNo frontmatter.\n";
        // Strictest access on purpose: a file with no frontmatter at all must pass even
        // the narrowest gate, so the pass cannot be coming from the access narrowing.
        assert!(
            guard_not_librarian_managed("docs/notes.md", text, None, Access::FrontmatterWrite)
                .is_ok()
        );
    }

    /// BL-33 / `docs/issues/archive/2026-08-16-librarian-guard-misses-quoted-frontmatter-ids.md`.
    ///
    /// The predicate tested the raw token's length, so `'9a892c2a5976e296'` — 18
    /// characters once YAML quotes it — read as unmanaged and the guard stayed silent.
    /// Quoting is not a property of the artifact; it is whichever form the writer that
    /// last serialised the frontmatter happened to emit. Measured 2026-08-16 in
    /// `docs/trackers/`: 12 files protected, **15 not**, the unprotected set including
    /// the active work queue.
    ///
    /// Table-driven over both forms deliberately. The `bare` row was green before the
    /// fix, which is how this survived the `47abcb6d` hardening pass — a test written
    /// with only the unquoted form cannot fail, however many write paths it covers.
    ///
    /// Mutation caught: dropping the quote-stripping restores the silent hole.
    #[test]
    fn an_id_is_recognised_whatever_yaml_quoting_it_was_serialised_with() {
        for (label, line) in [
            ("bare", "id: 9a892c2a5976e296"),
            ("single-quoted", "id: '9a892c2a5976e296'"),
            ("double-quoted", "id: \"9a892c2a5976e296\""),
            ("extra spacing", "id:   9a892c2a5976e296"),
            ("no space", "id:9a892c2a5976e296"),
        ] {
            let text = format!("---\n{line}\nkind: tracker\n---\n\n# Body\n");
            assert!(
                is_librarian_artifact(&text),
                "{label}: a librarian id must be recognised regardless of YAML quoting \
                 — got false for `{line}`"
            );
        }
    }

    /// The other half of the same change: accepting quotes must not loosen what counts
    /// as an id. Without this, `strip` could turn any short or malformed token into a
    /// match and start guarding files that are not artifacts at all.
    #[test]
    fn stripping_quotes_does_not_loosen_the_id_rule() {
        for (label, line) in [
            ("too short", "id: 'abc123'"),
            ("uppercase", "id: '9A892C2A5976E296'"),
            ("non-hex", "id: 'zzzzzzzzzzzzzzzz'"),
            ("mismatched quotes", "id: '9a892c2a5976e296\""),
            ("unterminated", "id: '9a892c2a5976e296"),
            ("empty quotes", "id: ''"),
            ("quotes only", "id: '"),
        ] {
            let text = format!("---\n{line}\nkind: tracker\n---\n");
            assert!(
                !is_librarian_artifact(&text),
                "{label}: the 16-lowercase-hex rule must survive quote-stripping \
                 — got true for `{line}`"
            );
        }
    }

    /// Wiring check at the guard's own entry point rather than the predicate, since
    /// that is the function both call sites (`read_file`, `edit_file`) share.
    #[test]
    fn guard_fires_on_a_quoted_id_the_way_it_does_on_a_bare_one() {
        let quoted = "---\nid: '9a892c2a5976e296'\nkind: tracker\n---\n";
        let err = guard_not_librarian_managed(
            "docs/trackers/open-issue-work-queue.md",
            quoted,
            None,
            Access::FrontmatterWrite,
        )
        .expect_err("a quoted id is still a librarian id — the guard must refuse");
        let re = err.downcast_ref::<RecoverableError>().unwrap();
        assert!(re.message.contains("librarian-managed artifact"));
        assert!(re.hint().unwrap().contains("doc(action="));
    }

    /// A tracker can be **augmented** — `params` in the catalog, the file only a
    /// rendered snapshot — while carrying no frontmatter `id:` at all, which the
    /// text predicate cannot see however its quoting is handled. That is the most
    /// dangerous class of file, not the least: editing it desynchronises file from
    /// params, and reading it returns a snapshot with no staleness signal.
    ///
    /// Measured 2026-08-16: 16 augmented artifacts repo-wide, of which
    /// `docs/trackers/archive/artifact-augmentation-followups.md` carries no id.
    #[test]
    fn an_augmented_artifact_is_guarded_even_with_no_frontmatter_id() {
        struct OnlyThisPath(&'static str);
        impl AugmentedArtifactOracle for OnlyThisPath {
            fn is_augmented(&self, p: &std::path::Path) -> bool {
                p.ends_with(self.0)
            }
        }

        let text = "---\nkind: tracker\nstatus: active\n---\n\n# Followups\n";
        assert!(
            !is_librarian_artifact(text),
            "precondition: this file has no frontmatter id for the text check to find"
        );

        let oracle = OnlyThisPath("artifact-augmentation-followups.md");
        let abs =
            std::path::Path::new("/repo/docs/trackers/archive/artifact-augmentation-followups.md");
        let err = guard_with_oracle(
            "docs/trackers/archive/artifact-augmentation-followups.md",
            text,
            Some(abs),
            Some(&oracle),
            // `Read` is the strongest form of this assertion: augmentation is the ONE
            // reason that makes even a read wrong, because the file is a snapshot of
            // params held elsewhere. If this ever passes, the augmented arm has been
            // narrowed along with the stamped one.
            Access::Read,
        )
        .expect_err("an augmented artifact must be refused whatever its frontmatter looks like");
        let re = err.downcast_ref::<RecoverableError>().unwrap();
        assert!(re.message.contains("librarian-managed artifact"));
    }

    /// The other side, and the reason the predicate is **augmentation** rather than
    /// catalog membership: `docs/RELEASE.md`, `CONTRIBUTING.md` and every ADR are
    /// catalog rows, and CLAUDE.md documents `edit_file(...)` as the way to
    /// append to `docs/trackers/archive/skill-frictions.md` — itself a catalog row with no
    /// frontmatter id. Guarding by membership would refuse all of them. Guarding by
    /// augmentation refuses none.
    ///
    /// Green before the oracle was wired, deliberately: it pins the behaviour the
    /// fix must not break while widening the guard.
    ///
    /// **The load-bearing detail is that neither fixture carries an `id:`** — that
    /// absence is the whole discriminator, so a tidy-up that "completes" either
    /// frontmatter block by adding one leaves this test passing and testing nothing.
    /// Verified on disk 2026-09-01: `docs/trackers/archive/skill-frictions.md` still has no
    /// `id:`, so the premise holds. What this test therefore does NOT cover is the
    /// file that carries one because `doc(action="create")` put it there — see
    /// `a_stamped_refusal_names_the_stamp_as_its_reason` below and
    /// `docs/issues/archive/2026-09-01-artifact-create-stamps-an-id-that-guard-locks-the-file.md`.
    #[test]
    fn a_catalogued_but_unaugmented_file_stays_directly_editable() {
        struct NothingIsAugmented;
        impl AugmentedArtifactOracle for NothingIsAugmented {
            fn is_augmented(&self, _: &std::path::Path) -> bool {
                false
            }
        }

        for (label, display, text) in [
            (
                "prose tracker",
                "docs/trackers/archive/skill-frictions.md",
                "---\nkind: tracker\nstatus: active\ntitle: Skill Frictions Tracker\n---\n\n## `/x`\n",
            ),
            (
                "plain doc",
                "docs/RELEASE.md",
                "---\nkind: unknown\nstatus: unknown\ntitle: Release & Ship Procedures\n---\n\n# Release\n",
            ),
        ] {
            let abs = std::path::PathBuf::from("/repo").join(display);
            assert!(
                guard_with_oracle(
                    display,
                    text,
                    Some(&abs),
                    Some(&NothingIsAugmented),
                    // Strictest access: these files must stay editable even for a
                    // frontmatter write, since neither is stamped, augmented or a
                    // ledger. A weaker value here would let the access narrowing
                    // supply the pass.
                    Access::FrontmatterWrite,
                )
                .is_ok(),
                "{label}: a catalogued but unaugmented file must stay directly editable"
            );
        }
    }

    /// F-51 / `docs/trackers/archive/bug-fix-session-log.md`.
    ///
    /// The oracle is per-**server**, not per-process. `OnceLock` made it the latter:
    /// `install` discarded every call after the first (`let _ = ORACLE.set(…)`), so
    /// in a test binary — where `from_parts_with_env` builds a fresh server with its
    /// own catalog at three call sites — whichever ran first pinned its catalog for
    /// the whole run, and the discarded `Err` meant nothing surfaced it.
    ///
    /// `heartbeat.rs`'s `CURRENT_OP` had already chosen last-writer-wins for this
    /// project's only other global, with the reasoning written beside it. This test
    /// pins the same semantics here.
    ///
    /// Runs against a caller-owned slot, never the process-wide `ORACLE`, so it
    /// cannot perturb a concurrent test — the same discipline as
    /// `guard_with_oracle` taking its oracle explicitly.
    #[test]
    fn installing_an_oracle_replaces_the_one_before_it() {
        use std::sync::Arc;

        struct Tagged(&'static str);
        impl AugmentedArtifactOracle for Tagged {
            fn is_augmented(&self, p: &std::path::Path) -> bool {
                p.ends_with(self.0)
            }
        }

        let slot: OracleSlot = std::sync::RwLock::new(None);
        let first: Arc<dyn AugmentedArtifactOracle> = Arc::new(Tagged("first.md"));
        let second: Arc<dyn AugmentedArtifactOracle> = Arc::new(Tagged("second.md"));

        install_into(&slot, Arc::clone(&first));
        assert!(
            Arc::ptr_eq(&read_from(&slot).expect("installed"), &first),
            "the first install must land"
        );

        install_into(&slot, Arc::clone(&second));
        assert!(
            Arc::ptr_eq(&read_from(&slot).expect("still installed"), &second),
            "a later install must REPLACE the earlier one — a discarded second install \
             makes the guard's behaviour depend on which server was built first"
        );
    }

    /// A file whose ONLY reason for refusal is the stamped `id:` must say so.
    ///
    /// Born red 2026-09-01: the `stamped` arm's `why` was the empty string, so the
    /// message read `'<path>' is a librarian-managed artifact — do not read or edit it
    /// directly` with no reason at all. That is the arm most likely to fire unintended,
    /// because `doc(action="create")` stamps every file it writes whatever its
    /// `kind` — measured that day: 57 of 120 tracked files under `docs/trackers/` and
    /// 206 across `docs/issues/` carry a stamp, a population selected by creation
    /// route rather than by any property of the file. A refusal is a negative result
    /// and `docs/trackers/ledgers/adr/2026-11-23-a-negative-result-names-the-scope-it-examined-and-stays.md` requires it to
    /// name its scope.
    ///
    /// The load-bearing fixture detail: the frontmatter carries an `id:` and **nothing
    /// else that guards** — no `entry_prefix`, and the oracle reports not-augmented.
    /// Add either and this test passes for the wrong reason, because a different arm
    /// supplies the `why`. The two precondition asserts exist to make that failure
    /// loud rather than silent.
    ///
    /// Mutation this kills: restoring `""` on the `stamped` arm, or moving the
    /// `stamped` text onto a shared fallback the other arms also reach.
    /// docs/issues/archive/2026-09-01-artifact-create-stamps-an-id-that-guard-locks-the-file.md
    #[test]
    fn a_stamped_refusal_names_the_stamp_as_its_reason() {
        struct NothingIsAugmented;
        impl AugmentedArtifactOracle for NothingIsAugmented {
            fn is_augmented(&self, _: &std::path::Path) -> bool {
                false
            }
        }

        // Exactly what `doc(action="create", kind="doc", ...)` writes: a quoted
        // id, no entry_prefix, no augmentation.
        let text = "---\nid: '23421bbc5b226368'\nkind: doc\nstatus: draft\ntitle: A teammate guide\n---\n\n## Layer 2\n\nprose\n";
        assert!(
            declared_entry_prefixes(text).is_empty(),
            "precondition: this fixture must NOT be a ledger, or the ledger arm \
             supplies the `why` and this test stops testing the stamped arm"
        );
        assert!(
            is_librarian_artifact(text),
            "precondition: the stamped predicate must be what fires here"
        );

        let abs = std::path::Path::new("/repo/docs/TEAM-ONBOARDING.md");
        let err = guard_with_oracle(
            "docs/TEAM-ONBOARDING.md",
            text,
            Some(abs),
            Some(&NothingIsAugmented),
            // A stamped-only file refuses ONLY a frontmatter write now, so this is the
            // access that still reaches the message under test.
            Access::FrontmatterWrite,
        )
        .expect_err("a stamped file is still refused — this test is about the MESSAGE");
        let re = err.downcast_ref::<RecoverableError>().unwrap();

        assert!(
            re.message.contains("stamped"),
            "the refusal must name the stamp as its reason, not refuse anonymously \
             — got: {}",
            re.message
        );
        assert!(
            re.message.contains("frontmatter"),
            "and it must name the mechanism the stamp protects (a frontmatter edit \
             does not reach the catalog), so a reader can judge whether it is \
             protecting anything on this file — got: {}",
            re.message
        );
    }

    /// The behavioural half of T-14: a file whose ONLY guard reason is the stamped
    /// `id:` must stay readable and body-editable, and must still refuse a frontmatter
    /// write.
    ///
    /// Born red 2026-09-01 on the `Read` and `BodyWrite` rows: before the change the
    /// `stamped` arm refused every access, so a plain `kind: doc` file created by
    /// `artifact(action="create")` was locked to the `artifact` API for life —
    /// `docs/TEAM-ONBOARDING.md`, a teammate-facing prose guide, was the instance that
    /// surfaced it.
    ///
    /// **The table is the test.** A single-access version cannot express this property:
    /// the claim is that the three accesses are treated *differently*, so a row that
    /// only refuses (or only permits) is satisfied by a guard that ignores `access`
    /// entirely. Both directions are needed, which is why `expect_refused` is a column
    /// rather than three separate tests.
    ///
    /// Mutations this kills:
    /// - dropping the `access != FrontmatterWrite` early return → the two permit rows fail
    /// - widening it to permit `FrontmatterWrite` too → the refuse row fails, and BL-48
    ///   drift becomes reachable through `edit_file(frontmatter=…)`
    /// - narrowing the early return to `stamped` without the `&& !augmented && !ledger`
    ///   guard → caught by `an_augmented_artifact_is_guarded_even_with_no_frontmatter_id`
    ///   and `a_declared_ledger_is_guarded_with_no_id_and_no_augmentation`, both of which
    ///   now pass `Access::Read` for exactly that reason.
    ///
    /// docs/issues/archive/2026-09-01-artifact-create-stamps-an-id-that-guard-locks-the-file.md
    #[test]
    fn a_stamped_only_file_refuses_frontmatter_writes_and_permits_reads_and_body_edits() {
        struct NothingIsAugmented;
        impl AugmentedArtifactOracle for NothingIsAugmented {
            fn is_augmented(&self, _: &std::path::Path) -> bool {
                false
            }
        }

        // Byte-for-byte what `doc(action="create", kind="doc", ...)` writes.
        let text = "---\nid: '23421bbc5b226368'\nkind: doc\nstatus: draft\ntitle: A teammate guide\n---\n\n## Layer 2\n\nprose\n";
        assert!(
            is_librarian_artifact(text) && declared_entry_prefixes(text).is_empty(),
            "precondition: stamped and NOT a ledger — otherwise this tests the ledger arm"
        );

        let abs = std::path::Path::new("/repo/docs/TEAM-ONBOARDING.md");
        for (access, expect_refused, why) in [
            (
                Access::Read,
                false,
                "a read cannot desynchronise anything, and `read_file` carries no guard \
                 at all — so refusing here never prevented the read, it only pushed the \
                 caller off the heading-addressed tool Iron Law 4 sends them to",
            ),
            (
                Access::BodyWrite,
                false,
                "the catalog indexes this file's FRONTMATTER; its body is where its own \
                 state lives, so a body edit drifts nothing",
            ),
            (
                Access::FrontmatterWrite,
                true,
                "a direct frontmatter edit never reaches the catalog, so status/tags/title \
                 drift between disk and index (BL-48) — this is the one access the stamp \
                 legitimately protects",
            ),
        ] {
            let got = guard_with_oracle(
                "docs/TEAM-ONBOARDING.md",
                text,
                Some(abs),
                Some(&NothingIsAugmented),
                access,
            );
            assert_eq!(
                got.is_err(),
                expect_refused,
                "{access:?}: expected refused={expect_refused} — {why}"
            );
        }
    }

    /// The stamped arm's refusal has to say what is now ALLOWED, not only what is not.
    ///
    /// Without this, the narrowing is invisible to the caller it was made for: they hit
    /// a refusal on a frontmatter write and have no way to learn that the read and the
    /// body edit they gave up on would both have worked. That is the shape
    /// `docs/trackers/ledgers/adr/2026-11-23-a-negative-result-names-the-scope-it-examined-and-stays.md` is about — a negative
    /// result that under-claims its own scope.
    #[test]
    fn the_stamped_hint_names_the_catalog_route_and_says_body_edits_are_allowed() {
        struct NothingIsAugmented;
        impl AugmentedArtifactOracle for NothingIsAugmented {
            fn is_augmented(&self, _: &std::path::Path) -> bool {
                false
            }
        }

        let text = "---\nid: '23421bbc5b226368'\nkind: doc\n---\n\n## A\n\nprose\n";
        let abs = std::path::Path::new("/repo/docs/TEAM-ONBOARDING.md");
        let err = guard_with_oracle(
            "docs/TEAM-ONBOARDING.md",
            text,
            Some(abs),
            Some(&NothingIsAugmented),
            Access::FrontmatterWrite,
        )
        .expect_err("a frontmatter write on a stamped file must still be refused");
        let hint = err
            .downcast_ref::<RecoverableError>()
            .unwrap()
            .hint()
            .unwrap_or_default()
            .to_string();

        assert!(
            hint.contains("doc(action=\"update\""),
            "the hint must name the route that DOES reach the catalog: {hint}"
        );
        assert!(
            hint.contains("edit_file"),
            "and it must name the tool the caller may still use for the body, or the \
             narrowing is invisible to them: {hint}"
        );
        assert!(
            !hint.contains("append_entry"),
            "a stamped non-ledger owns no id namespace: {hint}"
        );
    }
    /// Regression for the bug this hint used to cause: it named the WRONG discriminator.
    ///
    /// Until 2026-09-03 this hint read "edit_file without its `frontmatter` param, both work
    /// on this file" — a claim that is true of every call `edit_file`'s plain text grammar can
    /// make, since that grammar has no `frontmatter` param to omit, and false regardless: a
    /// text-grammar edit reaches this guard as `Access::FrontmatterWrite` unconditionally
    /// (`read_edit_target` in `src/tools/edit_file/mod.rs` — it cannot prove its `old_string`
    /// stays out of the frontmatter block), so it is refused by this very branch. Only the
    /// markdown heading grammar (`heading` + `action`) is passed `Access::BodyWrite` and
    /// reaches this file successfully. The real discriminator is grammar, not a param's
    /// presence — this test pins the corrected wording so it cannot drift back.
    /// docs/issues/archive/2026-09-03-librarian-guard-refuses-text-grammar-while-promising-it-works.md
    #[test]
    fn the_stamped_hint_names_grammar_not_the_frontmatter_param_as_the_discriminator() {
        struct NothingIsAugmented;
        impl AugmentedArtifactOracle for NothingIsAugmented {
            fn is_augmented(&self, _: &std::path::Path) -> bool {
                false
            }
        }

        let text = "---\nid: '23421bbc5b226368'\nkind: doc\n---\n\n## A\n\nprose\n";
        let abs = std::path::Path::new("/repo/docs/TEAM-ONBOARDING.md");
        let err = guard_with_oracle(
            "docs/TEAM-ONBOARDING.md",
            text,
            Some(abs),
            Some(&NothingIsAugmented),
            Access::FrontmatterWrite,
        )
        .expect_err("a frontmatter write on a stamped file must still be refused");
        let hint = err
            .downcast_ref::<RecoverableError>()
            .unwrap()
            .hint()
            .unwrap_or_default()
            .to_string();

        assert!(
            !hint.contains("without its `frontmatter` param"),
            "the old wording named the `frontmatter` param as the discriminator — that claim \
             is vacuously true of the plain text grammar (which has no such param) and does \
             not describe why it is refused: {hint}"
        );
        assert!(
            hint.contains("heading"),
            "the hint must name the markdown heading grammar as the route that DOES prove \
             it stays in the body: {hint}"
        );
        assert!(
            hint.to_lowercase().contains("text grammar")
                || hint.to_lowercase().contains("old_string"),
            "the hint must name the plain text grammar as the one that is refused, so a \
             caller who used it learns why: {hint}"
        );
    }
    /// FR-8: a caller who sent plain `old_string`/`new_string` for body text reads the hint
    /// to learn what to send instead. The hint must name the refusal first and give the body
    /// route before the frontmatter route; opening on the frontmatter route made 14 refused
    /// plain edits come back as the same call.
    #[test]
    fn the_stamped_hint_gives_the_body_route_before_the_frontmatter_route() {
        struct NothingIsAugmented;
        impl AugmentedArtifactOracle for NothingIsAugmented {
            fn is_augmented(&self, _: &std::path::Path) -> bool {
                false
            }
        }

        let text = "---\nid: '23421bbc5b226368'\nkind: doc\n---\n\n## A\n\nprose\n";
        let abs = std::path::Path::new("/repo/docs/TEAM-ONBOARDING.md");
        let err = guard_with_oracle(
            "docs/TEAM-ONBOARDING.md",
            text,
            Some(abs),
            Some(&NothingIsAugmented),
            Access::FrontmatterWrite,
        )
        .expect_err("a plain-text edit on a stamped file is refused");
        let hint = err
            .downcast_ref::<RecoverableError>()
            .unwrap()
            .hint()
            .unwrap_or_default()
            .to_string();

        assert!(
            hint.starts_with("This call is refused"),
            "the hint must open on the refusal, not on a route: {hint}"
        );
        let body = hint.find("body_edits").expect("names the body route");
        let frontmatter = hint
            .find("patch={status")
            .expect("names the frontmatter route");
        assert!(
            body < frontmatter,
            "the body route must come before the frontmatter route: {hint}"
        );
        assert!(
            hint.contains("old_string: \"...\""),
            "the body route must show the shape a plain edit maps to: {hint}"
        );
    }

    /// The refusal's own sentence must not contradict its own hint.
    ///
    /// The stamped arm permits reads and body edits, so "do not read or edit it directly" is
    /// simply false there — and it sat one line above a hint stating that reads and body edits
    /// are allowed. Found by probe rather than by review: the narrowing made `why` and `hint`
    /// access-aware and left the sentence blanket, because the sentence is a `format!` literal
    /// and not one of the two fields under edit.
    ///
    /// A TABLE over all three arms, because the claim is that the arms DIFFER. Asserting only
    /// the stamped row is satisfied by a guard that says "frontmatter" everywhere — which
    /// would under-claim on `augmented`, where reading really is wrong, and that mistake is
    /// worse than the one being fixed.
    #[test]
    fn the_refusal_sentence_scopes_itself_to_what_the_arm_actually_forbids() {
        struct Augmented(bool);
        impl AugmentedArtifactOracle for Augmented {
            fn is_augmented(&self, _: &std::path::Path) -> bool {
                self.0
            }
        }

        let cases = [
            (
                "stamped only — the file is still where its state lives",
                "id: '23421bbc5b226368'\nkind: doc",
                false,
                true,
            ),
            (
                // Load-bearing row: `augmented` means the file is a rendered snapshot, so a
                // READ is wrong too. If this ever expects the narrow wording, the fix has
                // leaked past the arm it was scoped to.
                "augmented — the file is only a snapshot of catalog params",
                "id: '23421bbc5b226368'\nkind: tracker",
                true,
                false,
            ),
            (
                // Load-bearing for the same reason via the other arm: a ledger refuses every
                // access, so the blanket sentence is the TRUE one here and must survive.
                "ledger — owns a PREFIX-N namespace",
                "kind: tracker\nentry_prefix: OB",
                false,
                false,
            ),
        ];

        for (label, frontmatter, augmented, expect_narrow) in cases {
            let text = format!("---\n{frontmatter}\n---\n\n## A\n\nprose\n");
            let err = guard_with_oracle(
                "docs/trackers/x.md",
                &text,
                Some(std::path::Path::new("/repo/docs/trackers/x.md")),
                Some(&Augmented(augmented)),
                Access::FrontmatterWrite,
            )
            .expect_err("every arm must still refuse a frontmatter write");
            let msg = err.to_string();

            if expect_narrow {
                assert!(
                    msg.contains("do not edit its frontmatter directly"),
                    "{label}: the sentence must scope itself to frontmatter: {msg}"
                );
                assert!(
                    !msg.contains("do not read"),
                    "{label}: reads are permitted on this file, so the refusal must not \
                     forbid them — it would contradict its own hint: {msg}"
                );
            } else {
                assert!(
                    msg.contains("do not read or edit it directly"),
                    "{label}: this arm refuses every access, so the blanket sentence is \
                     correct here and must NOT be narrowed: {msg}"
                );
            }
        }
    }

    /// A prose ledger declares its id namespace in frontmatter and needs no
    /// augmentation and no stamped id — `allocate_entry_id`'s own error hint says
    /// exactly that ("No augmentation and no entry_collection are needed"). So the
    /// documented way to create a ledger produced a file both existing predicates
    /// were blind to, and its `PREFIX-N` headings could be hand-written straight
    /// past the allocator.
    ///
    /// Verified before this test existed: a `entry_prefix: ZZ` file with
    /// `entry_high_water_ZZ: 3` accepted an `## ZZ-4` heading via `edit_markdown`
    /// and left the mark at 3, which is the input compaction later reads back to
    /// reissue `ZZ-4`.
    /// docs/issues/archive/2026-08-17-librarian-guard-blind-to-artifacts-with-no-frontmatter-id.md
    #[test]
    fn a_declared_ledger_is_guarded_with_no_id_and_no_augmentation() {
        struct NothingIsAugmented;
        impl AugmentedArtifactOracle for NothingIsAugmented {
            fn is_augmented(&self, _: &std::path::Path) -> bool {
                false
            }
        }

        let text = "---\nkind: tracker\nstatus: active\nentry_prefix: ZZ\nentry_high_water_ZZ: 3\n---\n\n## ZZ-3 — an entry\n";
        assert!(
            !is_librarian_artifact(text),
            "precondition: no stamped id for the text predicate to find"
        );

        let abs = std::path::Path::new("/repo/docs/trackers/probe-ledger.md");
        let err = guard_with_oracle(
            "docs/trackers/probe-ledger.md",
            text,
            Some(abs),
            Some(&NothingIsAugmented),
            // `Read` deliberately: the ledger arm still refuses every access, and this
            // row is what would fail first if a later change narrowed it by accident.
            Access::Read,
        )
        .expect_err("a declared ledger must be guarded");
        let re = err.downcast_ref::<RecoverableError>().unwrap();
        assert!(
            re.message.contains("librarian-managed artifact"),
            "got: {}",
            re.message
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
    /// prose — the heading-scoped guard the bug proposed was cut, because `body_edits`
    /// already performs a section-scoped swap on any catalog row (measured on
    /// `skill-frictions.md`, a row with no `id:` and no augmentation). So both routes
    /// must appear: `append_entry` for a new entry, `body_edits` for everything else.
    /// A hint naming only one of them is the failure mode being avoided, not a
    /// smaller version of it.
    #[test]
    fn a_ledger_refusal_names_both_the_entry_route_and_the_prose_route() {
        struct NothingIsAugmented;
        impl AugmentedArtifactOracle for NothingIsAugmented {
            fn is_augmented(&self, _: &std::path::Path) -> bool {
                false
            }
        }

        let text = "---\nkind: tracker\nentry_prefix: R\n---\n\n## Prose\n";
        let abs = std::path::Path::new("/repo/docs/trackers/recon.md");
        let err = guard_with_oracle(
            "docs/trackers/recon.md",
            text,
            Some(abs),
            Some(&NothingIsAugmented),
            Access::Read,
        )
        .expect_err("a ledger must be guarded");
        let re = err.downcast_ref::<RecoverableError>().unwrap();
        let hint = re.hint().unwrap_or_default();
        assert!(
            hint.contains("append_entry"),
            "the entry route must be named: {hint}"
        );
        assert!(
            hint.contains("body_edits"),
            "the prose route must be named: {hint}"
        );
    }

    /// The refusal of a READ of a ledger used to offer only "add an entry" and "edit anything
    /// else", so an agent that wanted to read the file got instructions for writing it. The
    /// ledger is not augmented, so `doc(action="get")` is the route that shows its body.
    /// `docs/issues/archive/2026-10-26-librarian-guard-refusals-print-a-placeholder-id-and-a-ledger-read-has-no-read-route.md`
    #[test]
    fn a_ledger_read_refusal_names_the_read_route() {
        let text = "---\nkind: template\nentry_prefix: F\n---\n\n## Prose\n";
        let err = guard_with_oracle(
            "docs/templates/session-log.md",
            text,
            None,
            None,
            Access::Read,
        )
        .expect_err("a ledger refuses every access");
        let hint = err
            .downcast_ref::<RecoverableError>()
            .unwrap()
            .hint()
            .unwrap_or_default()
            .to_string();
        assert!(
            hint.contains("doc(action=\"get\""),
            "a refused read must be told how to read: {hint}"
        );
    }

    /// A write refusal does not need the read route; it stays as narrow as it was.
    #[test]
    fn a_ledger_write_refusal_does_not_grow_a_read_route() {
        let text = "---\nkind: template\nentry_prefix: F\n---\n\n## Prose\n";
        let err = guard_with_oracle(
            "docs/templates/session-log.md",
            text,
            None,
            None,
            Access::FrontmatterWrite,
        )
        .expect_err("a ledger refuses every access");
        let hint = err
            .downcast_ref::<RecoverableError>()
            .unwrap()
            .hint()
            .unwrap_or_default()
            .to_string();
        assert!(!hint.contains("doc(action=\"get\""), "got: {hint}");
    }

    /// The hint printed the literal `id="<id>"` although the file's own frontmatter carries the
    /// id. When the guard can read it, it must name it.
    #[test]
    fn a_stamped_refusal_names_the_files_own_id_not_a_placeholder() {
        let text = "---\nid: 'abc513d3ee0f0b50'\nkind: bug\n---\n\n## Summary\n";
        let err = guard_with_oracle(
            "docs/issues/b.md",
            text,
            None,
            None,
            Access::FrontmatterWrite,
        )
        .expect_err("a frontmatter write on a stamped file is refused");
        let hint = err
            .downcast_ref::<RecoverableError>()
            .unwrap()
            .hint()
            .unwrap_or_default()
            .to_string();
        assert!(hint.contains("id=\"abc513d3ee0f0b50\""), "got: {hint}");
        assert!(
            !hint.contains("<id>"),
            "no placeholder when the id is known: {hint}"
        );
    }

    /// A ledger or an augmented tracker may carry no `id:`. The guard cannot name an id it does
    /// not have, so it must say how to find it, by the path the refused call named, and must not
    /// leave the bare `<id>` placeholder as if it were the value to type.
    #[test]
    fn a_refusal_with_no_id_in_the_file_says_how_to_find_it() {
        let text = "---\nkind: template\nentry_prefix: F\n---\n\n## Prose\n";
        let err = guard_with_oracle(
            "docs/templates/session-log.md",
            text,
            None,
            None,
            Access::FrontmatterWrite,
        )
        .expect_err("a ledger refuses every access");
        let hint = err
            .downcast_ref::<RecoverableError>()
            .unwrap()
            .hint()
            .unwrap_or_default()
            .to_string();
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
        let err = guard_with_oracle(
            "/repo/docs/templates/session-log.md",
            text,
            None,
            None,
            Access::Read,
        )
        .expect_err("a ledger refuses every access");
        let hint = err
            .downcast_ref::<RecoverableError>()
            .unwrap()
            .hint()
            .unwrap_or_default()
            .to_string();
        assert!(
            hint.contains("rel_path=\"session-log.md\""),
            "an absolute path cannot match a repo-relative rel_path: {hint}"
        );
    }

    /// The widened hint belongs to the ledger arm alone. An augmented artifact's file
    /// is a rendered snapshot of catalog params, so `body_edits` is the ONLY correct
    /// route there and offering `append_entry` beside it would be wrong; a stamped id
    /// says the frontmatter is catalog-indexed, which the ledger routing does not
    /// describe either.
    ///
    /// What each arm keeps is no longer the same, corrected 2026-09-01: the augmented
    /// arm keeps the generic hint, and the stamped arm now gets its own, naming the
    /// `doc(update)` route for frontmatter **and** saying that reads and body edits
    /// are allowed. This test is about neither of those texts — it pins only that
    /// `append_entry` does not leak out of the ledger arm, which is the property that
    /// survives both.
    #[test]
    fn the_ledger_hint_does_not_leak_into_the_augmented_or_stamped_arms() {
        struct EverythingIsAugmented;
        impl AugmentedArtifactOracle for EverythingIsAugmented {
            fn is_augmented(&self, _: &std::path::Path) -> bool {
                true
            }
        }
        struct NothingIsAugmented;
        impl AugmentedArtifactOracle for NothingIsAugmented {
            fn is_augmented(&self, _: &std::path::Path) -> bool {
                false
            }
        }

        let abs = std::path::Path::new("/repo/docs/trackers/t.md");

        // Augmented AND a declared ledger — augmentation wins, generic hint.
        let augmented_ledger = "---\nkind: tracker\nentry_prefix: R\n---\n\n## Prose\n";
        let err = guard_with_oracle(
            "docs/trackers/t.md",
            augmented_ledger,
            Some(abs),
            Some(&EverythingIsAugmented),
            Access::Read,
        )
        .expect_err("an augmented artifact must be guarded");
        let hint = err
            .downcast_ref::<RecoverableError>()
            .unwrap()
            .hint()
            .unwrap_or_default()
            .to_string();
        assert!(
            !hint.contains("append_entry"),
            "an augmented file's params live in the catalog — append_entry is not its \
             route: {hint}"
        );

        // Stamped id, not a ledger — generic hint.
        let stamped = "---\nkind: bug\nid: 0123456789abcdef\n---\n\n## Summary\n";
        let err = guard_with_oracle(
            "docs/issues/b.md",
            stamped,
            Some(abs),
            Some(&NothingIsAugmented),
            Access::FrontmatterWrite,
        )
        .expect_err("a stamped artifact must be guarded");
        let hint = err
            .downcast_ref::<RecoverableError>()
            .unwrap()
            .hint()
            .unwrap_or_default()
            .to_string();
        assert!(
            !hint.contains("append_entry"),
            "a stamped non-ledger owns no id namespace: {hint}"
        );
    }
}
