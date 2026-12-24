//! `edit_file` tool and language-aware edit helpers.

use anyhow::Result;
use serde_json::{json, Value};

use super::{parse_bool_param, Tool, ToolContext};
use crate::tools::edit_repair::{
    decode_literal_escapes, decode_literal_escapes_incl_quotes, finalize_edit_content,
    RepairResult, REPAIR_NOTE,
};
use crate::tools::write_report::{annotate, changed_lines, syntax_checked};
use crate::util::text::{leading_ws, reindent_block};

/// Returns definition keywords for a specific language.
/// Only includes keywords that actually introduce definitions in that language.
fn def_keywords_for_lang(lang: &str) -> &'static [&'static str] {
    match lang {
        "rust" => &["fn ", "async fn ", "struct ", "impl ", "trait ", "enum "],
        "python" => &["def ", "async def ", "class "],
        "go" => &["func ", "struct ", "interface "],
        "typescript" | "tsx" | "javascript" | "jsx" => &[
            "function ",
            "async function ",
            "class ",
            "interface ",
            "enum ",
        ],
        "java" => &["class ", "interface ", "enum "],
        "kotlin" => &["fun ", "class ", "interface ", "enum "],
        "c" | "cpp" => &["struct ", "class ", "enum "],
        "csharp" => &["class ", "struct ", "interface ", "enum "],
        "ruby" => &["def ", "class "],
        _ => &[],
    }
}

/// True when `needle` occurs in `line` starting at a word boundary.
///
/// Every keyword in [`def_keywords_for_lang`] carries a trailing space, which
/// supplies the *right*-hand boundary. Nothing supplied the left one, so a plain
/// `contains` matched a keyword buried inside an identifier: `let via_trait = …`
/// matched `trait `, `let my_fn = …` matched `fn `, `self.inner_impl (x)` matched
/// `impl `. Each was reported as a structural rewrite and refused, and the only
/// way through was to rename the variable.
///
/// The guard's error asymmetry is deliberate: a false positive costs a caller one
/// rejected edit, a false negative risks the LSP range corruption this guard
/// exists to prevent (BUG-027). So this narrows the match only where it is
/// unambiguous — a preceding `[A-Za-z0-9_]` means the keyword is part of a longer
/// identifier and cannot be introducing a definition.
///
/// **This function still matches a keyword inside a string literal or a comment**,
/// and deliberately so: the preceding `"` or `/` is not a word character, which is
/// the correct answer to the question *this* function asks. Those spans no longer
/// reach it — [`find_def_keyword`] blanks them first via
/// [`crate::util::text::blank_non_code`]. Kept as a boundary test rather than
/// taught about literals, because a matcher that also parses is two things.
///
/// One residual remains here: a preceding **non-ASCII** character reads as a
/// non-word boundary, so a unicode identifier ending in a keyword still matches.
/// Rust permits those; they are vanishingly rare next to the cost of getting the
/// common case wrong.
fn contains_def_keyword_at_word_start(line: &str, needle: &str) -> bool {
    let bytes = line.as_bytes();
    let mut from = 0usize;
    while let Some(rel) = line[from..].find(needle) {
        let at = from + rel;
        let preceded_by_word_char = at
            .checked_sub(1)
            .map(|i| bytes[i] == b'_' || bytes[i].is_ascii_alphanumeric())
            .unwrap_or(false);
        if !preceded_by_word_char {
            return true;
        }
        // Needles are ASCII, so `at + 1` is a char boundary.
        from = at + 1;
    }
    false
}

/// Returns the matched definition keyword for error reporting, if any.
///
/// Scans only the CODE spans of each line. Comments and string literals are blanked
/// first ([`crate::util::text::blank_non_code`]), because a keyword in prose defines
/// nothing — `1 // mentions a fn` and `s.contains("fn ")` both used to refuse, with
/// no way to express the edit at all once it spanned more than one line.
///
/// The line-leading filter below is kept on top of the mask rather than replaced by
/// it. Blanking already subsumes the `//` and `#` cases, but `/*` and `*` are block
/// comments the scanner does not model, so dropping the filter would newly admit
/// them — a false negative, and § the module header's asymmetry says that is the
/// direction that corrupts.
fn find_def_keyword(s: &str, lang: &str) -> Option<&'static str> {
    let keywords = def_keywords_for_lang(lang);
    if keywords.is_empty() {
        return None;
    }
    let masked = crate::util::text::blank_non_code(s, line_comment_tokens(lang));
    masked
        .lines()
        .filter(|line| {
            let t = line.trim_start();
            !t.starts_with("//")
                && !t.starts_with("/*")
                && !t.starts_with('*')
                && !t.starts_with('#')
        })
        .find_map(|line| {
            keywords
                .iter()
                .find(|kw| contains_def_keyword_at_word_start(line, kw))
                .copied()
        })
}

/// The line-comment opener(s) for a language, for masking trailing comments.
///
/// Covers exactly the languages [`def_keywords_for_lang`] answers for — anything
/// else returns no keywords and never reaches here. `//` is the default rather than
/// the empty set because an unknown C-family dialect is likelier than one with no
/// line comment at all, and over-blanking a comment only costs a missed refusal on
/// text that was already prose.
fn line_comment_tokens(lang: &str) -> &'static [&'static str] {
    match lang {
        "python" | "ruby" => &["#"],
        _ => &["//"],
    }
}

/// Lines present in `from` but not (byte-identical) in `to`. Restricts the
/// structural-keyword check to the lines an edit actually adds or removes — a
/// keyword on an unchanged context line is an anchor, not a rewrite.
fn lines_only_in<'a>(from: &'a str, to: &str) -> Vec<&'a str> {
    let to_lines: std::collections::HashSet<&str> = to.lines().collect();
    from.lines().filter(|l| !to_lines.contains(l)).collect()
}

#[derive(Debug, Clone, PartialEq)]
struct NormWindow {
    start_line: usize,
    end_line: usize,
    start_byte: usize,
    end_byte: usize,
}

fn split_old_lines(old_string: &str) -> Vec<&str> {
    let mut v: Vec<&str> = old_string.split('\n').collect();
    if v.len() > 1 && v.last() == Some(&"") {
        v.pop();
    }
    v
}

fn find_normalized_windows(content: &str, old_string: &str) -> Vec<NormWindow> {
    let old_lines = split_old_lines(old_string);
    let k = old_lines.len();
    if k == 0 {
        return Vec::new();
    }
    let mut spans: Vec<(&str, usize, usize)> = Vec::new();
    let mut offset = 0usize;
    for raw in content.split_inclusive('\n') {
        let text = raw.strip_suffix('\n').unwrap_or(raw);
        spans.push((text, offset, offset + text.len()));
        offset += raw.len();
    }
    let mut out = Vec::new();
    if spans.len() < k {
        return out;
    }
    for i in 0..=(spans.len() - k) {
        if (0..k).all(|j| spans[i + j].0.trim() == old_lines[j].trim()) {
            out.push(NormWindow {
                start_line: i + 1,
                end_line: i + k,
                start_byte: spans[i].1,
                end_byte: spans[i + k - 1].2,
            });
        }
    }
    out
}

/// Byte-exact except for a lone trailing `\r` per line — unlike
/// [`find_normalized_windows`], this never `.trim()`s leading whitespace, so it cannot
/// erase or shift indentation. Safe to run even for [`indentation_significant`]
/// languages (Python/YAML/Haskell), where the trim-based fallback is deliberately
/// disabled.
///
/// Exists for the common real-world case: a Windows-checked-out file has `\r\n` line
/// endings (`core.autocrlf=true` materializes CRLF in the working tree while git's
/// index stores LF — `git ls-files --eol` shows `i/lf w/crlf`), but a multi-line
/// `old_string` arrives with bare `\n` newlines (the normal shape for an MCP payload).
/// The initial exact byte match then fails on every line boundary in the file,
/// regardless of language — confirmed 2026-07-08 against Mercury BOM's `.py` files,
/// where `indentation_significant` additionally blocked the trim-based fallback,
/// leaving no recovery path at all.
fn find_crlf_tolerant_windows(content: &str, old_string: &str) -> Vec<NormWindow> {
    let old_lines: Vec<&str> = old_string
        .split('\n')
        .map(|l| l.strip_suffix('\r').unwrap_or(l))
        .collect();
    let k = old_lines.len();
    if k == 0 {
        return Vec::new();
    }
    let mut spans: Vec<(&str, usize, usize)> = Vec::new();
    let mut offset = 0usize;
    for raw in content.split_inclusive('\n') {
        let no_lf = raw.strip_suffix('\n').unwrap_or(raw);
        let text = no_lf.strip_suffix('\r').unwrap_or(no_lf);
        spans.push((text, offset, offset + text.len()));
        offset += raw.len();
    }
    let mut out = Vec::new();
    if spans.len() < k {
        return out;
    }
    for i in 0..=(spans.len() - k) {
        if (0..k).all(|j| spans[i + j].0 == old_lines[j]) {
            out.push(NormWindow {
                start_line: i + 1,
                end_line: i + k,
                start_byte: spans[i].1,
                end_byte: spans[i + k - 1].2,
            });
        }
    }
    out
}

/// Windows kept when several tie on the score; the closest text among them wins.
const NEAREST_TIE_WINDOWS: usize = 200;
/// A one-line `old_string` is searched by its characters when it has at least this many (a
/// shorter one allows no wrong character at the ratio of `NEAR_MISS_RATIO`) and at most
/// `NEAREST_FRAGMENT_CHARS`.
const NEAREST_FRAGMENT_MIN: usize = 10;
const NEAREST_FRAGMENT_CHARS: usize = 200;
/// A several-line `old_string` of more characters than this is not searched by its characters.
const NEAREST_WINDOW_CHARS: usize = 2000;

