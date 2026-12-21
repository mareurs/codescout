//! `codescout box merge-entry <base> <ours> <theirs> [<path>]`: a git merge driver for box entries.
//! Git calls it with three temporary files; the result goes to `<ours>`, the branch merged into.
//!
//! The frontmatter is merged key by key and the body by `git merge-file`:
//!
//! - `log` is the union of the lines of both sides ([`merge_log`]).
//! - `status`, `status_since` and `closed` go together, with the transitions each side added to the
//!   log after the base ([`state_of`]).
//! - Any other key, and any comment between the keys, is merged three-way as one block of whole
//!   lines ([`three_way`]).
//! - A body conflict where both sides only appended to the base body is joined, the target's text
//!   first, with one `## Closed` section, last ([`join_appended`]).
//!
//! What these rules do not decide is a conflict with markers. A conflict of the body leaves a
//! frontmatter that parses; a conflict of a key puts the markers around the key, inside the
//! frontmatter, so no box verb reads the entry before a human has chosen a value.

use std::cmp::Ordering;
use std::collections::{HashMap, HashSet};
use std::ffi::OsString;
use std::io::Write as _;
use std::path::Path;
use std::process::Command;

use chrono::NaiveDate;
use serde_json::Value;

use crate::cli::hot_view::Outcome;
use crate::librarian::lifecycle::entry::parse_date;
use crate::librarian::lifecycle::log::{LogEvent, LogItem, KEY_LOG};
use crate::markdown::frontmatter;
use crate::util::markdown_fence::FenceState;

/// The text of `codescout box help merge-entry`.
pub const MERGE_ENTRY_USAGE: &str = concat!(
    "codescout box merge-entry <base> <ours> <theirs> [<path>]\n",
    "  A git merge driver for box entries: merges <theirs> into <ours> and writes the result to\n",
    "  <ours>. Git calls it, once it is set up:\n",
    "    .gitattributes (in the repository):  docs/boxes/**/*.md merge=box-entry\n",
    "    once per clone:  git config merge.box-entry.driver \"codescout box merge-entry %O %A %B %P\"\n",
    "  log: the union of both sides, each line once, the added ones by date. So a line one side\n",
    "  corrected or removed comes back.\n",
    "  status, status_since, closed: from the side that changed the status last; when both sides\n",
    "  changed it to the same status, from the earlier change, or the later one when the entry was\n",
    "  opened again between them. A conflict when both changed on one date, or when one side set them\n",
    "  with no log line that says so and the other side changed them too.\n",
    "  Any other key: three-way. Body: git merge-file; when both sides only appended, both texts are\n",
    "  kept, <ours> first, and one ## Closed section stays last.\n",
    "  A file that is no box entry is merged by git merge-file.\n",
    "  Exit: 0 clean; 1 conflict; 129 failed (<ours> is unchanged, git stops the merge).\n",
    "  The markers of a key stand in the frontmatter; a binary file has none and keeps <ours>.\n",
);

/// The short usage a refusal of the words names.
const SHORT_USAGE: &str = "codescout box merge-entry <base> <ours> <theirs> [<path>]";

/// The keys a status change sets together.
const STATE_KEYS: [&str; 3] = ["status", "closed", "status_since"];

/// The heading of the section that says why an entry was closed.
const CLOSED: &str = "Closed";

/// The exit code of a merge that did not happen. Git reads a driver's code above 128 as an error of
/// the driver: it stops the merge and leaves the work tree as it was. Every code from 1 to 128 is a
/// conflict to git, whose file a human then finds without markers.
pub(super) const FAILED: i32 = 129;

/// Answer the program's arguments `args` when they are a call of `codescout box merge-entry`: the
/// exit code, after the text is printed. `None` for any other call.
///
/// The entry of the program asks this first, before its argument parser, its runtime and its log
/// can fail with a code of their own: this command exits 0 (clean, or its help), 1 (conflict) or
/// [`FAILED`], a panic included. A merge writes `<ours>` and nothing else. Its text goes to stderr,
/// because stdout belongs to the git command that called it (`git merge-tree` prints the tree there).
pub fn merge_driver(args: &[OsString]) -> Option<i32> {
    drive(args, answer)
}

/// [`merge_driver`], with the step that answers as a parameter.
fn drive(args: &[OsString], answer: impl Fn(&[&OsString], &Path) -> Outcome) -> Option<i32> {
    let words = merge_words(args)?;
    // The hook runs before the program unwinds or aborts, so the release profile, which aborts,
    // exits with this code too.
    std::panic::set_hook(Box::new(|panic| {
        let _ = writeln!(std::io::stderr(), "NOT DONE — merge-entry broke: {panic}");
        std::process::exit(FAILED);
    }));
    let cwd = std::env::current_dir().unwrap_or_else(|_| ".".into());
    let out = answer(&words, &cwd);
    let text = out.stdout.as_bytes();
    let _ = if out.code == 0 {
        std::io::stdout().write_all(text)
    } else {
        std::io::stderr().write_all(text)
    };
    Some(out.code)
}

/// The words of a call of `codescout box merge-entry`: the flags before the key, then all that
/// follows it. `None` for any other call.
fn merge_words(args: &[OsString]) -> Option<Vec<&OsString>> {
    let mut rest = args.iter().skip(1);
    if rest.next()? != "box" {
        return None;
    }
    let mut words = Vec::new();
    loop {
        let word = rest.next()?;
        if word == "merge-entry" {
            words.extend(rest);
            return Some(words);
        }
        if !word.to_string_lossy().starts_with('-') {
            return None;
        }
        words.push(word);
        if word == "--project" {
            rest.next()?;
        }
    }
}

/// The answer to the words of a call, its paths taken from `cwd`. The text of a merge is empty; that
/// of anything else but the help says why there are no markers, and `<ours>` is as it was.
fn answer(words: &[&OsString], cwd: &Path) -> Outcome {
    if words
        .iter()
        .any(|w| w.to_str().is_some_and(super::is_help_word))
    {
        let json = words.iter().any(|w| *w == "--json");
        return Outcome {
            code: 0,
            stdout: super::help_stdout(json, MERGE_ENTRY_USAGE.to_string()),
        };
    }
    let refused = |code: i32, why: &str| Outcome {
        code,
        ..super::not_done(false, why)
    };
    let (base, ours, theirs, path) = match words[..] {
        [base, ours, theirs] => (base, ours, theirs, None),
        [base, ours, theirs, path] => (base, ours, theirs, Some(path.to_string_lossy())),
        _ => return refused(FAILED, &format!("three files are needed: {SHORT_USAGE}")),
    };
    if [base, ours, theirs]
        .iter()
        .any(|w| w.to_string_lossy().starts_with('-'))
    {
        return refused(FAILED, &format!("no flag is taken: {SHORT_USAGE}"));
    }
    let path = path.as_deref();
    match merge_files(&cwd.join(base), &cwd.join(ours), &cwd.join(theirs), path) {
        Ok(clean) => Outcome {
            code: i32::from(!clean),
            stdout: String::new(),
        },
        Err((code, why)) => {
            let kept = path.map_or_else(|| ours.to_string_lossy(), Into::into);
            refused(code, &format!("{why}; {kept} is unchanged"))
        }
    }
}

/// Merge the three files into `ours`; whether the result is clean. On an error, which is an exit code
/// and its reason, nothing is written. The reason names the entry by `path`, where git gave it: the
/// files are then temporary ones, whose names say nothing.
fn merge_files(
    base: &Path,
    ours: &Path,
    theirs: &Path,
    path: Option<&str>,
) -> Result<bool, (i32, String)> {
    let named = |version: &str, file: &Path| match path {
        Some(path) => format!("the {version} version of {path}"),
        None => file.display().to_string(),
    };
    let read = |version: &str, file: &Path| {
        std::fs::read(file)
            .map_err(|e| (FAILED, format!("cannot read {}: {e}", named(version, file))))
    };
    let (b, o, t) = (
        read("base", base)?,
        read("ours", ours)?,
        read("theirs", theirs)?,
    );
    let texts = match (
        std::str::from_utf8(&b),
        std::str::from_utf8(&o),
        std::str::from_utf8(&t),
    ) {
        (Ok(b), Ok(o), Ok(t)) if is_entry(o) && is_entry(t) => Some((b, o, t)),
        _ => None,
    };
    let (bytes, clean) = match texts {
        Some((b, o, t)) => {
            let merged = merge_entry(b, o, t).map_err(|why| (FAILED, why))?;
            (merged.text.into_bytes(), merged.clean)
        }
        None if [&b, &o, &t].into_iter().any(|bytes| is_binary(bytes)) => {
            // As git itself does: a conflict, with the version of the target kept.
            let name = path.map_or_else(|| ours.display().to_string(), str::to_string);
            return Err((
                1,
                format!("{name} is a binary file, which takes no markers"),
            ));
        }
        None => git_merge_file(base, ours, theirs).map_err(|why| (FAILED, why))?,
    };
    replace_file(ours, &bytes)
        .map_err(|e| (FAILED, format!("cannot write {}: {e}", named("ours", ours))))?;
    Ok(clean)
}

/// Whether git takes `bytes` for a binary file: a NUL among the first 8000.
fn is_binary(bytes: &[u8]) -> bool {
    bytes.iter().take(8000).any(|b| *b == 0)
}

/// Replace `path` by a rename, so a write that fails half way leaves the old bytes. Not
/// `util::fs::atomic_write`: that one takes text, and the bytes of a file that is no entry may not be
/// UTF-8; it also runs the checks and the records of an agent's own write (protected files, the
/// write observer), and this is a temporary file of git.
fn replace_file(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let dir = path.parent().unwrap_or(Path::new("."));
    let mode = std::fs::metadata(path)?.permissions();
    let mut file = tempfile::NamedTempFile::new_in(dir)?;
    file.write_all(bytes)?;
    file.as_file().set_permissions(mode)?;
    file.persist(path).map_err(|e| e.error)?;
    Ok(())
}

/// The output of `git merge-file -p` and whether it is clean.
fn git_merge_file(base: &Path, ours: &Path, theirs: &Path) -> Result<(Vec<u8>, bool), String> {
    let out = Command::new("git")
        .args([
            "merge-file",
            "-p",
            "-L",
            "ours",
            "-L",
            "base",
            "-L",
            "theirs",
        ])
        .args([ours, base, theirs])
        .output()
        .map_err(|e| format!("cannot run git merge-file: {e}"))?;
    match out.status.code() {
        Some(0) => Ok((out.stdout, true)),
        // The number of conflicts, at most 127. A failure of the command is above that.
        Some(1..=127) => Ok((out.stdout, false)),
        _ => Err(format!(
            "git merge-file failed: {}",
            String::from_utf8_lossy(&out.stderr).trim()
        )),
    }
}

/// The result of a merge. Not `clean`: the text holds conflict markers.
pub(crate) struct Merged {
    pub text: String,
    pub clean: bool,
}

/// Merge two versions of one box entry; the caller has checked that both are entries. `ours` is the
/// branch being merged into: its line ends, its key order and its spelling of an equal value stay.
/// An empty `base` is no base: both sides added the file. An error is a merge that could not run,
/// with its reason.
pub(crate) fn merge_entry(base: &str, ours: &str, theirs: &str) -> Result<Merged, String> {
    let is_crlf = |text: &str| text.starts_with("---\r\n");
    let lf = |text: &str| {
        if is_crlf(text) {
            text.replace("\r\n", "\n")
        } else {
            text.to_string()
        }
    };
    let (b, o, t) = (lf(base), lf(ours), lf(theirs));
    // A frontmatter this driver cannot cut into keys is merged as text.
    let mut merged = match merge_parts(&b, &o, &t)? {
        Some(merged) => merged,
        None => merge_text(&b, &o, &t)?,
    };
    if is_crlf(ours) {
        merged.text = merged.text.replace("\r\n", "\n").replace('\n', "\r\n");
    }
    Ok(merged)
}

/// Whether the frontmatter of `text` says `kind: entry`.
fn is_entry(text: &str) -> bool {
    frontmatter::parse(text)
        .is_ok_and(|(fm, _)| fm.is_some_and(|fm| fm.kind.as_deref() == Some("entry")))
}

/// [`merge_entry`] on texts with `\n` line ends; `None` when the frontmatter of one of them cannot
/// be cut into keys.
fn merge_parts(base: &str, ours: &str, theirs: &str) -> Result<Option<Merged>, String> {
    let docs = || {
        let b = if base.trim().is_empty() {
            None
        } else {
            Some(Doc::read(base)?)
        };
        Some((b, Doc::read(ours)?, Doc::read(theirs)?))
    };
    let Some((b, o, t)) = docs() else {
        return Ok(None);
    };
    let (keys, keys_clean) = merge_keys(b.as_ref(), &o, &t);
    let body = merge_body(b.as_ref().map(|d| d.body), o.body, t.body)?;
    let end = if o.end.ends_with('\n') || body.text.is_empty() {
        o.end
    } else {
        "---\n"
    };
    let text = format!("---\n{keys}{end}{}", body.text);
    if keys_clean && !is_entry(&text) {
        // A safety net with no known way in: every block read alone, and must read together.
        return Ok(Some(whole_conflict(ours, theirs)));
    }
    Ok(Some(Merged {
        text,
        clean: keys_clean && body.clean,
    }))
}

/// `ours` and `theirs` between conflict markers, whole.
fn markers(ours: &str, theirs: &str) -> String {
    let (ours, theirs) = (with_newline(ours), with_newline(theirs));
    format!("<<<<<<< ours\n{ours}=======\n{theirs}>>>>>>> theirs\n")
}

fn whole_conflict(ours: &str, theirs: &str) -> Merged {
    Merged {
        text: markers(ours, theirs),
        clean: false,
    }
}

/// `text` with a final newline, unless it is empty.
fn with_newline(text: &str) -> String {
    if text.is_empty() || text.ends_with('\n') {
        text.to_string()
    } else {
        format!("{text}\n")
    }
}

/// The three-way merge of three texts by `git merge-file`. When git cannot do it, both texts stand
/// between markers. Scratch files it cannot write are an error: a conflict would hide the cause.
fn merge_text(base: &str, ours: &str, theirs: &str) -> Result<Merged, String> {
    let dir = tempfile::tempdir()
        .map_err(|e| format!("cannot make a scratch folder for git merge-file: {e}"))?;
    let file = |name: &str, text: &str| {
        let path = dir.path().join(name);
        std::fs::write(&path, text)
            .map_err(|e| format!("cannot write the scratch file {}: {e}", path.display()))?;
        Ok::<_, String>(path)
    };
    let (b, o, t) = (
        file("base", base)?,
        file("ours", ours)?,
        file("theirs", theirs)?,
    );
    let merged = git_merge_file(&b, &o, &t).ok().and_then(|(bytes, clean)| {
        let text = String::from_utf8(bytes).ok()?;
        Some(Merged { text, clean })
    });
    Ok(merged.unwrap_or_else(|| whole_conflict(ours, theirs)))
}

// ---- the frontmatter ----

/// One block of whole frontmatter lines: a top-level key with its value, or the comments and blank
/// lines above one.
struct Part {
    /// The key; for the lines above a key, `#` and that key; `#` for those after the last key.
    name: String,
    text: String,
    value: Value,
}

/// An entry cut into the parts of its frontmatter and its body.
struct Doc<'a> {
    parts: Vec<Part>,
    /// The closing `---` line.
    end: &'a str,
    body: &'a str,
}

impl<'a> Doc<'a> {
    /// `None` when `text` has no frontmatter, or one whose blocks do not read, one by one, as the
    /// keys YAML reads in the whole.
    fn read(text: &'a str) -> Option<Doc<'a>> {
        let bounds = frontmatter::scan_frontmatter(text).ok()??;
        let yaml = &text[bounds.yaml_start..bounds.yaml_end];
        let mut blocks: Vec<(String, String)> = Vec::new();
        let mut above = String::new();
        for line in yaml.split_inclusive('\n') {
            if line.trim().is_empty() || line.starts_with('#') {
                above.push_str(line);
            } else if line.starts_with([' ', '\t', '-']) {
                let (_, key) = blocks.last_mut()?;
                key.push_str(&std::mem::take(&mut above));
                key.push_str(line);
            } else {
                blocks.push((std::mem::take(&mut above), line.to_string()));
            }
        }
        let mut parts: Vec<Part> = Vec::new();
        let mut read = serde_json::Map::new();
        for (lead, block) in blocks {
            let Ok(Value::Object(pair)) = serde_yml::from_str::<Value>(&block) else {
                return None;
            };
            let mut pair = pair.into_iter();
            let (Some((name, value)), None) = (pair.next(), pair.next()) else {
                return None;
            };
            if read.insert(name.clone(), value.clone()).is_some() {
                return None;
            }
            if !lead.is_empty() {
                parts.push(Part {
                    name: format!("#{name}"),
                    text: lead,
                    value: Value::Null,
                });
            }
            parts.push(Part {
                name,
                text: block,
                value,
            });
        }
        if serde_yml::from_str::<Value>(yaml).ok()? != Value::Object(read) {
            return None;
        }
        if !above.is_empty() {
            parts.push(Part {
                name: "#".to_string(),
                text: above,
                value: Value::Null,
            });
        }
        Some(Doc {
            parts,
            end: &text[bounds.yaml_end..bounds.body_start],
            body: &text[bounds.body_start..],
        })
    }

    fn part(&self, name: &str) -> Option<&Part> {
        self.parts.iter().find(|p| p.name == name)
    }

    fn value(&self, name: &str) -> Option<&Value> {
        self.part(name).map(|p| &p.value)
    }

    /// The text of the part `name`, empty when the entry has none.
    fn text(&self, name: &str) -> &str {
        self.part(name).map_or("", |p| &p.text)
    }
}

/// The merged frontmatter lines, and whether they hold no conflict.
fn merge_keys(base: Option<&Doc>, ours: &Doc, theirs: &Doc) -> (String, bool) {
    // The target's order; a key only the source has goes after the key it follows there.
    let mut names: Vec<&str> = ours.parts.iter().map(|p| p.name.as_str()).collect();
    let mut next = 0;
    for part in &theirs.parts {
        match names.iter().position(|n| *n == part.name) {
            Some(at) => next = at + 1,
            None => {
                names.insert(next, &part.name);
                next += 1;
            }
        }
    }
    let logs = Logs::read(base, ours, theirs);
    let state = state_of(base, ours, theirs, logs.as_ref());
    // The keys of an undecided state that differ: one block of markers, at the first of them.
    let mut undecided: Vec<&str> = names
        .iter()
        .copied()
        .filter(|n| STATE_KEYS.contains(n) && ours.value(n) != theirs.value(n))
        .collect();

    let mut text = String::new();
    let mut clean = true;
    for name in names {
        if name == KEY_LOG {
            if let Some(logs) = &logs {
                text.push_str(&merge_log(logs, ours.text(KEY_LOG)));
                continue;
            }
        }
        if STATE_KEYS.contains(&name) {
            match state {
                Some(side) => text.push_str(side.text(name)),
                None if ours.value(name) == theirs.value(name) => text.push_str(ours.text(name)),
                None => {
                    clean = false;
                    let block = std::mem::take(&mut undecided);
                    if !block.is_empty() {
                        let side =
                            |doc: &Doc| block.iter().map(|n| doc.text(n)).collect::<String>();
                        text.push_str(&markers(&side(ours), &side(theirs)));
                    }
                }
            }
            continue;
        }
        let (o, t) = (ours.part(name), theirs.part(name));
        match three_way(base.and_then(|b| b.part(name)), o, t) {
            Some(part) => text.push_str(part.map_or("", |p| &p.text)),
            None => {
                clean = false;
                text.push_str(&markers(ours.text(name), theirs.text(name)));
            }
        }
    }
    (text, clean)
}

/// The three-way merge of one part, whole: `None` is a conflict, `Some(None)` a part that is gone.
/// Two spellings of one value are equal, unless a comment stands in one of them.
fn three_way<'a>(
    base: Option<&Part>,
    ours: Option<&'a Part>,
    theirs: Option<&'a Part>,
) -> Option<Option<&'a Part>> {
    fn text(p: Option<&Part>) -> Option<&str> {
        p.map(|p| p.text.as_str())
    }
    fn value(p: Option<&Part>) -> Option<&Value> {
        p.map(|p| &p.value)
    }
    let (b, o, t) = (text(base), text(ours), text(theirs));
    if o == t || t == b {
        return Some(ours);
    }
    if o == b {
        return Some(theirs);
    }
    if [b, o, t].into_iter().flatten().any(|s| s.contains('#')) {
        return None;
    }
    let (b, o, t) = (value(base), value(ours), value(theirs));
    if o == t || t == b {
        Some(ours)
    } else if o == b {
        Some(theirs)
    } else {
        None
    }
}

// ---- the log and the status ----

/// One line of a log.
struct LogLine {
    /// The item as the file has it, after `- `, with no line end.
    raw: String,
    /// What the line says: the string YAML reads, or the raw text of any other item.
    said: String,
    /// How many equal lines stand above it in the same log: a second one is a line of its own.
    nth: usize,
    item: Option<LogItem>,
    date: Option<NaiveDate>,
}

impl LogLine {
    fn id(&self) -> (&str, usize) {
        (&self.said, self.nth)
    }
}

/// The lines of the log `part`, `None` when it is anything but a block list of one-line items. No
/// log is an empty one.
fn log_lines(part: Option<&Part>) -> Option<Vec<LogLine>> {
    let Some(part) = part else {
        return Some(Vec::new());
    };
    let mut lines = part.text.lines();
    let head = lines.next()?;
    let empty = Vec::new();
    let values = match &part.value {
        Value::Null => &empty,
        Value::Array(values) => values,
        _ => return None,
    };
    if values.is_empty() && lines.clone().next().is_none() && !head.contains('#') {
        return Some(Vec::new());
    }
    if head.trim_end() != "log:" {
        return None;
    }
    let indent = indent_of(&part.text);
    let mut seen: HashMap<String, usize> = HashMap::new();
    let mut out = Vec::new();
    let mut values = values.iter();
    for line in lines {
        let raw = line.strip_prefix(indent)?.strip_prefix("- ")?.trim_end();
        let said = match values.next()? {
            // A comment after the string is part of what the line says.
            Value::String(s) if !raw.contains(" #") => s.clone(),
            _ => raw.to_string(),
        };
        let nth = seen.entry(said.clone()).or_default();
        out.push(LogLine {
            raw: raw.to_string(),
            nth: *nth,
            item: LogItem::parse(&said),
            date: said.split_whitespace().next().and_then(parse_date),
            said,
        });
        *nth += 1;
    }
    values.next().is_none().then_some(out)
}