/// The most characters that may differ in `n` for the text to still be at least `NEAR_MISS_RATIO`
/// similar.
fn near_miss_allowed(n: usize) -> usize {
    ((n as f64) * (1.0 - NEAR_MISS_RATIO) + 1e-9).floor() as usize
}

/// The lines trimmed and joined with `\n`: the text the hint compares, whatever the indentation.
fn trimmed_joined<S: AsRef<str>>(lines: &[S]) -> String {
    lines
        .iter()
        .map(|l| l.as_ref().trim())
        .collect::<Vec<_>>()
        .join("\n")
}

/// Best-effort nearest window for an error hint when no unique normalized match
/// exists. Returns (start_line, end_line, actual_text) of the content window with
/// the highest count of normalized-matching lines against `old_string`. A blank line of
/// `old_string` does not score (it equals every blank line of the file), and a tie goes to
/// the window whose text is closest. When no line is equal, a near miss by characters is
/// looked for (`near_miss_window_start`).
fn nearest_window_hint(content: &str, old_string: &str) -> Option<(usize, usize, String)> {
    let old_lines = split_old_lines(old_string);
    let k = old_lines.len();
    if k == 0 {
        return None;
    }
    let lines: Vec<&str> = content.lines().collect();
    if lines.len() < k {
        return None;
    }
    let mut best_score = 0usize;
    let mut tied: Vec<usize> = Vec::new();
    for i in 0..=(lines.len() - k) {
        let score = (0..k)
            .filter(|&j| {
                let wanted = old_lines[j].trim();
                !wanted.is_empty() && lines[i + j].trim() == wanted
            })
            .count();
        if score > best_score {
            best_score = score;
            tied.clear();
            tied.push(i);
        } else if score == best_score && score > 0 && tied.len() < NEAREST_TIE_WINDOWS {
            tied.push(i);
        }
    }
    let start = if best_score > 0 {
        let wanted = trimmed_joined(&old_lines);
        let mut pick = (f64::MIN, tied[0]);
        for &i in &tied {
            let sim = strsim::normalized_levenshtein(&wanted, &trimmed_joined(&lines[i..i + k]));
            if sim > pick.0 {
                pick = (sim, i);
            }
        }
        pick.1
    } else {
        near_miss_window_start(&lines, &old_lines)?
    };
    Some((start + 1, start + k, lines[start..start + k].join("\n")))
}

/// Cells of dynamic programming one refusal may spend looking for a near miss by characters. Past
/// it the search stops, and the hint is as it was without the near miss. It bounds a file of
/// thousands of near-identical lines, where every line passes the cheap filter: 20 000 such lines
/// took 22 to 52 seconds, unbounded, in a debug build.
// cap-class: NOT_A_CAP — bounds the time of the search for a hint; a refusal that runs out of it carries the hint it carried before this search existed, and no caller receives a clipped result as complete
const NEAREST_WORK_CELLS: usize = 5_000_000;

/// First line of the window that is a near miss of `old_lines` by its characters, when no line
/// of any window is equal. A one-line `old_string` is matched against the best part of each line
/// (`best_fragment`); several lines are compared as trimmed text. Candidates that lack the fewest
/// characters of `old_lines` are tried first, within `NEAREST_WORK_CELLS`. `None` when nothing is
/// at least `NEAR_MISS_RATIO` similar.
fn near_miss_window_start(lines: &[&str], old_lines: &[&str]) -> Option<usize> {
    let k = old_lines.len();
    let mut budget = NEAREST_WORK_CELLS;
    if k == 1 {
        let needle: Vec<char> = old_lines[0].trim().chars().collect();
        let n = needle.len();
        if !(NEAREST_FRAGMENT_MIN..=NEAREST_FRAGMENT_CHARS).contains(&n) {
            return None;
        }
        let allowed = near_miss_allowed(n);
        let mut cands: Vec<(usize, usize)> = lines
            .iter()
            .enumerate()
            .filter_map(|(i, line)| {
                let hay: Vec<char> = line.trim().chars().collect();
                if hay.len() + allowed < n {
                    return None;
                }
                let missing = missing_characters(&needle, &hay);
                (missing <= allowed).then_some((missing, i))
            })
            .collect();
        cands.sort_unstable();
        let mut best: Option<(usize, usize)> = None; // (distance, line index)
        for (_, i) in cands {
            let hay: Vec<char> = lines[i].trim().chars().collect();
            let cells = n * hay.len();
            if cells > budget {
                break;
            }
            budget -= cells;
            if let Some((d, _, _)) = best_fragment(&needle, &hay) {
                if d <= allowed && best.is_none_or(|(b, bi)| d < b || (d == b && i < bi)) {
                    best = Some((d, i));
                }
            }
        }
        return best.map(|(_, i)| i);
    }
    let wanted: Vec<char> = trimmed_joined(old_lines).chars().collect();
    let w = wanted.len();
    if w > NEAREST_WINDOW_CHARS {
        return None;
    }
    let allowed = near_miss_allowed(w);
    let mut cands: Vec<(usize, usize)> = (0..=lines.len() - k)
        .filter_map(|i| {
            let win: Vec<char> = trimmed_joined(&lines[i..i + k]).chars().collect();
            if win.len().abs_diff(w) > allowed {
                return None;
            }
            let missing = missing_characters(&wanted, &win);
            (missing <= allowed).then_some((missing, i))
        })
        .collect();
    cands.sort_unstable();
    let wanted: String = wanted.into_iter().collect();
    let mut best: Option<(f64, usize)> = None;
    for (_, i) in cands {
        let win = trimmed_joined(&lines[i..i + k]);
        let cells = w * win.chars().count();
        if cells > budget {
            break;
        }
        budget -= cells;
        let sim = strsim::normalized_levenshtein(&wanted, &win);
        if sim >= NEAR_MISS_RATIO && best.is_none_or(|(b, bi)| sim > b || (sim == b && i < bi)) {
            best = Some((sim, i));
        }
    }
    best.map(|(_, i)| i)
}

/// How many characters of `needle` `hay` lacks: a lower bound of their edit distance, found in one
/// pass. Every character of `needle` that `hay` has no copy of costs one edit. Characters share 256
/// buckets, which can only understate the count, never hide a match.
fn missing_characters(needle: &[char], hay: &[char]) -> usize {
    let mut counts = [0i32; 256];
    for c in hay {
        counts[*c as usize % 256] += 1;
    }
    let mut missing = 0usize;
    for c in needle {
        let b = *c as usize % 256;
        if counts[b] > 0 {
            counts[b] -= 1;
        } else {
            missing += 1;
        }
    }
    missing
}

/// The closest occurrence of `needle` inside `hay` (Sellers' approximate substring match):
/// `(edit distance, start, end)` in characters. Of the occurrences at the least distance, the one
/// whose length is closest to `needle`'s wins, so one wrong character shows as a substitution and
/// not as a deletion. `None` when either is empty.
fn best_fragment(needle: &[char], hay: &[char]) -> Option<(usize, usize, usize)> {
    let (n, m) = (needle.len(), hay.len());
    if n == 0 || m == 0 {
        return None;
    }
    // Cell = (distance, start column of the occurrence ending here); row 0 matches nothing, so
    // every column starts its own empty occurrence.
    let mut prev: Vec<(usize, usize)> = (0..=m).map(|j| (0, j)).collect();
    for i in 1..=n {
        let mut cur = vec![(i, 0usize); m + 1];
        for j in 1..=m {
            let sub = (
                prev[j - 1].0 + usize::from(needle[i - 1] != hay[j - 1]),
                prev[j - 1].1,
            );
            let del = (prev[j].0 + 1, prev[j].1);
            let ins = (cur[j - 1].0 + 1, cur[j - 1].1);
            cur[j] = [sub, del, ins]
                .into_iter()
                .min_by_key(|c| c.0)
                .unwrap_or(sub);
        }
        prev = cur;
    }
    prev.iter()
        .enumerate()
        .min_by_key(|(j, (d, s))| (*d, (j - s).abs_diff(n)))
        .map(|(j, (d, s))| (*d, *s, j))
}
/// Languages where leading whitespace is semantically significant. For these the
/// whitespace-normalized fallback is disabled: trim-matching erases the very thing
/// that carries meaning, and a re-indent that moves a line into a different block
/// can still parse cleanly — so the AST gate cannot catch it. Steer the caller back
/// to exact matching instead. Classified by extension because `detect_language`
/// does not recognize YAML at all (it would otherwise slip through ungated).
fn indentation_significant(path: &str) -> bool {
    matches!(
        std::path::Path::new(path)
            .extension()
            .and_then(|e| e.to_str()),
        Some("py" | "pyi" | "hs" | "yaml" | "yml")
    )
}

/// Rewrite the window a CRLF-tolerant match found. The replacement takes the line endings of the
/// region it replaces, so the edit leaves no mixed CRLF/LF block behind. The single path and the
/// batch path both call it.
fn splice_crlf_window(content: &str, w: &NormWindow, new_string: &str) -> String {
    let matched = &content[w.start_byte..w.end_byte];
    // The matched span excludes the last line's newline (content[w.end_byte..] supplies it).
    let replacement_src = new_string.strip_suffix('\n').unwrap_or(new_string);
    let adapted = if matched.contains("\r\n") {
        replacement_src.replace("\r\n", "\n").replace('\n', "\r\n")
    } else {
        replacement_src.replace("\r\n", "\n")
    };
    let mut out = String::with_capacity(content.len());
    out.push_str(&content[..w.start_byte]);
    out.push_str(&adapted);
    out.push_str(&content[w.end_byte..]);
    out
}