/// The indent of the items of the log text `log`: that of its second line.
fn indent_of(log: &str) -> &str {
    let first = log.lines().nth(1).unwrap_or_default();
    &first[..first.len() - first.trim_start().len()]
}

/// The three logs, when each of them reads line by line.
struct Logs {
    base: Vec<LogLine>,
    ours: Vec<LogLine>,
    theirs: Vec<LogLine>,
}

impl Logs {
    fn read(base: Option<&Doc>, ours: &Doc, theirs: &Doc) -> Option<Logs> {
        Some(Logs {
            base: log_lines(base.and_then(|b| b.part(KEY_LOG)))?,
            ours: log_lines(ours.part(KEY_LOG))?,
            theirs: log_lines(theirs.part(KEY_LOG))?,
        })
    }

    /// The lines of the base that a side still has, then the lines the sides added, each once, by
    /// date and the target's first on one date. The lines of one side keep their order, so a line
    /// with no date stays below the line above it.
    fn union(&self) -> Vec<&LogLine> {
        let (in_base, in_ours, in_theirs) = (ids(&self.base), ids(&self.ours), ids(&self.theirs));
        let mut merged: Vec<&LogLine> = self
            .base
            .iter()
            .filter(|l| in_ours.contains(&l.id()) || in_theirs.contains(&l.id()))
            .collect();
        let mut from_theirs = self
            .theirs
            .iter()
            .filter(|l| !in_base.contains(&l.id()) && !in_ours.contains(&l.id()))
            .peekable();
        for line in self.ours.iter().filter(|l| !in_base.contains(&l.id())) {
            while let Some(earlier) = from_theirs.next_if(|l| l.date < line.date) {
                merged.push(earlier);
            }
            merged.push(line);
        }
        merged.extend(from_theirs);
        merged
    }
}

fn ids(lines: &[LogLine]) -> HashSet<(&str, usize)> {
    lines.iter().map(LogLine::id).collect()
}

/// The status changes among the lines `side` added after `base`, in its order: the line, its date,
/// the status it leaves and the status it gives.
fn added_changes<'a>(
    base: &[LogLine],
    side: &'a [LogLine],
) -> Vec<(&'a LogLine, NaiveDate, &'a str, &'a str)> {
    let base = ids(base);
    side.iter()
        .filter(|l| !base.contains(&l.id()))
        .filter_map(|l| match l.item.as_ref()? {
            LogItem {
                date,
                event: LogEvent::Changed { from, to },
                ..
            } => Some((l, *date, from.as_str(), to.as_str())),
            _ => None,
        })
        .collect()
}

/// Whether a line `side` added gives the status `doc` has: the last status change does. With no base
/// every line is an added one, and the `created` line of an entry that never moved does too.
fn explained(doc: &Doc, base: Option<&Doc>, logs: &Logs, side: &[LogLine]) -> bool {
    let changed = added_changes(&logs.base, side).last().map(|c| c.3);
    let created = || {
        side.iter().find_map(|l| match &l.item.as_ref()?.event {
            LogEvent::Created { status } => Some(status.as_str()),
            _ => None,
        })
    };
    let given = changed.or_else(|| base.is_none().then(created).flatten());
    given.is_some() && doc.value("status").and_then(Value::as_str) == given
}

/// The side whose `status`, `status_since` and `closed` hold; `None` is a conflict.
///
/// A side whose three keys are those of the base, and that added no status change to the log,
/// changed nothing, and the other one holds. A side that closed the entry and opened it again is
/// back at the base's keys and still changed the status. When both changed them, the log decides
/// ([`Logs`]), so each side needs a line that gives its status: a state set by hand against
/// another change is a conflict. Then:
///
/// - Two ends in one status: the earlier change holds, because the later is a second close of a
///   closed entry. When a line after the earlier one leaves that status, the later one holds.
/// - Two different ends: the later change holds, and on one date neither.
/// - A side that only added changes the other one added too did not change the status itself.
fn state_of<'d, 'a>(
    base: Option<&Doc>,
    ours: &'d Doc<'a>,
    theirs: &'d Doc<'a>,
    logs: Option<&Logs>,
) -> Option<&'d Doc<'a>> {
    let same = |x: &Doc, y: &Doc| STATE_KEYS.iter().all(|k| x.value(k) == y.value(k));
    // A log this driver cannot read line by line shows no change, so the keys alone decide.
    let unchanged = |side: &Doc, lines: fn(&Logs) -> &[LogLine]| {
        base.is_some_and(|b| same(side, b))
            && logs.is_none_or(|l| added_changes(&l.base, lines(l)).is_empty())
    };
    if same(ours, theirs) || unchanged(theirs, |l| &l.theirs) {
        return Some(ours);
    }
    if unchanged(ours, |l| &l.ours) {
        return Some(theirs);
    }
    let logs = logs?;
    if !explained(ours, base, logs, &logs.ours) || !explained(theirs, base, logs, &logs.theirs) {
        return None;
    }
    let last_own = |side, other: &[LogLine]| {
        let (changes, other) = (added_changes(&logs.base, side), ids(other));
        let own = changes.iter().any(|(l, ..)| !other.contains(&l.id()));
        own.then(|| changes.last().copied()).flatten()
    };
    let (o, t) = match (
        last_own(&logs.ours, &logs.theirs),
        last_own(&logs.theirs, &logs.ours),
    ) {
        (Some(o), Some(t)) => (o, t),
        (Some(_), None) => return Some(ours),
        (None, Some(_)) => return Some(theirs),
        (None, None) => return None,
    };
    if o.3 != t.3 {
        return match o.1.cmp(&t.1) {
            Ordering::Greater => Some(ours),
            Ordering::Less => Some(theirs),
            Ordering::Equal => None,
        };
    }
    // In the order of the merged log, where the target's lines of one date come first.
    let union = logs.union();
    let at = |line: &LogLine| union.iter().position(|l| l.id() == line.id());
    let (first, last, from) = if at(t.0) < at(o.0) {
        (theirs, ours, at(t.0)?)
    } else {
        (ours, theirs, at(o.0)?)
    };
    let left = union[from..].iter().any(|l| {
        matches!(&l.item, Some(LogItem { event: LogEvent::Changed { from, to }, .. })
            if from == o.3 && to != o.3)
    });
    Some(if left { last } else { first })
}

/// The text of the merged log ([`Logs::union`]). `ours` is the target's log text, whose spelling and
/// indent stay.
fn merge_log(logs: &Logs, ours: &str) -> String {
    let merged = logs.union();
    if merged
        .iter()
        .map(|l| l.id())
        .eq(logs.ours.iter().map(LogLine::id))
    {
        return ours.to_string();
    }
    let spelled: HashMap<_, _> = logs.ours.iter().map(|l| (l.id(), l.raw.as_str())).collect();
    let indent = indent_of(ours);
    let mut text = format!("{KEY_LOG}:\n");
    for line in merged {
        let raw = spelled.get(&line.id()).copied().unwrap_or(&line.raw);
        text.push_str(&format!("{indent}- {raw}\n"));
    }
    text
}

// ---- the body ----

/// Merge two bodies. `base` is `None` when the entry has none, and then nothing counts as appended.
fn merge_body(base: Option<&str>, ours: &str, theirs: &str) -> Result<Merged, String> {
    // A last line with no newline differs from the same line with one, so every text gets one.
    let (b, o, t) = (
        with_newline(base.unwrap_or_default()),
        with_newline(ours),
        with_newline(theirs),
    );
    let mut merged = merge_text(&b, &o, &t)?;
    if merged.clean {
        let closed = |text: &str| Outline::of(text).closed.len();
        if closed(&merged.text) > closed(&o).max(closed(&t)) {
            // Each side closed the entry at another place of the body.
            return Ok(whole_conflict(&o, &t));
        }
    } else if let Some(text) = base.and_then(|_| join_appended(&b, &o, &t)) {
        merged = Merged { text, clean: true };
    }
    if merged.clean && !ours.is_empty() && !ours.ends_with('\n') && merged.text.ends_with('\n') {
        merged.text.pop();
    }
    Ok(merged)
}

/// The places of a body this driver looks at, code fences left out.
struct Outline {
    /// The byte offset of each `## Closed` line.
    closed: Vec<usize>,
    /// The byte offset of the last heading of level 1 or 2: a `# ` or `## ` line, or the line above
    /// an underline of `=` or `-`.
    last_heading: Option<usize>,
    /// Whether a code fence is open at the end.
    open_fence: bool,
}

impl Outline {
    fn of(body: &str) -> Outline {
        let mut fence = FenceState::new();
        let (mut closed, mut last_heading, mut at) = (Vec::new(), None, 0);
        // The line above, when it holds text an underline can make a heading of.
        let mut above: Option<usize> = None;
        for line in body.split_inclusive('\n') {
            let text = line.trim_end();
            let is_fence = fence.feed(text.trim_start());
            if !is_fence && !fence.in_fence() {
                if text.strip_prefix("## ").map(str::trim) == Some(CLOSED) {
                    closed.push(at);
                }
                if text.starts_with("## ") || text.starts_with("# ") {
                    last_heading = Some(at);
                }
                // With no text above it, a row of `-` is a thematic break.
                if above.is_some() && is_underline(text) {
                    last_heading = above;
                }
                above = (!text.is_empty()).then_some(at);
            } else {
                above = None;
            }
            at += line.len();
        }
        Outline {
            closed,
            last_heading,
            open_fence: fence.in_fence(),
        }
    }
}

/// Whether `line` is a row of `=` or of `-` that underlines a heading, indented by 3 spaces at most.
fn is_underline(line: &str) -> bool {
    let row = line.trim_start_matches(' ');
    let only = |c: char| row.chars().all(|r| r == c);
    line.len() - row.len() < 4 && !row.is_empty() && (only('=') || only('-'))
}

/// The text `side` holds after `base` (a base body with its trailing whitespace trimmed); `None`
/// when `side` changed the base text, its last line included.
fn appended<'a>(base: &str, side: &'a str) -> Option<&'a str> {
    let rest = side.strip_prefix(base)?;
    let first = rest.split('\n').next().unwrap_or_default();
    (base.is_empty() || first.trim().is_empty()).then_some(rest)
}

/// The base body, then the text each side appended to it, the target's first, then one `## Closed`
/// section with the closed text of both. `None` when a side did more than append, or when the place
/// of a text is in doubt: an open code fence, a second `## Closed` on one side or below a closed
/// base, or, with two to join, a section after one of them.
fn join_appended(base: &str, ours: &str, theirs: &str) -> Option<String> {
    let base = base.trim_end();
    let (o, t) = (appended(base, ours)?, appended(base, theirs)?);
    let (b_out, o_out, t_out) = (Outline::of(base), Outline::of(ours), Outline::of(theirs));
    if b_out.open_fence || o_out.open_fence || t_out.open_fence {
        return None;
    }
    let closed_at = |side: &Outline| match (b_out.closed.len(), side.closed.len()) {
        (0, 1) => Some(Some(side.closed[0] - base.len())),
        (b, s) if b == s => Some(None),
        _ => None,
    };
    let cut = |text: &'_ str, at: Option<usize>| at.unwrap_or(text.len());
    let (o_at, t_at) = (closed_at(&o_out)?, closed_at(&t_out)?);
    let (o_notes, o_closed) = o.split_at(cut(o, o_at));
    let (t_notes, t_closed) = t.split_at(cut(t, t_at));
    let closed = match (o_at, t_at) {
        (Some(_), Some(_)) => {
            let ends = |side: &Outline| side.last_heading == side.closed.first().copied();
            if !ends(&o_out) || !ends(&t_out) {
                return None;
            }
            let (heading, o_text) = o_closed.split_once('\n')?;
            let (_, t_text) = t_closed.split_once('\n')?;
            format!("{heading}\n{}", join_texts(o_text, t_text, true))
        }
        _ => format!("{o_closed}{t_closed}"),
    };
    let notes = join_texts(o_notes, t_notes, base.is_empty());
    let mut text = format!("{base}{}", notes.trim_end_matches('\n'));
    if !closed.is_empty() {
        text.push_str("\n\n");
        text.push_str(closed.trim_end_matches('\n'));
    }
    text.push('\n');
    Some(text)
}

/// `ours`, then `theirs`. A blank line stands between them when one stands above either, or with
/// `apart`. When one text starts with the whole of the other (a commit picked across, then more),
/// the longer one is the result. Only such a prefix is seen: equal text anywhere else, or two texts
/// that start alike and then both go on, is kept twice.
fn join_texts(ours: &str, theirs: &str, apart: bool) -> String {
    /// The blank lines above the text of `s`, and that text with no newline at its end.
    fn cut(s: &str) -> (usize, &str) {
        let mut start = 0;
        let mut blank = 0;
        for line in s.split_inclusive('\n') {
            if !line.trim().is_empty() {
                break;
            }
            start += line.len();
            blank += 1;
        }
        (blank, s[start..].trim_end_matches('\n'))
    }
    let goes_on = |long: &str, short: &str| {
        short.is_empty()
            || long
                .strip_prefix(short)
                .is_some_and(|rest| rest.is_empty() || rest.starts_with('\n'))
    };
    let ((o_blank, o), (t_blank, t)) = (cut(ours), cut(theirs));
    if goes_on(o, t) {
        return ours.to_string();
    }
    if goes_on(t, o) {
        return theirs.to_string();
    }
    // The first "blank line" ends the line the text was appended to.
    let gap = if apart || o_blank.max(t_blank) > 1 {
        "\n\n"
    } else {
        "\n"
    };
    format!("{}{gap}{t}", ours.trim_end_matches('\n'))
}

#[cfg(test)]
mod tests {
    use super::*;

    const CREATED: &str = "2026-12-01 open created codescout:aaa";

    /// An entry: the frontmatter lines `keys` between `kind: entry` and the log, the log lines (quoted
    /// as the box writes them), and the body after the closing delimiter.
    fn entry(keys: &str, log: &[&str], body: &str) -> String {
        let log: String = log.iter().map(|l| format!("- '{l}'\n")).collect();
        let log = if log.is_empty() {
            log
        } else {
            format!("log:\n{log}")
        };
        format!("---\nkind: entry\n{keys}{log}---\n{body}")
    }