/// Rewrite the window a whitespace-normalized match found. The replacement is re-indented from
/// the indentation of `old_string` to the indentation of the file. The single path and the batch
/// path both call it.
fn splice_normalized_window(
    content: &str,
    w: &NormWindow,
    old_string: &str,
    new_string: &str,
) -> String {
    let matched = &content[w.start_byte..w.end_byte];
    let first_file_line = matched.lines().find(|l| !l.trim().is_empty()).unwrap_or("");
    let file_base = leading_ws(first_file_line).to_string();
    let agent_base = split_old_lines(old_string)
        .into_iter()
        .find(|l| !l.trim().is_empty())
        .map(|l| leading_ws(l).to_string())
        .unwrap_or_default();
    // Strip one trailing newline: the matched span excludes the last line's newline
    // (content[w.end_byte..] supplies it), so the replacement must not re-emit one or we
    // double the newline.
    let replacement_src = new_string.strip_suffix('\n').unwrap_or(new_string);
    let reindented = reindent_block(replacement_src, &agent_base, &file_base);
    let mut out = String::with_capacity(content.len());
    out.push_str(&content[..w.start_byte]);
    out.push_str(&reindented);
    out.push_str(&content[w.end_byte..]);
    out
}

/// A decoder of literal escape sequences: `None` when the text holds nothing to decode.
type EscapeDecoder = fn(&str) -> Option<String>;

/// One edit of a batch that matched nothing byte for byte, resolved by the ladder.
struct BatchRecovery {
    new_content: String,
    applied_via: &'static str,
    replaced: usize,
}

/// Why the ladder could not resolve an edit of a batch.
enum BatchMiss {
    NoMatch,
    Ambiguous { count: usize, ranges: String },
}

/// The recovery ladder of [`perform_edit`] for one edit of a batch: literal escapes, escaped
/// quotes, CRLF, then whitespace-normalized (off for indentation-significant languages). Every
/// tier needs a unique match, as on the single path.
///
/// There is no syntax check per edit here: a later edit of the batch may repair what this one
/// leaves, so `call` checks the batch once, after the last edit. The ladder order is a copy of
/// the single path's; `a_batch_and_a_single_edit_recover_each_tier_to_the_same_file` fails when
/// one path gains a tier the other lacks.
fn recover_batch_edit(
    path: &str,
    content: &str,
    old_string: &str,
    new_string: &str,
    replace_all: bool,
) -> Result<BatchRecovery, BatchMiss> {
    let decoders: [(EscapeDecoder, &'static str); 2] = [
        (decode_literal_escapes, "escape-decoded match"),
        (
            decode_literal_escapes_incl_quotes,
            "escape-decoded match (quotes)",
        ),
    ];
    for (decode, applied_via) in decoders {
        if let Some(decoded_old) = decode(old_string) {
            let dcount = content.matches(decoded_old.as_str()).count();
            if dcount == 1 || (replace_all && dcount >= 1) {
                let decoded_new = decode(new_string).unwrap_or_else(|| new_string.to_string());
                return Ok(BatchRecovery {
                    new_content: content.replace(decoded_old.as_str(), &decoded_new),
                    applied_via,
                    replaced: dcount,
                });
            }
        }
    }
    let crlf_windows = find_crlf_tolerant_windows(content, old_string);
    if crlf_windows.len() == 1 {
        return Ok(BatchRecovery {
            new_content: splice_crlf_window(content, &crlf_windows[0], new_string),
            applied_via: "crlf-tolerant match",
            replaced: 1,
        });
    }
    if indentation_significant(path) {
        return Err(BatchMiss::NoMatch);
    }
    let windows = find_normalized_windows(content, old_string);
    match windows.len() {
        0 => Err(BatchMiss::NoMatch),
        1 => Ok(BatchRecovery {
            new_content: splice_normalized_window(content, &windows[0], old_string, new_string),
            applied_via: "whitespace-normalized match",
            replaced: 1,
        }),
        count => Err(BatchMiss::Ambiguous {
            count,
            ranges: windows
                .iter()
                .map(|w| format!("{}-{}", w.start_line, w.end_line))
                .collect::<Vec<_>>()
                .join(", "),
        }),
    }
}

/// Shared "not found — here is the nearest content" message used by both no-match
/// paths (the indentation-significant guard and the zero-window arm). When the nearest
/// window is a few characters off, a last line names them (`differing_characters_line`).
fn not_found_msg(content: &str, old_string: &str, path: &str) -> String {
    match nearest_window_hint(content, old_string) {
        Some((s, e, text)) => {
            let mut msg = format!(
                "old_string not found in {path}. Nearest content at lines {s}-{e}:\n{text}"
            );
            if let Some(line) = differing_characters_line(old_string, s, &text) {
                msg.push('\n');
                msg.push_str(&line);
            }
            msg
        }
        None => format!("old_string not found in {path}"),
    }
}

/// The ratio (`strsim::normalized_levenshtein`) from which the nearest window counts as a near
/// miss of `old_string`: a few characters differ, so naming them saves the retry a `read_file`.
const NEAR_MISS_RATIO: f64 = 0.9;
/// Characters of the common text kept on each side of a differing span, so the agent can find it.
const NEAR_MISS_CONTEXT: usize = 4;
/// Lines named in the answer; further differing lines are only counted.
const NEAR_MISS_LINES_NAMED: usize = 2;
/// Longest piece of text quoted for one side of one line.
// cap-class: NOT_A_CAP — clips one quoted side of a hint line and marks the cut with `…`; the whole window is in the `Nearest content` block of the same refusal, so no caller receives a clipped result as complete
const NEAR_MISS_QUOTE_MAX: usize = 60;

/// One line that names the characters of `window` (the nearest content, whose first line is
/// `start_line` of the file) that differ from `old_string`, each with a few characters of its
/// neighbours: `Differs at line 14: the file has "see (`foo" where old_string has "see `foo"`.
/// `None` when the window is not a near miss (ratio below `NEAR_MISS_RATIO`, another line
/// count) or when nothing differs line by line. Writes nothing and decides nothing: it only
/// shortens the retry.
fn differing_characters_line(old_string: &str, start_line: usize, window: &str) -> Option<String> {
    let old_lines = split_old_lines(old_string);
    let win_lines: Vec<&str> = window.split('\n').collect();
    if old_lines.len() != win_lines.len() {
        return None;
    }
    if old_lines.len() == 1 {
        // One line: compare with the closest part of the line, not the whole line (the text may
        // be a fragment of it, and the indentation is not the agent's slip).
        let needle: Vec<char> = old_lines[0].trim().chars().collect();
        let hay: Vec<char> = win_lines[0].trim().chars().collect();
        let (d, s, e) = best_fragment(&needle, &hay)?;
        if d == 0 || d > near_miss_allowed(needle.len()) {
            return None;
        }
        let fragment: String = hay[s..e].iter().collect();
        let wanted: String = needle.iter().collect();
        let (file_span, old_span) = differing_span(&fragment, &wanted);
        return Some(format!(
            "Differs at line {start_line}: the file has {file_span} where old_string has {old_span}"
        ));
    }
    if strsim::normalized_levenshtein(&old_lines.join("\n"), window) < NEAR_MISS_RATIO {
        return None;
    }
    let mut named: Vec<String> = Vec::new();
    let mut more = 0usize;
    for (j, (old_line, file_line)) in old_lines.iter().zip(&win_lines).enumerate() {
        if old_line == file_line {
            continue;
        }
        if named.len() == NEAR_MISS_LINES_NAMED {
            more += 1;
            continue;
        }
        let (file_span, old_span) = differing_span(file_line, old_line);
        let at = start_line + j;
        named.push(if named.is_empty() {
            format!(
                "Differs at line {at}: the file has {file_span} where old_string has {old_span}"
            )
        } else {
            format!("line {at}: the file has {file_span} where old_string has {old_span}")
        });
    }
    if named.is_empty() {
        return None;
    }
    let mut out = named.join("; ");
    if more > 0 {
        let (lines, verb) = if more == 1 {
            ("line", "differs")
        } else {
            ("lines", "differ")
        };
        out.push_str(&format!(" ({more} more {lines} {verb})"));
    }
    Some(out)
}

/// The text of `file` and of `old` between their common prefix and common suffix, each with
/// `NEAR_MISS_CONTEXT` characters of the common text around it, quoted (a tab shows as `\t`).
fn differing_span(file: &str, old: &str) -> (String, String) {
    let f: Vec<char> = file.chars().collect();
    let o: Vec<char> = old.chars().collect();
    let prefix = f.iter().zip(&o).take_while(|(a, b)| a == b).count();
    let max_suffix = f.len().min(o.len()) - prefix;
    let suffix = f
        .iter()
        .rev()
        .zip(o.iter().rev())
        .take(max_suffix)
        .take_while(|(a, b)| a == b)
        .count();
    let from = prefix.saturating_sub(NEAR_MISS_CONTEXT);
    let tail = suffix.min(NEAR_MISS_CONTEXT);
    let quote = |c: &[char], end: usize| -> String {
        let piece: String = c[from..end + tail].iter().collect();
        let mut shown: String = piece.chars().take(NEAR_MISS_QUOTE_MAX).collect();
        if piece.chars().count() > NEAR_MISS_QUOTE_MAX {
            shown.push('…');
        }
        format!("\"{}\"", shown.replace('\t', "\\t"))
    };
    (quote(&f, f.len() - suffix), quote(&o, o.len() - suffix))
}

/// The 1-based line of every exact occurrence of `old_string` in `content`, joined with `, `.
/// Shared by the single-edit and batch ambiguity messages so both answer "which lines" alike.
fn match_lines_csv(content: &str, old_string: &str) -> String {
    content
        .match_indices(old_string)
        // NOT `.lines().count() + 1`: `lines()` counts a partial trailing line, so a
        // match starting mid-line reported N+1. Counting newlines is correct at every
        // offset. Same expression as the markdown grammar's gate in
        // `src/tools/markdown/edit_markdown.rs::plan_scoped_edit`, so the two halves of
        // this tool give one answer to "which line" rather than two.
        .map(|(byte_offset, _)| (content[..byte_offset].matches('\n').count() + 1).to_string())
        .collect::<Vec<_>>()
        .join(", ")
}

/// The warning an edit gets when it leaves the file unable to parse. One text for the single edit
/// and the `edits[]` batch.
const SYNTAX_WARNING: &str =
    "syntax error detected after edit — file may be malformed. Use read_file to inspect and fix.";

/// Whether the edit that turned `before` into `after` introduced a tree-sitter parse error. A
/// file that already failed to parse stays silent. This is the only signal that rejects a
/// structural edit; the Python indentation scanner (see [`edit_broke_syntax`]) only warns.
fn parse_error_introduced(path: &str, before: &str, after: &str) -> bool {
    let Some(lang) = crate::ast::detect_language(std::path::Path::new(path)) else {
        return false;
    };
    crate::ast::has_syntax_errors(after, lang) && !crate::ast::has_syntax_errors(before, lang)
}

/// Whether the edit that turned `before` into `after` introduced a parse error. A file that already
/// failed to parse stays silent: tree-sitter-bash cannot read `$((10#$x))` or `${V:+$V;}`, so asking
/// only about `after` warned on every edit to such a script (friction U-59). Python also asks the
/// indentation scanner, which sees a dedent to a column no block has and a tab/space mix that
/// tree-sitter recovers from. Used by the `edits[]` batch, which never goes through
/// `finalize_edit_content`; the single edit reads the same answer from it.
fn edit_broke_syntax(path: &str, before: &str, after: &str) -> bool {
    let Some(lang) = crate::ast::detect_language(std::path::Path::new(path)) else {
        return false;
    };
    parse_error_introduced(path, before, after)
        || (crate::ast::has_indentation_errors(after, lang)
            && !crate::ast::has_indentation_errors(before, lang))
}

/// For edit `i` of a batch, the clause saying which content its line numbers count. The batch
/// applies edits to an in-memory copy, so for `i > 0` the numbers follow the earlier edits and
/// not the file on disk; edit 0 sees the file as it is, and needs no clause.
fn batch_lines_note(i: usize) -> String {
    if i == 0 {
        String::new()
    } else {
        format!(" Line numbers count the content after the {i} earlier edit(s) of this batch.")
    }
}

async fn commit_edit(
    ctx: &ToolContext,
    resolved: &std::path::Path,
    new_content: &str,
) -> anyhow::Result<()> {
    crate::util::fs::atomic_write(resolved, new_content)?;
    let sid = ctx.caller_session_for_overlay();
    crate::librarian::kg::overlay::record_observed_edit_for_abs_path(
        resolved,
        "",
        "edit_file",
        sid.as_deref(),
    );
    ctx.agent
        .reload_config_if_project_toml_for(ctx.workspace_override.as_deref(), resolved)
        .await;
    ctx.lsp.notify_file_changed(resolved).await;
    ctx.agent
        .mark_file_dirty_for(ctx.workspace_override.as_deref(), resolved.to_path_buf())
        .await;
    Ok(())
}

/// Returns the language if the file has LSP support, None otherwise.
fn detect_lsp_language(path: &str) -> Option<&'static str> {
    let p = std::path::Path::new(path);
    let lang = crate::ast::detect_language(p)?;
    if crate::lsp::servers::has_lsp_config(lang) {
        Some(lang)
    } else {
        None
    }
}

/// Names the `edit_code` call that fits a structural edit, for the hint of its rejection.
fn infer_edit_hint(old_string: &str, new_string: &str) -> &'static str {
    if new_string.is_empty() {
        return "edit_code(symbol, path, action='remove') — deletes the symbol and its doc comments/attributes";
    }
    if new_string.len() > old_string.len() {
        return "edit_code(symbol, path, action='insert', body=..., position=...) — inserts before or after a named symbol";
    }
    "edit_code(symbol, path, action='replace', body=...) — replaces the symbol body via LSP"
}

/// The definition keyword that makes an edit structural, or `None`.
///
/// An edit is structural for an LSP-supported source file when:
///   1. its multi-line `old_string` has a definition keyword on a changed line — rewriting an
///      existing symbol by raw text replacement; or
///   2. its multi-line `new_string` has one — introducing a *new* symbol whose placement
///      depends entirely on the `old_string` anchor (BUG-050: a single-line `old_string` here
///      lets a new `fn` silently splice into an unrelated function body).
///
/// Lines are compared diff-aware: a keyword on a line that is byte-identical in old and new is
/// unchanged context (an anchor), not a structural rewrite. A pure deletion is structural too.
///
/// A structural edit is applied like any other. What differs is the write policy: when it
/// introduces a parse error the file did not have, nothing is written (as `edit_code` does),
/// where any other edit is written and warned about. See [`structural_syntax_refusal`].
fn structural_keyword(path: &str, old_string: &str, new_string: &str) -> Option<&'static str> {
    if !crate::util::path_security::is_source_path(path) {
        return None;
    }
    let lang = detect_lsp_language(path)?;

    let old_changed = lines_only_in(old_string, new_string).join("\n");
    let new_changed = lines_only_in(new_string, old_string).join("\n");
    let old_kw = old_string
        .contains('\n')
        .then(|| find_def_keyword(&old_changed, lang))
        .flatten();
    let new_kw = new_string
        .contains('\n')
        .then(|| find_def_keyword(&new_changed, lang))
        .flatten();
    old_kw.or(new_kw)
}

/// The rejection of a structural edit that left a parse error behind. The text carries
/// `left the file syntactically invalid`, which `usage::db` classifies as
/// `edit_would_break_syntax`; it must not carry the phrases of the retired IL-2 refusal, or the
/// usage record would count it under that family.
fn structural_syntax_refusal(keyword: &str, hint: &str) -> crate::error::RecoverableError {
    crate::error::RecoverableError::with_hint(
        format!(
            "edit_file left the file syntactically invalid after a structural edit ({keyword:?}) \
             — nothing was written"
        ),
        format!("{hint} — or check the new text: brackets, quotes and indentation."),
    )
}

/// The rejection of a structural edit that a recovery route (escape decoding) was about to write
/// with a parse error the file did not have, or `None` when the edit may be written. The
/// strings are the ones the route applies, after decoding.
fn recovered_structural_rejection(
    path: &str,
    old_string: &str,
    new_string: &str,
    repaired: &RepairResult,
) -> Option<crate::error::RecoverableError> {
    if !matches!(repaired, RepairResult::Introduced(_)) {
        return None;
    }
    let keyword = structural_keyword(path, old_string, new_string)?;
    Some(structural_syntax_refusal(
        keyword,
        infer_edit_hint(old_string, new_string),
    ))
}

pub struct EditFile;

#[async_trait::async_trait]
impl Tool for EditFile {
    fn name(&self) -> &str {
        "edit_file"
    }

    /// `destructive` stays `true`: `replace_all` and a section `replace` are lossy, and
    /// re-applying an `old_string` edit is not a no-op.
    fn annotations(&self) -> Option<rmcp::model::ToolAnnotations> {
        crate::tools::annot::writer_closed()
    }

    fn is_write(&self, _input: &Value) -> bool {
        true
    }

    fn description(&self) -> &str {
        "Edit a file. Text: exact old_string/new_string (whitespace-sensitive; re-indent retry \
             in brace languages), insert prepend/append, replace_all, or edits[] applied \
             atomically. Markdown: heading-addressed section edits, edits[] of heading items."
    }

    fn long_docs(&self) -> Option<&str> {
        Some(crate::tools::markdown::LONG_DOCS)
    }