    fn open_keys() -> &'static str {
        "status: open\ntitle: The lamp flickers\ncreated: 2026-12-01\nstatus_since: 2026-12-01\n"
    }

    fn closed_keys(status: &str, date: &str) -> String {
        format!(
            "status: {status}\ntitle: The lamp flickers\nclosed: {date}\ncreated: 2026-12-01\nstatus_since: {date}\n"
        )
    }

    fn change(date: &str, from: &str, to: &str, who: &str) -> String {
        format!("{date} {from} -> {to} codescout:{who}")
    }

    /// The value of `key` in the frontmatter of `text`, which must parse.
    fn value(text: &str, key: &str) -> Option<String> {
        let (fm, _) = frontmatter::parse(text).unwrap_or_else(|e| panic!("{e}\n{text}"));
        let fm = serde_json::to_value(fm.unwrap()).unwrap();
        fm.get(key).map(|v| match v {
            Value::String(s) => s.clone(),
            other => other.to_string(),
        })
    }

    fn log_of(text: &str) -> Vec<String> {
        let (fm, _) = frontmatter::parse(text).unwrap_or_else(|e| panic!("{e}\n{text}"));
        let log = fm.unwrap().extra.remove(KEY_LOG).unwrap_or_default();
        serde_json::from_value(log).unwrap()
    }

    fn clean(base: &str, ours: &str, theirs: &str) -> String {
        let m = merge_entry(base, ours, theirs).unwrap();
        assert!(m.clean, "{}", m.text);
        assert!(!m.text.contains("<<<<<<<"), "{}", m.text);
        m.text
    }

    fn conflict(base: &str, ours: &str, theirs: &str) -> String {
        let m = merge_entry(base, ours, theirs).unwrap();
        assert!(!m.clean, "{}", m.text);
        for marker in ["<<<<<<< ours\n", "=======\n", ">>>>>>> theirs\n"] {
            assert!(m.text.contains(marker), "{marker}{}", m.text);
        }
        m.text
    }

    /// The text between the first pair of conflict markers, ours and theirs. The base that git adds
    /// when the machine sets `merge.conflictStyle` is left out.
    fn sides(text: &str) -> (&str, &str) {
        let (_, rest) = text.split_once("<<<<<<< ours\n").unwrap();
        let (ours, rest) = rest.split_once("=======\n").unwrap();
        let (theirs, _) = rest.split_once(">>>>>>> theirs\n").unwrap();
        let ours = ours.split("||||||| base\n").next().unwrap();
        (ours, theirs)
    }

    // ---- log ----

    // mutation: the added lines stay in side order, a tie puts theirs first, or a shared line is
    // doubled.
    #[test]
    fn log_is_the_union_sorted_by_date_target_first_on_a_tie() {
        let base = entry(open_keys(), &[CREATED], "");
        let o1 = "2026-12-05 edited:severity codescout:ours";
        let o2 = "2026-12-09 edited:title codescout:ours";
        let t1 = "2026-12-03 edited:component codescout:theirs";
        let t2 = "2026-12-05 edited:area codescout:theirs";
        let both = "2026-12-04 edited:tags codescout:both";
        let ours = entry(open_keys(), &[CREATED, both, o1, o2], "");
        let theirs = entry(open_keys(), &[CREATED, t1, both, t2], "");
        let text = clean(&base, &ours, &theirs);
        assert_eq!(log_of(&text), [CREATED, t1, both, o1, t2, o2]);
    }

    // mutation: a line equal to an older line of the same side is dropped, so the log of a
    // same-day reopen and close ends at the wrong status.
    #[test]
    fn a_line_one_side_holds_twice_stays_twice() {
        let close = change("2026-12-05", "open", "fixed", "aaa");
        let reopen = change("2026-12-05", "fixed", "open", "aaa");
        let base = entry(&closed_keys("fixed", "2026-12-05"), &[CREATED, &close], "");
        let theirs = entry(
            &closed_keys("fixed", "2026-12-05"),
            &[CREATED, &close, &reopen, &close],
            "",
        );
        let o = "2026-12-09 edited:title codescout:ours";
        let ours = entry(
            &closed_keys("fixed", "2026-12-05"),
            &[CREATED, &close, o],
            "",
        );
        let text = clean(&base, &ours, &theirs);
        assert_eq!(log_of(&text), [CREATED, &close, &reopen, &close, o]);
    }

    // mutation: a line `LogItem::parse` rejects is dropped from the union, counts as a status
    // transition, or fails the merge (Review Focus 1). The second one reads as a YAML map.
    #[test]
    fn an_unparsable_log_line_is_kept() {
        let raw = |line: &str| {
            entry(open_keys(), &[CREATED], "").replace("\n---\n", &format!("\n{line}\n---\n"))
        };
        let base = entry(open_keys(), &[CREATED], "");
        // With ` -> ` in place of the arrow the line parses: a change from "seen again, open".
        let seen = "2026-12-04 seen again, open → fixed was wrong";
        assert!(LogItem::parse(seen).is_none());
        let theirs = raw(&format!(
            "- {seen}\n- 2026-12-05 note: by hand\n- no date here"
        ));
        let o = change("2026-12-09", "open", "known", "ours");
        let ours = entry(
            &open_keys().replace("status: open", "status: known"),
            &[CREATED, &o],
            "",
        );
        let text = clean(&base, &ours, &theirs);
        assert_eq!(value(&text, "status").as_deref(), Some("known"));
        let block = text.split_once("log:\n").unwrap().1;
        assert!(
            block.starts_with(&format!(
                "- '{CREATED}'\n- {seen}\n- 2026-12-05 note: by hand\n- no date here\n- '{o}'\n---\n"
            )),
            "{text}"
        );
    }

    // mutation: the items of the source keep their own indent, which YAML does not read.
    #[test]
    fn log_items_take_the_indent_of_the_target() {
        let base = entry(open_keys(), &[CREATED], "");
        let t = "2026-12-05 edited:area codescout:theirs";
        let o = "2026-12-06 edited:title codescout:ours";
        let ours = entry(open_keys(), &[CREATED, o], "").replace("\n- '", "\n  - '");
        let theirs = entry(open_keys(), &[CREATED, t], "");
        let text = clean(&base, &ours, &theirs);
        assert_eq!(log_of(&text), [CREATED, t, o]);
        assert!(text.contains(&format!("\n  - '{t}'\n")), "{text}");
    }

    // mutation: a log this driver cannot read line by line is merged as if it were empty, so its
    // lines are lost.
    #[test]
    fn a_log_of_another_shape_is_merged_as_one_key() {
        let flow = |items: &str| {
            entry(open_keys(), &[], "").replace("\n---\n", &format!("\nlog: [{items}]\n---\n"))
        };
        let (base, ours) = (flow("a"), flow("a, b"));
        assert_eq!(clean(&base, &ours, &base), ours);
        assert_eq!(clean(&base, &base, &ours), ours);
        let text = conflict(&base, &ours, &flow("a, c"));
        assert_eq!(sides(&text), ("log: [a, b]\n", "log: [a, c]\n"));
    }

    // ---- status, status_since, closed ----

    // mutation: the keys come from the target only, from the source only, or from the side that
    // edited last.
    #[test]
    fn status_status_since_and_closed_come_from_the_latest_transition() {
        let base = entry(open_keys(), &[CREATED], "");
        let fix = change("2026-12-13", "open", "fixed", "ours");
        let closed = entry(&closed_keys("fixed", "2026-12-13"), &[CREATED, &fix], "");
        let edit = "2026-12-12 edited:severity codescout:theirs";
        let edited = entry(open_keys(), &[CREATED, edit], "");
        for (ours, theirs) in [(&closed, &edited), (&edited, &closed)] {
            let text = clean(&base, ours, theirs);
            assert_eq!(value(&text, "status").as_deref(), Some("fixed"));
            assert_eq!(value(&text, "closed").as_deref(), Some("2026-12-13"));
            assert_eq!(value(&text, "status_since").as_deref(), Some("2026-12-13"));
            assert_eq!(log_of(&text), [CREATED, edit, &fix]);
        }
        // Two transitions to different statuses: the later one, and its missing `closed`.
        let known = change("2026-12-15", "open", "known", "theirs");
        let known = entry(
            &open_keys()
                .replace("status: open", "status: known")
                .replace("status_since: 2026-12-01", "status_since: 2026-12-15"),
            &[CREATED, &known],
            "",
        );
        for (ours, theirs) in [(&closed, &known), (&known, &closed)] {
            let text = clean(&base, ours, theirs);
            assert_eq!(value(&text, "status").as_deref(), Some("known"));
            assert_eq!(value(&text, "closed"), None, "{text}");
            assert_eq!(value(&text, "status_since").as_deref(), Some("2026-12-15"));
        }
    }

    // mutation: a side with no transition after the base gives its old `open` back.
    #[test]
    fn the_older_side_never_reopens_a_fixed_entry() {
        let base = entry(open_keys(), &[CREATED], "\nBody.\n");
        let fix = change("2026-12-02", "open", "fixed", "ours");
        let ours = entry(
            &closed_keys("fixed", "2026-12-02"),
            &[CREATED, &fix],
            "\nBody.\n",
        );
        // Later work on the branch, none of it on the status.
        let late = "2026-12-18 edited:title codescout:theirs";
        let theirs = entry(open_keys(), &[CREATED, late], "\nBody.\n\nMore.\n");
        for (a, b) in [(&ours, &theirs), (&theirs, &ours)] {
            let text = clean(&base, a, b);
            assert_eq!(value(&text, "status").as_deref(), Some("fixed"));
            assert_eq!(value(&text, "closed").as_deref(), Some("2026-12-02"));
        }
    }

    // mutation: on one date the target's status wins silently.
    #[test]
    fn two_transitions_on_one_date_that_differ_conflict() {
        let base = entry(open_keys(), &[CREATED], "");
        let side = |status: &str, who: &str| {
            entry(
                &open_keys().replace("status: open", &format!("status: {status}")),
                &[CREATED, &change("2026-12-10", "open", status, who)],
                "",
            )
        };
        let text = conflict(&base, &side("known", "ours"), &side("parked", "theirs"));
        assert_eq!(sides(&text), ("status: known\n", "status: parked\n"));
    }

    // mutation: two closing statuses on one date are read as one close.
    #[test]
    fn done_and_superseded_on_one_date_conflict() {
        let base = entry(open_keys(), &[CREATED], "");
        let side = |status: &str, who: &str| {
            entry(
                &closed_keys(status, "2026-12-17"),
                &[CREATED, &change("2026-12-17", "open", status, who)],
                "",
            )
        };
        let text = conflict(&base, &side("done", "ours"), &side("superseded", "theirs"));
        assert_eq!(sides(&text), ("status: done\n", "status: superseded\n"));
        assert_eq!(text.matches("\nclosed: 2026-12-17\n").count(), 1, "{text}");
        // Both log lines are there for the reader who decides.
        assert!(text.contains("open -> done") && text.contains("open -> superseded"));
    }

    // mutation: the later of two closes to one status gives the dates, the log is rewritten, or
    // two `## Closed` headings stay.
    #[test]
    fn two_closes_to_one_status_keep_the_earlier_close() {
        let body = "\n## Summary\n\n- It flickers.\n";
        let base = entry(open_keys(), &[CREATED], body);
        let early = change("2026-12-11", "open", "fixed", "early");
        let late = change("2026-12-18", "open", "fixed", "late");
        let a = entry(
            &closed_keys("fixed", "2026-12-11"),
            &[CREATED, &early],
            &format!("{body}\n## Closed\n\nNew bulb.\n"),
        );
        let b = entry(
            &closed_keys("fixed", "2026-12-18"),
            &[CREATED, &late],
            &format!("{body}\n## Closed\n\nChecked the socket too.\n"),
        );
        for (ours, theirs, closed) in [
            (&a, &b, "New bulb.\n\nChecked the socket too.\n"),
            (&b, &a, "Checked the socket too.\n\nNew bulb.\n"),
        ] {
            let text = clean(&base, ours, theirs);
            assert_eq!(value(&text, "status").as_deref(), Some("fixed"));
            assert_eq!(value(&text, "closed").as_deref(), Some("2026-12-11"));
            assert_eq!(value(&text, "status_since").as_deref(), Some("2026-12-11"));
            assert_eq!(log_of(&text), [CREATED, &early, &late]);
            assert!(!text.contains("fixed -> fixed"), "{text}");
            assert!(
                text.ends_with(&format!("{body}\n## Closed\n\n{closed}")),
                "{text}"
            );
        }
    }

    // mutation: the last transition of the whole log is compared, so a side that did nothing puts
    // the close date of the base back.
    #[test]
    fn a_side_that_added_no_transition_does_not_decide_the_close() {
        let first = change("2026-12-01", "open", "fixed", "base");
        let base = entry(&closed_keys("fixed", "2026-12-01"), &[CREATED, &first], "");
        let again = entry(
            &closed_keys("fixed", "2026-12-10"),
            &[
                CREATED,
                &first,
                &change("2026-12-05", "fixed", "open", "theirs"),
                &change("2026-12-10", "open", "fixed", "theirs"),
            ],
            "",
        );
        let edited = entry(
            &closed_keys("fixed", "2026-12-01"),
            &[CREATED, &first, "2026-12-07 edited:title codescout:ours"],
            "",
        );
        for (ours, theirs) in [(&edited, &again), (&again, &edited)] {
            let text = clean(&base, ours, theirs);
            assert_eq!(value(&text, "closed").as_deref(), Some("2026-12-10"));
            assert_eq!(value(&text, "status_since").as_deref(), Some("2026-12-10"));
        }
    }

    // mutation: a line both sides added counts as a transition of each, so it ties or beats the
    // side that went on from it; or the line is doubled.
    #[test]
    fn the_same_transition_on_both_sides_is_one() {
        let base = entry(open_keys(), &[CREATED], "");
        let fix = change("2026-12-10", "open", "fixed", "picked");
        let one = entry(&closed_keys("fixed", "2026-12-10"), &[CREATED, &fix], "");
        assert_eq!(clean(&base, &one, &one), one);
        // One side reopened it the same day: that is the later word, not a conflict.
        let reopen = change("2026-12-10", "fixed", "open", "theirs");
        let on = entry(
            &open_keys().replace("status_since: 2026-12-01", "status_since: 2026-12-10"),
            &[CREATED, &fix, &reopen],
            "",
        );
        for (ours, theirs) in [(&one, &on), (&on, &one)] {
            let text = clean(&base, ours, theirs);
            assert_eq!(value(&text, "status").as_deref(), Some("open"));
            assert_eq!(value(&text, "closed"), None);
            assert_eq!(log_of(&text), [CREATED, &fix, &reopen]);
        }
    }

    // mutation: of two transitions of one side on one date the first is its last.
    #[test]
    fn the_later_line_of_one_side_on_one_date_is_its_last() {
        let base = entry(open_keys(), &[CREATED], "");
        let ours = entry(
            &closed_keys("fixed", "2026-12-10"),
            &[
                CREATED,
                &change("2026-12-10", "open", "known", "ours"),
                &change("2026-12-10", "known", "fixed", "ours"),
            ],
            "",
        );
        let theirs = entry(
            &closed_keys("fixed", "2026-12-12"),
            &[CREATED, &change("2026-12-12", "open", "fixed", "theirs")],
            "",
        );
        for (a, b) in [(&ours, &theirs), (&theirs, &ours)] {
            let text = clean(&base, a, b);
            assert_eq!(value(&text, "closed").as_deref(), Some("2026-12-10"));
        }
    }

    // mutation: a status changed by hand, with no log line, is dropped when one side did it or
    // when both did it.
    #[test]
    fn a_status_changed_without_a_log_line_is_merged_three_way() {
        let base = entry(open_keys(), &[CREATED], "");
        let hand = |s: &str| base.replace("status: open", &format!("status: {s}"));
        assert_eq!(clean(&base, &hand("known"), &base), hand("known"));
        assert_eq!(clean(&base, &base, &hand("known")), hand("known"));
        let text = conflict(&base, &hand("known"), &hand("parked"));
        assert_eq!(sides(&text), ("status: known\n", "status: parked\n"));
    }

    /// The open entry moved to `status` on `date`, its log ending in `log`.
    fn moved_to(status: &str, date: &str, log: &[&str]) -> String {
        let keys = open_keys()
            .replace("status: open", &format!("status: {status}"))
            .replace("status_since: 2026-12-01", &format!("status_since: {date}"));
        entry(&keys, log, "")
    }

    /// The merge conflicts in both orders, and the markers show the whole state of both sides.
    fn states_conflict(base: &str, one: &str, other: &str) -> String {
        let keys = |text: &str| -> Vec<String> {
            let state = |l: &&str| STATE_KEYS.iter().any(|k| l.starts_with(&format!("{k}:")));
            text.lines().filter(state).map(str::to_string).collect()
        };
        let mut first = String::new();
        for (ours, theirs) in [(other, one), (one, other)] {
            first = conflict(base, ours, theirs);
            let (o, t) = sides(&first);
            for (shown, side) in [(o, ours), (t, theirs)] {
                for line in keys(side) {
                    let shared = first.lines().filter(|l| **l == line).count() == 1;
                    assert!(shown.contains(&line) || shared, "{line}\n{first}");
                }
            }
        }
        first
    }

    // mutation: a status set by hand loses to the transition of the other side, with a clean exit.
    #[test]
    fn a_hand_set_state_against_a_change_conflicts() {
        let base = entry(open_keys(), &[CREATED], "");
        let doing = change("2026-12-12", "open", "doing", "theirs");
        let theirs = moved_to("doing", "2026-12-12", &[CREATED, &doing]);
        // No log line at all.
        let ours = entry(&closed_keys("fixed", "2026-12-13"), &[CREATED], "");
        states_conflict(&base, &ours, &theirs);
        // A line the parser rejects explains nothing, and stays in the log.
        let line = "2026-12-13 open → fixed by hand";
        let ours = entry(&closed_keys("fixed", "2026-12-13"), &[CREATED, line], "");
        let text = states_conflict(&base, &ours, &theirs);
        assert!(text.contains(&format!("- '{line}'\n")), "{text}");
        assert!(text.contains(&format!("- '{doing}'\n")), "{text}");
        // Both set by hand.
        states_conflict(&base, &ours, &moved_to("parked", "2026-12-12", &[CREATED]));
    }

    // mutation: any added transition explains the status, whatever status it gives.
    #[test]
    fn a_hand_set_state_after_a_logged_change_conflicts() {
        let base = entry(open_keys(), &[CREATED], "");
        let doing = change("2026-12-10", "open", "doing", "ours");
        let ours = entry(&closed_keys("fixed", "2026-12-14"), &[CREATED, &doing], "");
        let parked = change("2026-12-12", "open", "parked", "theirs");
        let theirs = moved_to("parked", "2026-12-12", &[CREATED, &parked]);
        states_conflict(&base, &ours, &theirs);
    }

    // mutation: a side whose state is the one of the base counts as set by hand, because no line
    // of the base explains it.
    #[test]
    fn an_unexplained_state_of_the_base_is_not_set_by_hand() {
        let base = entry(&closed_keys("fixed", "2026-12-01"), &[CREATED], "");
        let open = change("2026-12-05", "fixed", "open", "theirs");
        let reopened = moved_to("open", "2026-12-05", &[CREATED, &open]);
        for (ours, theirs) in [(&base, &reopened), (&reopened, &base)] {
            assert_eq!(clean(&base, ours, theirs), reopened);
        }
    }

    // mutation: a state set by hand is a conflict, or is dropped, where the other side left the
    // state alone.
    #[test]
    fn a_hand_set_state_holds_when_the_other_side_left_it_alone() {
        let base = entry(open_keys(), &[CREATED], "\nBody.\n");
        let closed = entry(&closed_keys("fixed", "2026-12-13"), &[CREATED], "\nBody.\n");
        let edit = "2026-12-12 edited:title codescout:theirs";
        let edited = entry(open_keys(), &[CREATED, edit], "\nBody.\n\nMore.\n");
        let want = entry(
            &closed_keys("fixed", "2026-12-13"),
            &[CREATED, edit],
            "\nBody.\n\nMore.\n",
        );
        for (ours, theirs) in [(&closed, &edited), (&edited, &closed)] {
            let text = clean(&base, ours, theirs);
            for key in STATE_KEYS {
                assert_eq!(value(&text, key), value(&want, key), "{text}");
            }
            assert_eq!(log_of(&text), [CREATED, edit]);
            assert_eq!(body_of(&text), body_of(&want));
        }
    }

    // mutation: with no base, the `created` line of an entry does not explain its status, so a
    // plain open entry conflicts with its fixed twin; or a hand-set status is taken as explained.
    #[test]
    fn with_no_base_the_created_line_explains_the_status() {
        let open = entry(open_keys(), &[CREATED], "");
        let fix = change("2026-12-10", "open", "fixed", "theirs");
        let fixed = entry(&closed_keys("fixed", "2026-12-10"), &[CREATED, &fix], "");
        for (ours, theirs) in [(&open, &fixed), (&fixed, &open)] {
            let text = clean("", ours, theirs);
            assert_eq!(value(&text, "status").as_deref(), Some("fixed"));
        }
        let hand = moved_to("parked", "2026-12-12", &[CREATED]);
        states_conflict("", &hand, &fixed);
    }

    // mutation: the earlier of two closes holds although the entry was opened again after it, or any
    // change after it counts as a reopen.
    #[test]
    fn a_reopen_between_two_closes_keeps_the_later_close() {
        let base = entry(open_keys(), &[CREATED], "");
        let one = entry(
            &closed_keys("fixed", "2026-12-11"),
            &[CREATED, &change("2026-12-11", "open", "fixed", "one")],
            "",
        );
        let again = |reopened: &str| {
            entry(
                &closed_keys("fixed", "2026-12-13"),
                &[
                    CREATED,
                    &change("2026-12-10", "open", "fixed", "two"),
                    &change(reopened, "fixed", "open", "two"),
                    &change("2026-12-13", "open", "fixed", "two"),
                ],
                "",
            )
        };
        let closed = |ours: &str, theirs: &str| {
            let text = clean(&base, ours, theirs);
            assert_eq!(value(&text, "status").as_deref(), Some("fixed"));
            assert_eq!(value(&text, "closed"), value(&text, "status_since"));
            value(&text, "closed").unwrap()
        };
        let two = again("2026-12-12");
        assert_eq!(closed(&one, &two), "2026-12-13");
        assert_eq!(closed(&two, &one), "2026-12-13");
        // Reopened on the day of the other close: the target's lines of that day come first.
        let two = again("2026-12-11");
        assert_eq!(closed(&one, &two), "2026-12-13");
        assert_eq!(closed(&two, &one), "2026-12-11");
        // A change after the first close that leaves another status is no reopen.
        let slow = entry(
            &closed_keys("fixed", "2026-12-13"),
            &[
                CREATED,
                &change("2026-12-12", "open", "doing", "two"),
                &change("2026-12-13", "doing", "fixed", "two"),
            ],
            "",
        );
        assert_eq!(closed(&one, &slow), "2026-12-11");
        assert_eq!(closed(&slow, &one), "2026-12-11");
    }

    /// The entry open since 2026-12-10, closed by `ours` on `closed` and opened again on `opened`:
    /// its three keys are the base's again, and its log holds both changes.
    fn round_trip(closed: &str, opened: &str) -> String {
        let log = [
            CREATED,
            &change(closed, "open", "fixed", "ours"),
            &change(opened, "fixed", "open", "ours"),
        ];
        entry(&open_since_the_10th(), &log, "")
    }

    fn open_since_the_10th() -> String {
        open_keys().replace("status_since: 2026-12-01", "status_since: 2026-12-10")
    }

    /// The entry open since 2026-12-10, closed by `theirs` on `date`.
    fn closed_on(date: &str) -> String {
        let fix = change(date, "open", "fixed", "theirs");
        entry(&closed_keys("fixed", date), &[CREATED, &fix], "")
    }

    // mutation: a side whose three keys are the base's counts as one that changed nothing, also
    // when it closed and opened the entry again, so the other side's close holds with a clean exit
    // where the dates conflict, or where the reopen is the later change.
    #[test]
    fn a_round_trip_to_the_state_of_the_base_is_a_change() {
        let base = entry(&open_since_the_10th(), &[CREATED], "");
        // (a) The round trip and the close on one date.
        states_conflict(
            &base,
            &round_trip("2026-12-10", "2026-12-10"),
            &closed_on("2026-12-10"),
        );
        let state = |text: &str| STATE_KEYS.map(|k| value(text, k).map(|v| format!("{k}: {v}")));
        // (b) The reopen is the later change: the entry stays open.
        let trip = round_trip("2026-12-11", "2026-12-12");
        let close = closed_on("2026-12-10");
        for (ours, theirs) in [(&trip, &close), (&close, &trip)] {
            assert_eq!(state(&clean(&base, ours, theirs)), state(&trip));
        }
        // (c) The close is the later change: the entry is fixed.
        let trip = round_trip("2026-12-10", "2026-12-11");
        let close = closed_on("2026-12-12");
        for (ours, theirs) in [(&trip, &close), (&close, &trip)] {
            assert_eq!(state(&clean(&base, ours, theirs)), state(&close));
        }
    }

    // mutation: with a log this driver cannot read line by line, a side whose three keys are the
    // base's counts as changed, so the other side's new status conflicts.
    #[test]
    fn with_a_flow_style_log_the_keys_alone_say_which_side_changed() {
        let flow = |status: &str| {
            entry(&open_keys().replace("status: open", status), &[], "")
                .replace("\n---\n", "\nlog: [a, b]\n---\n")
        };
        let (base, known) = (flow("status: open"), flow("status: known"));
        for (ours, theirs) in [(&base, &known), (&known, &base)] {
            assert_eq!(&clean(&base, ours, theirs), &known);
        }
    }

    // mutation: a side that left an unexplained state of the base alone, with no log line, counts
    // as set by hand, so the other side's change, logged or by hand, conflicts.
    #[test]
    fn a_side_that_left_an_unexplained_base_alone_changed_nothing() {
        let base = entry(&closed_keys("fixed", "2026-12-01"), &[CREATED], "");
        let open = change("2026-12-05", "fixed", "open", "theirs");
        let logged = moved_to("open", "2026-12-05", &[CREATED, &open]);
        let by_hand = moved_to("open", "2026-12-05", &[CREATED]);
        for other in [&logged, &by_hand] {
            for (ours, theirs) in [(&base, other), (other, &base)] {
                assert_eq!(&clean(&base, ours, theirs), other);
            }
        }
    }

    // ---- the other keys ----

    fn with_key(line: &str) -> String {
        entry(&format!("{}{line}", open_keys()), &[CREATED], "\nBody.\n")
    }

    // mutation: the target's value wins silently, or one value is missing from the markers.
    #[test]
    fn another_key_changed_both_ways_conflicts() {
        let text = conflict(
            &with_key("severity: low\n"),
            &with_key("severity: high\n"),
            &with_key("severity: medium\n"),
        );
        assert_eq!(sides(&text), ("severity: high\n", "severity: medium\n"));
        // Markers inside the frontmatter: no tool reads this entry before a human decides.
        assert!(frontmatter::parse(&text).is_err(), "{text}");
        // A key deleted here and changed there is a conflict too.
        let text = conflict(
            &with_key("severity: low\n"),
            &with_key(""),
            &with_key("severity: medium\n"),
        );
        assert_eq!(sides(&text), ("", "severity: medium\n"));
    }

    // mutation: a key the source changed, added or deleted is left as the target has it, or the
    // target's own change is undone.
    #[test]
    fn another_key_changed_one_way_is_taken() {
        let low = with_key("severity: low\n");
        for changed in [with_key("severity: high\n"), with_key("")] {
            assert_eq!(clean(&low, &low, &changed), changed);
            assert_eq!(clean(&low, &changed, &low), changed);
        }
        // Added on one side: at the place the source has it.
        let none = with_key("");
        assert_eq!(clean(&none, &none, &low), low);
        assert_eq!(clean(&none, &low, &none), low);
        // Added on both sides: one when equal, a conflict when not.
        assert_eq!(clean(&none, &low, &low), low);
        conflict(&none, &low, &with_key("severity: high\n"));
        // Different keys on the two sides are both taken.
        let text = clean(&none, &low, &with_key("area: hall\n"));
        assert_eq!(value(&text, "severity").as_deref(), Some("low"));
        assert_eq!(value(&text, "area").as_deref(), Some("hall"));
    }

    // mutation: a key of several lines is compared or moved by its first line, so list items, the
    // text of a block scalar or the end of a quoted string are lost or land under another key.
    #[test]
    fn a_key_of_several_lines_is_one_key() {
        for (base, one, other) in [
            (
                "tags:\n- a\n- b\n",
                "tags:\n- a\n- b\n- c\n",
                "tags:\n- b\n- d\n",
            ),
            ("tags: [a]\n", "tags: [a, b]\n", "tags:\n- a\n- c\n"),
            (
                "note: |\n  one\n\n  # two\n",
                "note: |\n  one\n\n  # three\n",
                "note: |\n  four\n\n  # two\n",
            ),
            (
                "note: 'one\n\n  two'\n",
                "note: 'one\n\n  three: x'\n",
                "note: 'zero\n\n  two'\n",
            ),
        ] {
            let (b, o, t) = (with_key(base), with_key(one), with_key(other));
            assert_eq!(clean(&b, &b, &o), o);
            assert_eq!(clean(&b, &o, &b), o);
            // Beside a change of another key on the other side.
            let title = b.replace("The lamp flickers", "The lamp is dark");
            assert_eq!(
                clean(&b, &title, &o),
                o.replace("The lamp flickers", "The lamp is dark")
            );
            let text = conflict(&b, &o, &t);
            assert_eq!(sides(&text), (one, other));
        }
    }

    // mutation: a value the two sides only quote differently is a conflict.
    #[test]
    fn one_value_in_two_spellings_is_no_conflict() {
        let text = clean(
            &with_key("area: hall\n"),
            &with_key("area: 'kitchen'\n"),
            &with_key("area: kitchen\n"),
        );
        assert_eq!(text, with_key("area: 'kitchen'\n"));
    }

    // mutation: a comment line of the frontmatter is dropped or fails the merge.
    #[test]
    fn a_comment_of_the_frontmatter_is_kept() {
        let base = with_key("severity: low\n");
        let ours = with_key("# the hall one\nseverity: low\n");
        let theirs = with_key("severity: high\n# seen twice\n");
        for (a, b) in [(&ours, &theirs), (&theirs, &ours)] {
            let text = clean(&base, a, b);
            assert!(
                text.contains("\n# the hall one\nseverity: high\n"),
                "{text}"
            );
            assert!(text.contains("\n# seen twice\n"), "{text}");
        }
    }

    // mutation: an inline comment one side added is dropped, because the value beside it is equal.
    #[test]
    fn an_inline_comment_is_not_dropped() {
        let text = conflict(
            &with_key("area: hall\n"),
            &with_key("area: 'hall'\n"),
            &with_key("area: hall # upstairs\n"),
        );
        assert_eq!(sides(&text), ("area: 'hall'\n", "area: hall # upstairs\n"));
        // In the log, a line with a comment is another line than the one without it.
        let base = entry(open_keys(), &[CREATED], "");
        let theirs = base.replace("aaa'\n", "aaa' # by hand\n");
        let ours = entry(
            open_keys(),
            &[CREATED, "2026-12-05 edited:area codescout:ours"],
            "",
        );
        let text = clean(&base, &ours, &theirs);
        assert!(text.contains("aaa' # by hand\n"), "{text}");
    }

    // ---- body ----

    const BODY: &str = "\n## Summary\n\nThe lamp flickers.\n\n- hall\n- stairs\n";

    fn bodied(body: &str) -> String {
        entry(open_keys(), &[CREATED], body)
    }

    fn body_of(text: &str) -> &str {
        frontmatter::parse(text).unwrap().1
    }

    // mutation: one note is lost, theirs comes first, or the two run together in one paragraph.
    #[test]
    fn appended_notes_from_both_sides_are_kept_target_first() {
        let text = clean(
            &bodied(BODY),
            &bodied(&format!("{BODY}\n**Checked 2026-12-13:** ours.\n")),
            &bodied(&format!("{BODY}\n**Checked 2026-12-12:** theirs.\n")),
        );
        assert_eq!(
            body_of(&text),
            format!("{BODY}\n**Checked 2026-12-13:** ours.\n\n**Checked 2026-12-12:** theirs.\n")
        );
        // Items added to the list that ends the base stay one list.
        let text = clean(
            &bodied(BODY),
            &bodied(&format!("{BODY}- attic\n")),
            &bodied(&format!("{BODY}- cellar\n")),
        );
        assert_eq!(body_of(&text), format!("{BODY}- attic\n- cellar\n"));
        // An entry filed with no body.
        let text = clean(&bodied(""), &bodied("\nOne.\n"), &bodied("\nTwo.\n"));
        assert_eq!(body_of(&text), "\nOne.\n\nTwo.\n");
    }

    // mutation: a note both sides hold (a commit picked across) is doubled.
    #[test]
    fn a_note_the_other_side_holds_too_is_not_doubled() {
        let note = format!("{BODY}\n**Checked:** same.\n");
        let more = format!("{note}\n**Again:** one side.\n");
        let closed = format!("{note}\n## Closed\n\nDone.\n");
        for (ours, theirs) in [(&more, &closed), (&closed, &more)] {
            let text = clean(&bodied(BODY), &bodied(ours), &bodied(theirs));
            assert_eq!(body_of(&text), format!("{more}\n## Closed\n\nDone.\n"));
        }
    }

    // mutation: theirs' note lands after `## Closed`, or inside it.
    #[test]
    fn the_closed_section_stays_last() {
        let closed = format!("{BODY}\n**Cause:** a loose wire.\n\n## Closed\n\nNew wire.\n");
        let note = format!("{BODY}\n**Checked:** still dark.\n");
        let text = clean(&bodied(BODY), &bodied(&closed), &bodied(&note));
        assert_eq!(
            body_of(&text),
            format!("{BODY}\n**Cause:** a loose wire.\n\n**Checked:** still dark.\n\n## Closed\n\nNew wire.\n")
        );
        let text = clean(&bodied(BODY), &bodied(&note), &bodied(&closed));
        assert_eq!(
            body_of(&text),
            format!("{BODY}\n**Checked:** still dark.\n\n**Cause:** a loose wire.\n\n## Closed\n\nNew wire.\n")
        );
    }

    // mutation: the heading is looked for without the fences, so a note is cut at an example.
    #[test]
    fn a_closed_heading_in_a_code_fence_is_text() {
        let note = format!("{BODY}\nThe form:\n\n```\n## Closed\n\nwhy\n```\n\nEnd of ours.\n");
        let other = format!("{BODY}\n**Checked:** theirs.\n");
        let text = clean(&bodied(BODY), &bodied(&note), &bodied(&other));
        assert_eq!(body_of(&text), format!("{note}\n**Checked:** theirs.\n"));
    }

    // mutation: text is appended after a fence that is still open, where it reads as code.
    #[test]
    fn an_open_code_fence_at_the_end_of_a_side_conflicts() {
        conflict(
            &bodied(BODY),
            &bodied(&format!("{BODY}\n```\nlog of ours\n")),
            &bodied(&format!("{BODY}\n**Checked:** theirs.\n")),
        );
    }

    // mutation: a shape the one-`## Closed` rule cannot place is joined anyway.
    #[test]
    fn a_second_closed_section_the_rule_cannot_place_conflicts() {
        // The base is closed already, and a side appended another one.
        let base = format!("{BODY}\n## Closed\n\nFirst.\n");
        conflict(
            &bodied(&base),
            &bodied(&format!("{base}\n## Closed\n\nSecond.\n")),
            &bodied(&format!("{base}\n**Checked:** theirs.\n")),
        );
        // Both closed, and a section follows on one side: the closed text of the other would be
        // read as part of it.
        conflict(
            &bodied(BODY),
            &bodied(&format!(
                "{BODY}\n## Closed\n\nOurs.\n\n## Later\n\nMore.\n"
            )),
            &bodied(&format!("{BODY}\n## Closed\n\nTheirs.\n")),
        );
        // Text both sides add below the `## Closed` of the base stays in it.
        let text = clean(
            &bodied(&base),
            &bodied(&format!("{base}\nOurs.\n")),
            &bodied(&format!("{base}\nTheirs.\n")),
        );
        assert_eq!(body_of(&text), format!("{base}\nOurs.\n\nTheirs.\n"));
    }

    // mutation: a heading made by an underline is not seen, so the closed text of the other side
    // lands under it.
    #[test]
    fn an_underlined_heading_after_closed_conflicts() {
        let theirs = bodied(&format!("{BODY}\n## Closed\n\nTheirs.\n"));
        for line in ["---------", "===", "  ---  "] {
            let ours = bodied(&format!(
                "{BODY}\n## Closed\n\nOurs.\n\nFollow-up\n{line}\nMore.\n"
            ));
            conflict(&bodied(BODY), &ours, &theirs);
            conflict(&bodied(BODY), &theirs, &ours);
        }
    }

    // mutation: a thematic break, or a row of dashes in a code fence, counts as a heading.
    #[test]
    fn a_thematic_break_after_closed_is_text() {
        let theirs = bodied(&format!("{BODY}\n## Closed\n\nTheirs.\n"));
        for rest in [
            "Ours.\n\n---\n\nMore.",
            "Ours.\n```\nrow\n---\n```\n---\n\nMore.",
        ] {
            let ours = bodied(&format!("{BODY}\n## Closed\n\n{rest}\n"));
            let text = clean(&bodied(BODY), &ours, &theirs);
            assert_eq!(
                body_of(&text),
                format!("{BODY}\n## Closed\n\n{rest}\n\nTheirs.\n")
            );
        }
    }

    // mutation: two `## Closed` sections that git puts at two places without a conflict pass as
    // clean.
    #[test]
    fn a_closed_section_at_two_places_conflicts() {
        let long = "\nOne.\n\nTwo.\n\nThree.\n\nFour.\n";
        let text = conflict(
            &bodied(long),
            &bodied(&long.replace("Two.\n", "Two.\n\n## Closed\n\nOurs.\n")),
            &bodied(&format!("{long}\n## Closed\n\nTheirs.\n")),
        );
        assert!(text.contains("Ours.") && text.contains("Theirs."), "{text}");
    }

    // mutation: an edit of the base text counts as appended, the markers are dropped, or the
    // markers of the body reach the frontmatter.
    #[test]
    fn an_edit_inside_the_base_body_keeps_markers() {
        let fix = change("2026-12-13", "open", "fixed", "ours");
        let base = bodied(BODY);
        let ours = entry(
            &closed_keys("fixed", "2026-12-13"),
            &[CREATED, &fix],
            &BODY.replace("flickers", "is dark"),
        );
        let text = conflict(&base, &ours, &bodied(&BODY.replace("flickers", "hums")));
        let (o, t) = sides(&text);
        assert!(o.contains("is dark") && t.contains("hums"), "{text}");
        assert_eq!(value(&text, "status").as_deref(), Some("fixed"), "{text}");
        // The last line of the base grew: no new line was appended.
        conflict(
            &base,
            &bodied(&BODY.replace("- stairs\n", "- stairs and attic\n")),
            &bodied(&format!("{BODY}\n**Checked:** theirs.\n")),
        );
    }

    // mutation: with no base every body counts as appended to nothing, so the text is doubled.
    #[test]
    fn no_base_never_counts_as_appended() {
        let t = "2026-12-05 edited:area codescout:theirs";
        let ours = entry(open_keys(), &[CREATED], &format!("{BODY}\nOurs.\n"));
        let theirs = entry(
            &format!("{}area: hall\n", open_keys()),
            &[CREATED, t],
            &format!("{BODY}\nTheirs.\n"),
        );
        let text = conflict("", &ours, &theirs);
        let (o, s) = sides(&text);
        assert!(o.ends_with("Ours.\n") && !o.contains("Theirs."), "{text}");
        assert!(s.ends_with("Theirs.\n") && !s.contains("Ours."), "{text}");
        assert_eq!(value(&text, "area").as_deref(), Some("hall"));
        assert_eq!(log_of(&text), [CREATED, t]);
        // Two entries that share no line.
        conflict("", &bodied("One.\n"), &bodied("Two.\n"));
        // The same entry on both sides is no conflict.
        assert_eq!(clean("", &ours, &ours), ours);
    }

    // mutation: CRLF or a missing final newline makes every line differ, or the output takes the
    // line ends of the source (Review Focus 2).
    #[test]
    fn crlf_and_no_final_newline_merge_clean() {
        let fix = change("2026-12-13", "open", "fixed", "ours");
        let base = bodied(BODY);
        let ours = entry(
            &closed_keys("fixed", "2026-12-13"),
            &[CREATED, &fix],
            &format!("{BODY}\nOurs.\n"),
        );
        let theirs = bodied(&format!("{BODY}\nTheirs.\n"));
        let want = clean(&base, &ours, &theirs);
        let crlf = |s: &str| s.replace('\n', "\r\n");
        assert_eq!(
            clean(&crlf(&base), &crlf(&ours), &crlf(&theirs)),
            crlf(&want)
        );
        assert_eq!(clean(&base, &crlf(&ours), &theirs), crlf(&want));
        assert_eq!(clean(&base, &ours, &crlf(&theirs)), want);
        // No final newline anywhere: the target's end is kept.
        let cut = |s: &str| s.trim_end().to_string();
        assert_eq!(clean(&cut(&base), &cut(&ours), &cut(&theirs)), cut(&want));
        assert_eq!(clean(&cut(&base), &ours, &cut(&theirs)), want);
        assert_eq!(
            clean(&crlf(&cut(&base)), &crlf(&cut(&ours)), &crlf(&cut(&theirs))),
            crlf(&cut(&want))
        );
        // A last line that lost or won only its newline is not an edit of the text.
        let edited = base.replace("- stairs", "- attic");
        assert_eq!(clean(&base, &cut(&base), &edited), cut(&edited));
    }

    // mutation: any of the parts of a common merge, taken together: a fix on the target and a note
    // on the branch.
    #[test]
    fn a_fixed_entry_and_a_branch_note_merge_clean() {
        let body = "\n## Summary\n\nThe hall lamp flickers.\n\n## Where\n\n- switch: `hall/switch.rs`\n- tests: `hall/tests.rs`\n";
        let edit = "2026-12-02 edited:severity codescout:aaa";
        let keys = |status: &str, closed: &str, since: &str| {
            format!("status: {status}\ntitle: The lamp flickers\n{closed}created: 2026-12-01\nentry_kind: bug\nseverity: high\nstatus_since: {since}\n")
        };
        let log_base = [CREATED, edit];
        let base = entry(&keys("open", "", "2026-12-01"), &log_base, body);
        let fix = change("2026-12-13", "open", "fixed", "bbb");
        let ours_note =
            "**Checked 2026-12-13: the new switch is in, one check is left.** Tests pass.";
        let theirs_note = "**Checked 2026-12-12 (read, not run):** still true.";
        let ours = entry(
            &keys("fixed", "closed: 2026-12-13\n", "2026-12-13"),
            &[CREATED, edit, &fix],
            &format!("{body}\n{ours_note}\n\n## Closed\n\nFixed by the new switch.\n"),
        );
        let theirs = entry(
            &keys("open", "", "2026-12-01"),
            &log_base,
            &format!("{body}\n{theirs_note}\n"),
        );
        let text = clean(&base, &ours, &theirs);
        assert_eq!(
            text,
            entry(
                &keys("fixed", "closed: 2026-12-13\n", "2026-12-13"),
                &[CREATED, edit, &fix],
                &format!("{body}\n{ours_note}\n\n{theirs_note}\n\n## Closed\n\nFixed by the new switch.\n"),
            )
        );
    }

    // ---- the command ----

    fn run_on(dir: &Path, names: &[&str]) -> Outcome {
        let words: Vec<OsString> = names.iter().map(OsString::from).collect();
        answer(&words.iter().collect::<Vec<_>>(), dir)
    }

    fn files(base: &[u8], ours: &[u8], theirs: &[u8]) -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        for (name, bytes) in [("base", base), ("ours", ours), ("theirs", theirs)] {
            std::fs::write(dir.path().join(name), bytes).unwrap();
        }
        dir
    }

    const NAMES: [&str; 4] = ["base", "ours", "theirs", "docs/boxes/l/l/a.md"];

    // mutation: the result is written to another file, the code of a clean merge is not 0 or of a
    // conflict not 1, or the command prints on a merge (git's own output goes to that stream).
    #[test]
    fn the_command_writes_ours_and_exits_by_the_result() {
        let low = with_key("severity: low\n");
        let high = with_key("severity: high\n");
        let dir = files(low.as_bytes(), low.as_bytes(), high.as_bytes());
        for names in [&NAMES[..], &NAMES[..3]] {
            let out = run_on(dir.path(), names);
            assert_eq!((out.code, out.stdout.as_str()), (0, ""));
        }
        let read = |name: &str| std::fs::read_to_string(dir.path().join(name)).unwrap();
        assert_eq!(read("ours"), high);
        assert_eq!((read("base"), read("theirs")), (low.clone(), high.clone()));
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 3);

        let other = with_key("severity: medium\n");
        let dir = files(low.as_bytes(), other.as_bytes(), high.as_bytes());
        let out = run_on(dir.path(), &NAMES);
        assert_eq!((out.code, out.stdout.as_str()), (1, ""));
        let text = std::fs::read_to_string(dir.path().join("ours")).unwrap();
        assert_eq!(sides(&text), ("severity: medium\n", "severity: high\n"));
    }

    // mutation: the result file gets the mode of a private temporary file.
    #[cfg(unix)]
    #[test]
    fn the_mode_of_ours_stays() {
        use std::os::unix::fs::PermissionsExt;
        let dir = files(b"a\n", b"a\n", b"b\n");
        let ours = dir.path().join("ours");
        std::fs::set_permissions(&ours, std::fs::Permissions::from_mode(0o644)).unwrap();
        assert_eq!(run_on(dir.path(), &NAMES).code, 0);
        assert_eq!(std::fs::read(&ours).unwrap(), b"b\n");
        let mode = std::fs::metadata(&ours).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o644);
    }

    // mutation: a file that is no entry is refused, merged by the rules of an entry, or its
    // conflict exits 0.
    #[test]
    fn a_non_entry_falls_back_to_merge_file() {
        for head in ["", "---\nlifetime: ledger\n---\n"] {
            let doc = |a: &str, z: &str| format!("{head}{a}\n\nmiddle\n\nlonger\n\n{z}\n");
            let dir = files(
                doc("a", "z").as_bytes(),
                doc("A", "z").as_bytes(),
                doc("a", "Z").as_bytes(),
            );
            assert_eq!(run_on(dir.path(), &NAMES).code, 0);
            let text = std::fs::read_to_string(dir.path().join("ours")).unwrap();
            assert_eq!(text, doc("A", "Z"));
            // Appended on both sides: the rule of an entry would join these.
            let dir = files(
                doc("a", "z").as_bytes(),
                doc("a", "z\n\nours").as_bytes(),
                doc("a", "z\n\ntheirs").as_bytes(),
            );
            assert_eq!(run_on(dir.path(), &NAMES).code, 1);
            let text = std::fs::read_to_string(dir.path().join("ours")).unwrap();
            let (o, t) = sides(&text);
            assert_eq!((o.trim(), t.trim()), ("ours", "theirs"));
        }
        // Text that is not UTF-8 keeps its bytes.
        let dir = files(
            b"a\n\xff\nb\nc\nd\n",
            b"a\n\xff\nb\nc\nD\n",
            b"A\n\xff\nb\nc\nd\n",
        );
        assert_eq!(run_on(dir.path(), &NAMES).code, 0);
        assert_eq!(
            std::fs::read(dir.path().join("ours")).unwrap(),
            b"A\n\xff\nb\nc\nD\n"
        );
    }

    // mutation: `<ours>` is truncated before the inputs are read, or a failure exits 0.
    #[test]
    fn a_failed_merge_never_leaves_ours_empty() {
        let low = with_key("severity: low\n");
        for bytes in [low.as_bytes(), b"no entry\n"] {
            let dir = files(bytes, bytes, bytes);
            for names in [
                ["base", "ours", "missing", "p"],
                ["missing", "ours", "theirs", "p"],
            ] {
                let out = run_on(dir.path(), &names);
                assert_eq!(out.code, 129, "{}", out.stdout);
                assert!(out.stdout.starts_with("NOT DONE — "), "{}", out.stdout);
                assert_eq!(std::fs::read(dir.path().join("ours")).unwrap(), bytes);
            }
            let out = run_on(dir.path(), &["base", "ours"]);
            assert_eq!(out.code, 129);
            assert!(
                out.stdout
                    .contains("codescout box merge-entry <base> <ours> <theirs>"),
                "{}",
                out.stdout
            );
        }
        // No markers fit in a binary file: a conflict, with the target's version kept.
        let dir = files(b"a\0\n", b"b\0\n", b"c\0\n");
        let out = run_on(dir.path(), &NAMES);
        assert_eq!(out.code, 1);
        assert!(
            out.stdout.contains("docs/boxes/l/l/a.md is a binary file"),
            "{}",
            out.stdout
        );
        assert_eq!(std::fs::read(dir.path().join("ours")).unwrap(), b"b\0\n");
    }

    // mutation: a panic of the driver keeps the 101 of the language, which git reads as a conflict.
    // The child process is this test again: the step that panics is handed in here, so the program
    // holds no way to make one.
    #[test]
    fn a_panic_exits_129() {
        const CHILD: &str = "CODESCOUT_TEST_MERGE_ENTRY_PANIC";
        if std::env::var_os(CHILD).is_some() {
            let args = ["codescout", "box", "merge-entry"].map(OsString::from);
            drive(&args, |_, _| panic!("the lamp broke"));
            unreachable!();
        }
        let out = Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "--nocapture"])
            .arg("cli::boxes::merge_entry::tests::a_panic_exits_129")
            .env(CHILD, "1")
            .output()
            .unwrap();
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert_eq!(out.status.code(), Some(129), "{stderr}");
        assert!(
            stderr.contains("NOT DONE — merge-entry broke: "),
            "{stderr}"
        );
        assert!(stderr.contains("the lamp broke"), "{stderr}");
    }

    // mutation: another call is taken for a merge, or a call of the driver goes to the parser.
    #[test]
    fn the_words_of_a_merge_are_read_before_the_parser() {
        let words = |line: &str| {
            let args: Vec<OsString> = line.split(' ').map(OsString::from).collect();
            let words = merge_words(&args)?;
            let words: Vec<_> = words.iter().map(|w| w.to_string_lossy()).collect();
            Some(words.join(" "))
        };
        for (line, want) in [
            ("codescout box merge-entry b o t", Some("b o t")),
            ("codescout box merge-entry", Some("")),
            ("codescout box --json merge-entry b", Some("--json b")),
            (
                "codescout box --project x merge-entry b",
                Some("--project b"),
            ),
            ("codescout box help merge-entry", None),
            ("codescout box --project merge-entry", None),
            ("codescout box quality/bugs find merge-entry", None),
            ("codescout box", None),
            ("codescout merge-entry b o t", None),
            ("codescout", None),
        ] {
            assert_eq!(words(line).as_deref(), want, "{line}");
        }
    }

    // mutation: a refusal names the temporary files of git where the entry's path is known, or
    // names no file where it is not.
    #[test]
    fn a_refusal_names_the_entry_when_git_gave_its_path() {
        let low = with_key("severity: low\n");
        let dir = files(low.as_bytes(), low.as_bytes(), low.as_bytes());
        let path = "docs/boxes/l/l/a.md";
        for (names, version) in [
            (["gone", "ours", "theirs", path], "base"),
            (["base", "gone", "theirs", path], "ours"),
            (["base", "ours", "gone", path], "theirs"),
        ] {
            let said = run_on(dir.path(), &names).stdout;
            let want = format!("NOT DONE — cannot read the {version} version of {path}: ");
            assert!(said.starts_with(&want), "{said}");
            assert!(
                said.ends_with(&format!("; {path} is unchanged\n")),
                "{said}"
            );
            assert!(!said.contains("gone"), "{said}");
        }
        let said = run_on(dir.path(), &["base", "ours", "gone"]).stdout;
        assert!(said.starts_with("NOT DONE — cannot read "), "{said}");
        assert!(said.contains("gone: "), "{said}");
        assert!(said.ends_with("; ours is unchanged\n"), "{said}");
    }

    // mutation: the setup lines or the rule of the log leave the help, or the root help does not name the command.
    #[test]
    fn the_help_names_the_setup() {
        for line in [
            "docs/boxes/**/*.md merge=box-entry",
            "git config merge.box-entry.driver \"codescout box merge-entry %O %A %B %P\"",
            "corrected or removed comes back",
            "  Exit: 0 clean; 1 conflict; 129 failed",
        ] {
            assert!(MERGE_ENTRY_USAGE.contains(line), "{MERGE_ENTRY_USAGE}");
        }
        assert!(super::super::core::ROOT_HELP.contains("codescout box merge-entry"));
    }

    // mutation: the help test reads a literal `--help` and not `super::is_help_word`, and `-h` is lost.
    #[test]
    fn both_help_words_print_the_usage_and_merge_nothing() {
        for word in ["--help", "-h"] {
            let out = run_on(Path::new("."), &[word]);
            assert_eq!(out.code, 0, "{word}: {out:?}");
            assert!(
                out.stdout.contains("docs/boxes/**/*.md merge=box-entry"),
                "{word}: {out:?}"
            );
        }
    }
}