    fn input_schema(&self) -> Value {
        json!({
            "type": "object",
            // NO top-level anyOf/oneOf/allOf — the Anthropic Messages API rejects them
            // and Claude Code drops the whole tool client-side. The path alternation is
            // enforced in call() below, not here. See
            // no_tool_schema_declares_a_top_level_combinator (src/server.rs).
            "properties": {
                "path": { "type": "string", "description": "File path" },
                "old_string": { "type": "string", "description": "Exact text to find (whitespace-sensitive). Required unless insert or edits is set." },
                "new_string": { "type": "string", "description": "Replacement text (empty string = delete). Required for single-edit and insert modes." },
                "replace_all": { "type": "boolean", "default": false, "description": "Replace all occurrences." },
                "insert": { "type": "string", "enum": ["prepend", "append"], "description": "Insert at file start/end (old_string not required)." },
                "heading": { "type": "string", "description": "Markdown only: target section heading (fuzzy matched). Required unless using edits[] batch mode. \"^\" targets the PREAMBLE (text before the first heading), action=\"edit\" only." },
                "occurrence": { "type": "integer", "minimum": 1, "description": "Markdown only: 1-indexed selector when `heading` matches several sections." },
                "action": {
                    "type": "string",
                    "enum": ["replace", "insert_before", "insert_after", "remove", "edit"],
                    "description": "Markdown only, with `heading` (not with edits[]); omit for old_string/new_string text edits. 'replace' OVERWRITES the body (heading kept); 'edit' = old_string/new_string inside it; 'insert_before'/'insert_after' add a sibling section; 'remove' deletes it."
                },
                "body": { "type": "string", "description": "Markdown only: the section's new body text for replace/insert actions (heading preserved on replace; insert_before's body must start with its own heading line)." },
                "at": {
                    "type": "string",
                    "enum": ["end-of-section", "after-heading-line"],
                    "description": "Markdown only, for action='insert_after': where to insert. 'end-of-section' (default) or 'after-heading-line'."
                },
                "include_subsections": { "type": "boolean", "default": false, "description": "Markdown only, for action='replace': opt in to consuming nested sub-headings." },
                "force": { "type": "boolean", "default": false, "description": "Markdown only: bypass the body-shrink guard. Required when the write would cut the file by >50% in bytes or lines." },
                "edits": {
                    "type": "array",
                    "items": {
                        "type": "object",
                        "properties": {
                            "old_string": { "type": "string", "description": "Text grammar: exact text to find." },
                            "new_string": { "type": "string", "description": "Text grammar: replacement text." },
                            "replace_all": { "type": "boolean" },
                            "heading": { "type": "string", "description": "Markdown grammar: target section heading, or \"^\" for the PREAMBLE (action=\"edit\" only)." },
                            "occurrence": { "type": "integer", "minimum": 1 },
                            "action": { "type": "string", "enum": ["replace", "insert_before", "insert_after", "remove", "edit"] },
                            "content": { "type": "string", "description": "Markdown grammar: this entry's new section body." },
                            "at": { "type": "string", "enum": ["end-of-section", "after-heading-line"] },
                            "include_subsections": { "type": "boolean" }
                        },
                        "description": "A text item (old_string+new_string) or a markdown item (heading+action)."
                    },
                    "description": "Batch mode: array of edit operations applied atomically. Top-level new_string not used. Every item must use the same grammar (text or markdown)."
                }

            }
        })
    }

    /// `lines` and `checked` on this tool's answer are explained once per session by the
    /// `write-answers` guide (CAP-18).
    fn relevant_guide_topic(&self, _result: &Value) -> Option<&str> {
        Some("write-answers")
    }

    fn param_aliases(&self) -> crate::tools::param_alias::AliasMap {
        // The shared 3-pair path family plus `("content", "body")`, so this is a
        // hand-written array rather than `crate::fs::PATH_PARAM_ALIAS_MAP` —
        // same shape `edit_code` already carries, and for the same reason.
        //
        // The top-level text parameter is `body`, as on `edit_code`; `create_file` and
        // `memory` keep `content`. `edits[]` ITEMS keep `content`, and `normalize_params`
        // rewrites top-level keys only, so it would not repair an item.
        &[
            ("file_path", "path"),
            ("relative_path", "path"),
            ("file", "path"),
            ("content", "body"),
        ]
    }

    async fn call(&self, input: Value, ctx: &ToolContext) -> Result<Value> {
        let mut input = super::maybe_replay_ack(ctx, input, "edit_file").await?;
        let repaired_line_feeds = repair_collapsed_edit_separators(&mut input);
        let path = match super::require_str_param_or_hint(
            &input,
            "path",
            crate::fs::PATH_PARAM_ALIASES,
            "edit_file(path=\"src/x.rs\", old_string=\"...\", new_string=\"...\"). path is required on every call — there is no implicit current file.",
        ) {
            Ok(path) => path,
            Err(missing) => {
                // A mangled call can lose `path` inside a broken `edits` string. The fault is
                // then the `edits` that did not parse; a refusal that only asks for `path`
                // sends the caller to resend the same broken batch with one more key.
                if super::optional_array_param(&input, "edits").is_none() {
                    if let Some(given) = input.get("edits").filter(|v| !v.is_null()) {
                        return Err(unreadable_edits(given, true).into());
                    }
                }
                return Err(missing);
            }
        };
        let new_string = input["new_string"].as_str().unwrap_or("");

        // `frontmatter` is not a parameter. A call that still carries it would apply its body
        // edit and drop the key without a word, so it is refused with the calls that replace it.
        if input.get("frontmatter").is_some_and(|v| !v.is_null()) {
            return Err(crate::error::RecoverableError::with_hint(
                "edit_file has no `frontmatter` parameter",
                "A box entry: `codescout box <box> edit <entry> '{\"fields\":{...}}'`. A file with a librarian `id:`: `codescout call doc '{\"action\":\"update\",\"id\":\"...\",\"patch\":{...}}'`. Any other .md: old_string/new_string on the frontmatter line.",
            )
            .into());
        }

        // Gate: route heading-addressed markdown grammar to markdown::edit. Plain
        // old_string/new_string, insert, and replace_all all stay on this path regardless of
        // extension — only `heading`, `action`, or a heading-addressed `edits[]` item trips the
        // redirect, and only on a .md/.markdown path.
        let is_md = path.ends_with(".md") || path.ends_with(".markdown");
        let edits_arr = input["edits"].as_array();
        let heading_items = edits_arr
            .map(|e| e.iter().filter(|x| x.get("heading").is_some()).count())
            .unwrap_or(0);
        let plain_items = edits_arr
            .map(|e| e.len().saturating_sub(heading_items))
            .unwrap_or(0);
        let heading_grammar =
            input["heading"].is_string() || input["action"].is_string() || heading_items > 0;
        if heading_grammar && !is_md {
            return Err(crate::error::RecoverableError::with_hint(
                "heading, action and heading-addressed edits[] apply to markdown files only",
                "For non-markdown files use old_string/new_string, insert, or replace_all.",
            )
            .into());
        }
        if heading_items > 0 && plain_items > 0 {
            return Err(crate::error::RecoverableError::with_hint(
                "edits[] mixes heading-addressed items with old_string/new_string items",
                "Send one grammar per call: every item with `heading`+`action`, or every item with `old_string`+`new_string`.",
            )
            .into());
        }
        if heading_grammar {
            return crate::tools::markdown::edit(input, ctx).await;
        }

        // Batch mode — edits array takes precedence over single old_string.
        let edits = super::optional_array_param(&input, "edits");
        // `None` also means "sent, but not readable as an array". Falling through then reported
        // `missing 'old_string'`, a parameter the caller never sent. `null` is absent.
        if edits.is_none() {
            if let Some(given) = input.get("edits").filter(|v| !v.is_null()) {
                return Err(unreadable_edits(given, false).into());
            }
        }
        let has_old_string = input["old_string"].as_str().is_some();

        if edits.is_some() && has_old_string {
            return Err(crate::error::RecoverableError::with_hint(
                "edits and old_string are mutually exclusive",
                "Use edits for batch mode, or old_string/new_string for single edit.",
            )
            .into());
        }

        if let Some(edits_arr) = edits {
            if edits_arr.is_empty() {
                return Err(crate::error::RecoverableError::with_hint(
                    "edits array is empty",
                    "Pass at least one edit object {old_string, new_string} in the edits array, or use the single-edit form with top-level old_string/new_string.",
                )
                .into());
            }
            let resolved =
                match super::resolve_write_or_capture(ctx, "edit_file", &input, path).await? {
                    super::WriteOutcome::Write(p) => p,
                    super::WriteOutcome::Pending(env) => return Ok(env),
                };
            let mut content = read_edit_target(&resolved, path)?;
            // The file as it was, for the syntax check after the last edit (friction U-59).
            let original = content.clone();

            // Pre-pass: note which edits are structural. They are applied like any other. If the
            // batch as a whole leaves a parse error that the file did not have, it is rejected
            // below with nothing written: a batch with a structural edit never degrades to
            // write-and-warn.
            let structural: Vec<(usize, &'static str)> = edits_arr
                .iter()
                .enumerate()
                .filter_map(|(i, edit)| {
                    let old_s = edit["old_string"].as_str().unwrap_or("");
                    let new_s = edit["new_string"].as_str().unwrap_or("");
                    if old_s.is_empty() {
                        // Caught in the application loop below with its own error message.
                        return None;
                    }
                    structural_keyword(path, old_s, new_s).map(|kw| (i, kw))
                })
                .collect();

            let mut replaced_counts: Vec<usize> = Vec::with_capacity(edits_arr.len());
            let mut any_replace_all = false;
            // The edits of this batch that matched only after the ladder relaxed their old_string.
            let mut recovered: Vec<(usize, &'static str)> = Vec::new();
            for (i, edit) in edits_arr.iter().enumerate() {
                let old_s = edit["old_string"].as_str().ok_or_else(|| {
                    crate::error::RecoverableError::new(format!(
                        "edit[{i}]: old_string is required"
                    ))
                })?;
                let new_s = edit["new_string"].as_str().unwrap_or("");
                let replace_all_edit = parse_bool_param(&edit["replace_all"]);

                if old_s.is_empty() {
                    return Err(crate::error::RecoverableError::with_hint(
                        format!("edit[{i}]: old_string must not be empty"),
                        "Each edit must have a non-empty old_string.",
                    )
                    .into());
                }

                let match_count = content.matches(old_s).count();
                if match_count == 0 {
                    match recover_batch_edit(path, &content, old_s, new_s, replace_all_edit) {
                        Ok(rec) => {
                            content = rec.new_content;
                            replaced_counts.push(rec.replaced);
                            any_replace_all |= replace_all_edit;
                            recovered.push((i, rec.applied_via));
                            continue;
                        }
                        Err(BatchMiss::Ambiguous { count, ranges }) => {
                            return Err(crate::error::RecoverableError::with_hint(
                                format!("edit[{i}]: old_string matches {count} regions after whitespace normalization (lines {ranges})"),
                                format!(
                                    "Ambiguous — add surrounding context so exactly one region matches, or fix whitespace to match one exactly. Batch aborted — no changes written.{}",
                                    batch_lines_note(i)
                                ),
                            )
                            .into());
                        }
                        Err(BatchMiss::NoMatch) => {
                            return Err(crate::error::RecoverableError::with_hint(
                                format!("edit[{i}]: {}", not_found_msg(&content, old_s, path)),
                                format!(
                                    "Batch aborted — no changes written. Copy the actual bytes shown \
                                     (or from read_file) and retry.{}",
                                    batch_lines_note(i)
                                ),
                            )
                            .into());
                        }
                    }
                }
                if match_count > 1 && !replace_all_edit {
                    return Err(crate::error::RecoverableError::with_hint(
                        format!(
                            "edit[{i}]: old_string found {match_count} times (lines {})",
                            match_lines_csv(&content, old_s)
                        ),
                        format!(
                            "Add more context or set replace_all: true. Batch aborted — no \
                             changes written.{}",
                            batch_lines_note(i)
                        ),
                    )
                    .into());
                }
                if replace_all_edit {
                    content = content.replace(old_s, new_s);
                    replaced_counts.push(match_count);
                    any_replace_all = true;
                } else {
                    content = content.replacen(old_s, new_s, 1);
                    replaced_counts.push(1);
                }
            }

            // All edits passed — write once (atomic to prevent corruption on crash).
            // A batch that holds a structural edit and leaves a parse error behind that the file
            // did not have is rejected with nothing written, as `edit_code` does. Any other batch
            // that leaves the file unable to parse is written with a warning, as a single edit is.
            // The parse error belongs to the batch, not to one edit: with several structural
            // edits the message names the first and says how many there are.
            if let Some(&(first_idx, keyword)) = structural.first() {
                if parse_error_introduced(path, &original, &content) {
                    let old_s = edits_arr[first_idx]["old_string"].as_str().unwrap_or("");
                    let new_s = edits_arr[first_idx]["new_string"].as_str().unwrap_or("");
                    let refusal = structural_syntax_refusal(keyword, infer_edit_hint(old_s, new_s));
                    let which = if structural.len() == 1 {
                        format!("edit[{first_idx}]")
                    } else {
                        format!(
                            "{} structural edits in this batch (the first is edit[{first_idx}])",
                            structural.len()
                        )
                    };
                    return Err(crate::error::RecoverableError::with_hint(
                        format!("{which}: {}", refusal.message),
                        refusal.hint().unwrap_or("").to_string(),
                    )
                    .into());
                }
            }
            // A relaxed match must not leave a parse error the file did not have. The single path
            // checks each recovered edit; a batch checks once, after the last edit, because a
            // later edit may repair what an earlier one leaves.
            if let Some(&(first_idx, applied_via)) = recovered.first() {
                if parse_error_introduced(path, &original, &content) {
                    return Err(crate::error::RecoverableError::with_hint(
                        format!(
                            "edit[{first_idx}]: the {applied_via} would leave syntax errors the file did not have — nothing written"
                        ),
                        "Verify the target with read_file and retry the batch with the exact text.",
                    )
                    .into());
                }
            }
            let broke_syntax = edit_broke_syntax(path, &original, &content);
            crate::util::fs::atomic_write(&resolved, &content)?;
            let sid = ctx.caller_session_for_overlay();
            crate::librarian::kg::overlay::record_observed_edit_for_abs_path(
                &resolved,
                "",
                "edit_file",
                sid.as_deref(),
            );
            ctx.agent
                .reload_config_if_project_toml_for(ctx.workspace_override.as_deref(), &resolved)
                .await;
            ctx.lsp.notify_file_changed(&resolved).await;
            ctx.agent
                .mark_file_dirty_for(ctx.workspace_override.as_deref(), resolved)
                .await;
            let mut answer = if any_replace_all {
                // A replace_all edit reports how many sites it replaced, so a caller who
                // meant two sites can see three (docs/issues/2026-11-02-edit-file-replace-all-…).
                json!({ "status": "ok", "replaced": replaced_counts })
            } else if broke_syntax || repaired_line_feeds || !recovered.is_empty() {
                json!({ "status": "ok" })
            } else {
                json!("ok")
            };
            if broke_syntax {
                answer["warning"] = json!(SYNTAX_WARNING);
            }
            if repaired_line_feeds {
                answer["corrections"] = json!({
                    "edits": "Repaired collapsed separators and preserved literal line breaks in the edit text."
                });
            }
            if !recovered.is_empty() {
                answer["recovered"] = json!(recovered
                    .iter()
                    .map(|(i, via)| json!({ "edit": i, "applied_via": via }))
                    .collect::<Vec<_>>());
                answer["note"] = json!(
                    "A recovered edit matched after the tool relaxed its old_string; verify the result."
                );
            }
            let checked = if broke_syntax {
                Vec::new()
            } else {
                syntax_checked(std::path::Path::new(path), &content)
            };
            return Ok(annotate(
                answer,
                changed_lines(&original, &content),
                &checked,
            ));
        }

        // Prepend/append mode — no string match needed.
        if let Some(insert) = input["insert"].as_str() {
            if !input["new_string"].is_string() {
                return Err(crate::error::RecoverableError::with_hint(
                    "new_string is required",
                    "Pass new_string as a string. To insert nothing, use new_string: \"\".",
                )
                .into());
            }
            let resolved =
                match super::resolve_write_or_capture(ctx, "edit_file", &input, path).await? {
                    super::WriteOutcome::Write(p) => p,
                    super::WriteOutcome::Pending(env) => return Ok(env),
                };
            // The librarian guard now lives inside read_edit_target, so every write
            // path gets it — including this one.
            let content = read_edit_target(&resolved, path)?;
            let new_content = match insert {
                "prepend" => format!("{}{}", new_string, content),
                "append" => format!("{}{}", content, new_string),
                _ => {
                    return Err(crate::error::RecoverableError::with_hint(
                        format!("invalid insert value: {insert:?}"),
                        "insert must be \"prepend\" or \"append\"",
                    )
                    .into())
                }
            };
            crate::util::fs::atomic_write(&resolved, &new_content)?;
            let sid = ctx.caller_session_for_overlay();
            crate::librarian::kg::overlay::record_observed_edit_for_abs_path(
                &resolved,
                "",
                "edit_file",
                sid.as_deref(),
            );
            ctx.lsp.notify_file_changed(&resolved).await;
            ctx.agent
                .mark_file_dirty_for(ctx.workspace_override.as_deref(), resolved)
                .await;
            return Ok(annotate(
                json!("ok"),
                changed_lines(&content, &new_content),
                &[],
            ));
        }

        let old_string = super::require_str_param_or(
            &input,
            "old_string",
            &["old_code", "old_content", "old_text"],
        )?;
        let replace_all = parse_bool_param(&input["replace_all"]);

        if old_string.is_empty() {
            return Err(crate::error::RecoverableError::with_hint(
                "old_string must not be empty",
                "To create a new file use create_file. To insert adjacent to a symbol use edit_code(action='insert'). To prepend or append to a file use insert: \"prepend\" or \"append\".",
            )
            .into());
        }

        // Validate new_string is an explicit string — null/missing must error,
        // not silently delete. Empty string "" is valid (explicit deletion).
        if !input["new_string"].is_string() {
            return Err(crate::error::RecoverableError::with_hint(
                "new_string is required",
                "Pass new_string as a string. To delete matched text, use new_string: \"\".",
            )
            .into());
        }

        perform_edit(path, old_string, new_string, replace_all, &input, ctx).await
    }
}

/// Read the file an edit targets, naming it in any failure, and refuse it if it
/// is a librarian-managed artifact.
///
/// **The guard lives here because this is the one thing all three write paths do.**
/// `edit_file` can reach a file three ways — batch `edits[]`, `insert`
/// prepend/append, and a single `old_string`/`new_string` — and
/// `guard_not_librarian_managed` used to be called from exactly one of them, the
/// `insert` branch. The markdown gate meanwhile admits all three and its refusal
/// hint names all three, so the sequence `edit_markdown` refuses (managed) ->
/// `edit_file` refuses (markdown) -> hint says `replace_all=true` -> unguarded
/// write was the path the error messages composed into. Guarding at the shared
/// read makes it structurally unbypassable, including by a fourth write path
/// somebody adds later.
/// docs/issues/archive/2026-08-16-edit-file-replace-all-bypasses-the-librarian-guard.md
///
/// A bare `std::fs::read_to_string(&resolved)?` propagates
/// `No such file or directory (os error 2)` with no path and no indication of which
/// stage failed. That is fine in isolation and actively misleading after an
/// out-of-scope ack replay, where the obvious reading is "the `@ack_*` handle did not
/// resolve" — the handle is the thing you just passed, and the error names nothing
/// else.
///
/// That misreading is on record: `docs/issues/archive/2026-08-08-edit-file-out-of-project-ack-handle-unresolvable.md`
/// concluded the ack mechanism was broken and filed it as a bug. Measured 2026-08-14,
/// the mechanism works in both call shapes; the ENOENT was the *target file*. The
/// report cost two extra round-trips and a bug file, and the only thing that made the
/// wrong conclusion attractive was an error message that mentioned no path.
///
/// `display_path` is the caller's own path string, used for both messages so they
/// name what was passed rather than the resolved absolute form.
fn read_edit_target(resolved: &std::path::Path, display_path: &str) -> anyhow::Result<String> {
    let content = std::fs::read_to_string(resolved).map_err(|e| {
        if e.kind() == std::io::ErrorKind::NotFound {
            let mut hint =
                "Check the path, or use create_file if it should be created. If you got \
                 here by passing an `@ack_*` handle: the handle resolved correctly and \
                 this is the target file, not the handle."
                    .to_string();
            if let Some(neighbours) = crate::fs::describe_neighbours_of_missing(resolved) {
                hint.push(' ');
                hint.push_str(&neighbours);
            }
            crate::error::RecoverableError::with_hint(
                format!("no file to edit at {}", resolved.display()),
                hint,
            )
            .into()
        } else {
            anyhow::Error::new(e).context(format!("reading {} to edit it", resolved.display()))
        }
    })?;
    // docs/issues/archive/2026-09-01-artifact-create-stamps-an-id-that-guard-locks-the-file.md
    crate::util::librarian_guard::guard_not_librarian_managed(
        display_path,
        &content,
        crate::util::librarian_guard::Access::Write,
    )?;
    Ok(content)
}

/// Encode literal line feeds inside JSON strings while preserving existing escapes.
fn escape_edit_line_feeds(input: &str) -> String {
    let mut output = String::with_capacity(input.len());
    let mut in_string = false;
    let mut escaped = false;
    for ch in input.chars() {
        if in_string && !escaped && ch == '\n' {
            output.push_str("\\n");
            continue;
        }
        output.push(ch);
        if escaped {
            escaped = false;
        } else if ch == '"' {
            in_string = !in_string;
        } else if in_string && ch == '\\' {
            escaped = true;
        }
    }
    output
}

/// Read an `edits` string whose key separators collapsed: every `": "` after `old_string` or
/// `new_string` arrived as `>`, as in `[{"new_string">text", "old_string">x"}]`.
///
/// 23 of the 37 field refusals of `edits` (2026-11-09 to 2026-11-28, 26 sessions) had exactly this
/// damage and nothing else. The values are intact, so the string has one correct reading, and the
/// call runs, as for `limit` and `offset` (ADR "A tool repairs an input with one correct reading").
/// For a batch of complete text replacements, also encode literal line feeds in the JSON string
/// without changing the decoded edit text. Returns true when that additional repair succeeded so the
/// caller can report it. A result that remains unreadable is refused by [`unreadable_edits`].
/// docs/boxes/quality/frictions/2026-11-28-edit-file-edits-arrives-as-a-string-whose-first-key-lost-its.md
fn repair_collapsed_edit_separators(input: &mut Value) -> bool {
    let Some(given) = input.get("edits").and_then(Value::as_str) else {
        return false;
    };
    if serde_json::from_str::<Value>(given).is_ok() {
        return false;
    }
    let mut fixed = given.to_string();
    for key in ["old_string", "new_string"] {
        fixed = fixed.replace(&format!("\"{key}\">"), &format!("\"{key}\": \""));
    }
    if fixed == given {
        return false;
    }
    if let Ok(Value::Array(items)) = serde_json::from_str::<Value>(&fixed) {
        if !items.is_empty() && items.iter().all(Value::is_object) {
            input["edits"] = Value::Array(items);
        }
        return false;
    }

    // The multiline repair is limited to complete text edits. The object check excludes
    // positional arrays; the typed parse refuses duplicate, missing, and unknown keys.
    #[derive(serde::Deserialize, serde::Serialize)]
    #[serde(deny_unknown_fields)]
    struct TextReplacement {
        old_string: String,
        new_string: String,
    }

    let escaped = escape_edit_line_feeds(&fixed);
    let Ok(Value::Array(items)) = serde_json::from_str::<Value>(&escaped) else {
        return false;
    };
    if items.is_empty() || !items.iter().all(Value::is_object) {
        return false;
    }
    let Ok(edits) = serde_json::from_str::<Vec<TextReplacement>>(&escaped) else {
        return false;
    };
    input["edits"] = json!(edits);
    true
}

/// The refusal for an `edits` value that was sent but cannot be read as an array.
///
/// `optional_array_param` answers `None` both for "absent" and for "a string that does not
/// parse", so the batch branch was skipped and the single-edit branch reported
/// `missing 'old_string' parameter`, a parameter the caller never meant to send. The caller then
/// resent the same edits as a native array, one large payload wasted per mistake.
/// `docs/issues/archive/2026-10-26-edit-file-drops-an-unparseable-edits-string-and-reports-a-missing-old-string.md`
fn unreadable_edits(given: &Value, path_missing: bool) -> crate::error::RecoverableError {
    let kind = |v: &Value| match v {
        Value::Null => "null",
        Value::Bool(_) => "a boolean",
        Value::Number(_) => "a number",
        Value::String(_) => "a string",
        Value::Array(_) => "an array",
        Value::Object(_) => "an object",
    };
    let why = match given.as_str() {
        Some(s) => match serde_json::from_str::<Value>(s) {
            Err(e) => format!("it is a string that is not valid JSON ({e})"),
            Ok(inner) => format!("it is a string holding {}, not an array", kind(&inner)),
        },
        None => format!("it is {}, not an array", kind(given)),
    };
    // A call with no `path` and a broken `edits` string may have lost its `path` inside
    // that string, so the words name both and put the fault first.
    let also = if path_missing {
        "; the call has no `path` either, which may sit inside the broken string"
    } else {
        ""
    };
    crate::error::RecoverableError::with_hint(
        format!("edits could not be read as an array of edit objects: {why}{also}"),
        "Send `edits` as a JSON array of {old_string, new_string} objects. A client that \
         stringifies arrays must send valid JSON. For one edit, drop `edits` and pass \
         old_string/new_string.",
    )
}

/// Adds the number of replaced sites to a success answer when the call used `replace_all`.
///
/// A bare "ok" cannot tell a `replace_all` that hit the intended two sites from one that hit
/// three or one (U-37, U-38). Without `replace_all` the count is always 1, so `replaced` is
/// `None` and the answer carries no `replaced`.
fn with_replaced(answer: Value, replaced: Option<usize>) -> Value {
    let Some(n) = replaced else { return answer };
    match answer {
        Value::Object(mut map) => {
            map.insert("replaced".to_string(), json!(n));
            Value::Object(map)
        }
        _ => json!({ "status": "ok", "replaced": n }),
    }
}

async fn perform_edit(
    path: &str,
    old_string: &str,
    new_string: &str,
    replace_all: bool,
    input: &Value,
    ctx: &ToolContext,
) -> Result<Value> {
    let resolved =
        match crate::tools::resolve_write_or_capture(ctx, "edit_file", input, path).await? {
            crate::tools::WriteOutcome::Write(p) => p,
            crate::tools::WriteOutcome::Pending(env) => return Ok(env),
        };

    let content = read_edit_target(&resolved, path)?;

    let match_count = content.matches(old_string).count();

    if match_count == 0 {
        // Frictionless recovery: an old_string delivered with literal escape
        // sequences (newline/tab as backslash-n / backslash-t) will not match
        // the file's real control characters. If decoding makes it match
        // uniquely, apply the decoded pair instead of failing.
        if let Some(decoded_old) = decode_literal_escapes(old_string) {
            let dcount = content.matches(decoded_old.as_str()).count();
            if dcount == 1 || (replace_all && dcount >= 1) {
                let decoded_new =
                    decode_literal_escapes(new_string).unwrap_or_else(|| new_string.to_string());
                let candidate = content.replace(decoded_old.as_str(), &decoded_new);
                let repaired = finalize_edit_content(
                    std::path::Path::new(path),
                    &content,
                    candidate,
                    &decoded_new,
                    |d| content.replace(decoded_old.as_str(), d),
                );
                if let Some(refusal) =
                    recovered_structural_rejection(path, &decoded_old, &decoded_new, &repaired)
                {
                    return Err(refusal.into());
                }
                let new_content = repaired.into_content();
                commit_edit(ctx, &resolved, &new_content).await?;
                return Ok(with_replaced(
                    annotate(
                        json!({
                            "status": "ok",
                            "applied_via": "escape-decoded match",
                            "note": "old_string matched after decoding literal newline/tab escapes; verify the result"
                        }),
                        changed_lines(&content, &new_content),
                        &[],
                    ),
                    replace_all.then_some(dcount),
                ));
            }
        }
        // Second-tier recovery: over-escaped quotes (backslash-quote). A common MCP-client
        // failure (5/13 edit_file stale-matches, 2026-06-09) where the client over-escapes
        // interior quotes that the file holds plain. Runs only after the conservative decode
        // above produced no unique match. Same unique-match gate keeps it safe; quote decoding
        // is whitespace-neutral, so it is sound to run before the indentation-significant bail.
        // Decodes both old and new (an over-escaping client over-escapes both); the
        // "verify the result" note flags the rare asymmetric case.
        if let Some(decoded_old) = decode_literal_escapes_incl_quotes(old_string) {
            let dcount = content.matches(decoded_old.as_str()).count();
            if dcount == 1 || (replace_all && dcount >= 1) {
                let decoded_new = decode_literal_escapes_incl_quotes(new_string)
                    .unwrap_or_else(|| new_string.to_string());
                let candidate = content.replace(decoded_old.as_str(), &decoded_new);
                let repaired = finalize_edit_content(
                    std::path::Path::new(path),
                    &content,
                    candidate,
                    &decoded_new,
                    |d| content.replace(decoded_old.as_str(), d),
                );
                if let Some(refusal) =
                    recovered_structural_rejection(path, &decoded_old, &decoded_new, &repaired)
                {
                    return Err(refusal.into());
                }
                let new_content = repaired.into_content();
                commit_edit(ctx, &resolved, &new_content).await?;
                return Ok(with_replaced(
                    annotate(
                        json!({
                            "status": "ok",
                            "applied_via": "escape-decoded match (quotes)",
                            "note": "old_string matched after decoding escaped quotes; verify the result"
                        }),
                        changed_lines(&content, &new_content),
                        &[],
                    ),
                    replace_all.then_some(dcount),
                ));
            }
        }
        // CRLF-tolerant match: exact except for a lone trailing `\r` per line. Runs for
        // every language (unlike the trim-based fallback below, it never touches
        // indentation, so it's safe even where that one is disabled) — see
        // `find_crlf_tolerant_windows` for why this exists.
        let crlf_windows = find_crlf_tolerant_windows(&content, old_string);
        if crlf_windows.len() == 1 {
            let w = &crlf_windows[0];
            let new_content = splice_crlf_window(&content, w, new_string);

            if let Some(lang) = crate::ast::detect_language(std::path::Path::new(path)) {
                // `syntax_regressed` is tree-sitter plus, for Python, the indentation scanner:
                // this branch runs before the `indentation_significant` early return below, so
                // a Python file reaches it and tree-sitter alone waves a dedent through.
                if crate::symbol::edit::syntax_regressed(&content, &new_content, lang) {
                    return Err(crate::error::RecoverableError::with_hint(
                        format!(
                            "CRLF-tolerant match at lines {}-{} would introduce syntax errors — not written",
                            w.start_line, w.end_line
                        ),
                        "Verify the target with read_file and retry edit_file with the exact text.",
                    )
                    .into());
                }
            }

            commit_edit(ctx, &resolved, &new_content).await?;
            if path.ends_with(".md") || path.ends_with(".markdown") {
                if let Ok(mut cov) = ctx.section_coverage.lock() {
                    cov.update_mtime(&resolved);
                }
            }
            return Ok(with_replaced(
                annotate(
                    json!({
                        "status": "ok",
                        "applied_via": "crlf-tolerant match",
                        "note": "old_string matched after tolerating \\r\\n vs \\n line-ending differences; verify the result"
                    }),
                    changed_lines(&content, &new_content),
                    &syntax_checked(std::path::Path::new(path), &new_content),
                ),
                // This path rewrites one window, whatever `replace_all` says.
                replace_all.then_some(1),
            ));
        }
        // Indentation-significant languages: a whitespace-normalized match could be
        // re-indented into a different block while still parsing, so the AST gate would
        // wave it through. Disable the fallback here and surface the nearest content so
        // the caller can retry with an exact match.
        if indentation_significant(path) {
            return Err(crate::error::RecoverableError::with_hint(
                not_found_msg(&content, old_string, path),
                "Whitespace-normalized matching is disabled for indentation-significant \
                 languages (indentation is semantic). Copy the exact bytes shown (or from \
                 read_file) and retry.",
            )
            .into());
        }
        let windows = find_normalized_windows(&content, old_string);
        match windows.len() {
            1 => {
                let w = &windows[0];
                let new_content = splice_normalized_window(&content, w, old_string, new_string);

                if let Some(lang) = crate::ast::detect_language(std::path::Path::new(path)) {
                    let before = crate::ast::has_syntax_errors(&content, lang);
                    let after = crate::ast::has_syntax_errors(&new_content, lang);
                    if after && !before {
                        return Err(crate::error::RecoverableError::with_hint(
                            format!(
                                "whitespace-normalized match at lines {}-{} would introduce syntax errors — not written",
                                w.start_line, w.end_line
                            ),
                            "Verify the target with read_file and retry edit_file with the exact text.",
                        )
                        .into());
                    }
                }

                commit_edit(ctx, &resolved, &new_content).await?;
                if path.ends_with(".md") || path.ends_with(".markdown") {
                    if let Ok(mut cov) = ctx.section_coverage.lock() {
                        cov.update_mtime(&resolved);
                    }
                }
                return Ok(with_replaced(
                    annotate(
                        json!({
                            "status": "ok",
                            "applied_via": "whitespace-normalized match",
                            "note": "old_string matched after normalizing indentation/line-endings; verify the result"
                        }),
                        changed_lines(&content, &new_content),
                        &syntax_checked(std::path::Path::new(path), &new_content),
                    ),
                    // One window is rewritten, whatever `replace_all` says.
                    replace_all.then_some(1),
                ));
            }
            0 => {
                let msg = not_found_msg(&content, old_string, path);
                return Err(crate::error::RecoverableError::with_hint(
                    msg,
                    "No exact or whitespace-normalized match. Copy the actual bytes shown (or from read_file) and retry.",
                ).into());
            }
            _ => {
                let ranges = windows
                    .iter()
                    .map(|w| format!("{}-{}", w.start_line, w.end_line))
                    .collect::<Vec<_>>()
                    .join(", ");
                return Err(crate::error::RecoverableError::with_hint(
                    format!("old_string matches {} regions after whitespace normalization (lines {ranges})", windows.len()),
                    "Ambiguous — add surrounding context so exactly one region matches, or fix whitespace to match one exactly.",
                ).into());
            }
        }
    }

    if match_count > 1 && !replace_all {
        let lines_str = match_lines_csv(&content, old_string);
        return Err(crate::error::RecoverableError::with_hint(
            format!(
                "old_string found {match_count} times (lines {lines_str}). Include more surrounding context or use replace_all: true."
            ),
            "Expand old_string to include unique surrounding context, or set replace_all: true to replace every occurrence.",
        )
        .into());
    }

    let candidate = content.replace(old_string, new_string);
    let (new_content, repair_note, introduced) = match finalize_edit_content(
        std::path::Path::new(path),
        &content,
        candidate,
        new_string,
        |decoded| content.replace(old_string, decoded),
    ) {
        RepairResult::Repaired(c) => (c, Some(REPAIR_NOTE), false),
        RepairResult::Clean(c) => (c, None, false),
        // The edit made a parse error the file did not have, and escape-decoding cannot fix it.
        RepairResult::Introduced(c) => (c, None, true),
    };
    // A structural edit that introduced a parse error is not written, as `edit_code` does. Any
    // other edit is written first and warned about below.
    if introduced {
        if let Some(keyword) = structural_keyword(path, old_string, new_string) {
            return Err(structural_syntax_refusal(
                keyword,
                infer_edit_hint(old_string, new_string),
            )
            .into());
        }
    }
    commit_edit(ctx, &resolved, &new_content).await?;
    // With `replace_all` the answer carries the number of replaced sites (see `with_replaced`).
    let replaced = replace_all.then_some(match_count);
    if let Some(note) = repair_note {
        return Ok(with_replaced(
            annotate(
                json!({ "status": "ok", "note": note }),
                changed_lines(&content, &new_content),
                &[],
            ),
            replaced,
        ));
    }

    // Syntax check: warn if the edit introduced parse errors (non-fatal). "Introduced" is read from
    // `finalize_edit_content`, which answers `Clean` for a file that already had errors: tree-sitter
    // cannot parse `$((10#$x))` or `${V:+$V;}`, and asking only about the file after the edit made
    // every single edit to such a script warn about an error the edit did not make (friction U-59).
    // Python also asks the indentation scanner, because tree-sitter recovers from a dedent to a
    // column no block has and from a tab/space mix without an ERROR node, and CPython refuses both
    // at import; it is compared with the file before the edit for the same reason. This is the
    // warn-don't-refuse site, so a scanner false positive costs a note, not a rewrite.
    if let Some(lang) = crate::ast::detect_language(std::path::Path::new(path)) {
        if introduced
            || (crate::ast::has_indentation_errors(&new_content, lang)
                && !crate::ast::has_indentation_errors(&content, lang))
        {
            return Ok(with_replaced(
                annotate(
                    json!({
                        "status": "ok",
                        "warning": SYNTAX_WARNING
                    }),
                    changed_lines(&content, &new_content),
                    &[],
                ),
                replaced,
            ));
        }
    }

    // Update section-coverage mtime on markdown writes so the next read
    // doesn't spuriously invalidate. The unread-section hint field was removed
    // (telemetry showed it never fired across ~1.7k edit_file calls).
    if path.ends_with(".md") || path.ends_with(".markdown") {
        if let Ok(mut cov) = ctx.section_coverage.lock() {
            cov.update_mtime(&resolved);
        }
    }

    Ok(with_replaced(
        annotate(
            json!("ok"),
            changed_lines(&content, &new_content),
            &syntax_checked(std::path::Path::new(path), &new_content),
        ),
        replaced,
    ))
}

#[cfg(test)]
#[cfg(test)]
mod tests;
