//! Text processing helpers.

/// Truncate a string to at most `max_chars` characters, appending `…` if cut.
pub fn truncate(s: &str, max_chars: usize) -> String {
    let chars: Vec<char> = s.chars().collect();
    if chars.len() <= max_chars {
        s.to_string()
    } else {
        chars[..max_chars].iter().collect::<String>() + "…"
    }
}

/// Count lines in a string. An empty string has 0 lines.
pub fn count_lines(s: &str) -> usize {
    if s.is_empty() {
        return 0;
    }
    s.lines().count()
}

/// Extract a line range from text (1-indexed, inclusive). Returns empty string
/// if the range is out of bounds.
pub fn extract_lines(text: &str, start_line: usize, end_line: usize) -> String {
    text.lines()
        .enumerate()
        .filter(|(i, _)| {
            let line = i + 1;
            line >= start_line && line <= end_line
        })
        .map(|(_, line)| line)
        .collect::<Vec<_>>()
        .join("\n")
}
/// Leading whitespace (indentation) of a line — the prefix before the first
/// non-whitespace character. Empty for an unindented or all-blank line.
pub fn leading_ws(line: &str) -> &str {
    &line[..line.len() - line.trim_start().len()]
}

/// The common base indentation of a block: the leading whitespace of the
/// least-indented non-blank line. Blank lines carry no indentation signal and
/// are ignored. Returns `""` for an empty or all-blank block.
///
/// Picking the *minimum* (rather than the first line's indent) keeps re-basing
/// correct even when the first line is more indented than a later one.
pub fn min_indent(block: &str) -> &str {
    block
        .lines()
        .filter(|l| !l.trim().is_empty())
        .map(leading_ws)
        .min_by_key(|ws| ws.len())
        .unwrap_or("")
}

/// What the literal scanner is in the middle of.
enum Scan {
    Code,
    /// A `"`/`'` literal opened on the current line, not yet known to span lines.
    Quoted(char),
    /// A literal confirmed to run until `close` appears — however many lines that
    /// takes. `escapes` is false only for raw strings, where `\` is data and must
    /// not hide the closing token.
    Spanning {
        close: String,
        escapes: bool,
    },
}

/// Non-Rust line-spanning literal opener (`"""`, `'''`, `` ` ``) at the start of `rest`.
fn non_rust_spanning_opener(rest: &str) -> Option<(usize, Scan)> {
    for triple in ["\"\"\"", "'''"] {
        if rest.starts_with(triple) {
            return Some((
                triple.len(),
                Scan::Spanning {
                    close: triple.to_string(),
                    escapes: true,
                },
            ));
        }
    }
    if rest.starts_with('`') {
        return Some((
            1,
            Scan::Spanning {
                close: "`".to_string(),
                escapes: true,
            },
        ));
    }
    None
}

/// Rust raw string opener (`r"…"`, `r#"…"#`, `br##"…"##`, `cr#"…"#`) at the start of `rest`.
/// The close token carries the same number of hashes the opener used.
fn rust_raw_string_opener(rest: &str) -> Option<(usize, Scan)> {
    let after_prefix = rest
        .strip_prefix("br")
        .or_else(|| rest.strip_prefix("cr"))
        .or_else(|| rest.strip_prefix('r'))?;
    let hashes = after_prefix.len() - after_prefix.trim_start_matches('#').len();
    if !after_prefix[hashes..].starts_with('"') {
        return None;
    }
    Some((
        rest.len() - after_prefix.len() + hashes + 1,
        Scan::Spanning {
            close: format!("\"{}", "#".repeat(hashes)),
            escapes: false,
        },
    ))
}

/// A line-spanning literal opener at the start of `rest`: the bytes it consumes
/// and the state it puts the scanner in.
fn spanning_opener(rest: &str) -> Option<(usize, Scan)> {
    non_rust_spanning_opener(rest).or_else(|| rust_raw_string_opener(rest))
}

/// Advance the scanner across one line and report the state it ends in.
///
/// A thin wrapper over [`scan_line_into`] that discards the mask. `["//"]` is the
/// line-comment set its reindent callers have always assumed.
fn scan_line(line: &str, entry: Scan) -> Scan {
    scan_line_into(line, entry, &["//"], None)
}

/// The byte written in place of every non-code byte by [`scan_line_into`].
///
/// **Not a space, and that is the whole point.** `find_def_keyword`'s needles carry a
/// TRAILING SPACE to supply their right word boundary (`"class "`, `"fn "`), so while the
/// filler was a space the mask could satisfy a needle the source never contained: a
/// possessive read as a string opener blanked `class's` to `class` + spaces, and the guard
/// then refused an edit naming a keyword the caller could search for and never find. A
/// filler that cannot appear in a needle makes that unrepresentable rather than policed.
///
/// Requirements, all load-bearing — check them before substituting anything else: one byte
/// in UTF-8, so the per-line byte-length guarantee survives; absent from every needle;
/// neither alphanumeric nor `_`, so a left word-boundary test still sees a boundary; and
/// not whitespace, so `trim_start()` in a caller's line-leading comment filter behaves as
/// it did.
const MASK_FILL: char = '\0';

/// The scanner body, shared by [`scan_line`] and [`blank_non_code`] so the two can
/// never disagree about where a literal begins or ends.
///
/// When `out` is `Some`, every byte is written to it as it is consumed: verbatim
/// when the scanner classifies it as code, and as [`MASK_FILL`] otherwise — string-literal
/// delimiters and contents, and everything from a line-comment opener to end of line.
/// Filler rather than removal, so byte length and column positions survive and a
/// caller can index the mask exactly as it would index `line`. That filler is deliberately
/// NOT a space — see [`MASK_FILL`] for why a space-filled mask could manufacture the very
/// evidence its one consumer reads.
///
/// `line_comment` is a parameter rather than the hardcoded `//` it used to be:
/// comment syntax is per-language and this scanner runs on fragments in every
/// language `edit_code` supports. A caller that does not care passes `["//"]`.
fn scan_line_into(
    line: &str,
    entry: Scan,
    line_comment: &[&str],
    mut out: Option<&mut String>,
) -> Scan {
    /// [`MASK_FILL`], not deletion — see the byte-offset guarantee above.
    fn push(out: &mut Option<&mut String>, seg: &str, code: bool) {
        let Some(buf) = out.as_mut() else { return };
        if code {
            buf.push_str(seg);
        } else {
            for _ in 0..seg.len() {
                buf.push(MASK_FILL);
            }
        }
    }

    let mut state = entry;
    let mut i = 0;
    while i < line.len() {
        let rest = &line[i..];
        let one_char = rest.chars().next().map_or(1, char::len_utf8);
        // Width of a `\x` escape: the backslash plus whatever follows it, or just the
        // backslash when it ends the line. Lazy because `rest[1..]` is only a valid
        // boundary once the leading byte is known to be the one-byte `\`.
        let escape = || 1 + rest[1..].chars().next().map_or(0, char::len_utf8);
        // Every arm computes the byte width it consumes, hands exactly that slice to
        // `push` with its classification, and then advances by the same number. The
        // single `i += n` at the bottom is what keeps mask and scanner in step: an arm
        // cannot advance without having classified what it advanced over.
        let n = match &state {
            Scan::Spanning { close, escapes } => {
                let escapes = *escapes;
                let consumed = rest
                    .strip_prefix(close.as_str())
                    .map(|after| rest.len() - after.len());
                let n = match consumed {
                    Some(n) => {
                        state = Scan::Code;
                        n
                    }
                    None if escapes && rest.starts_with('\\') => escape(),
                    None => one_char,
                };
                push(&mut out, &rest[..n], false);
                n
            }
            Scan::Quoted(quote) => {
                let quote = *quote;
                let n = if rest.starts_with('\\') {
                    // Skip the escape and what it escapes, so `\"` does not close.
                    escape()
                } else {
                    if rest.starts_with(quote) {
                        state = Scan::Code;
                    }
                    one_char
                };
                push(&mut out, &rest[..n], false);
                n
            }
            Scan::Code => {
                if line_comment.iter().any(|t| rest.starts_with(t)) {
                    // Nothing in a line comment can open a literal. Bailing here is
                    // what keeps markdown backticks in a doc comment from opening a
                    // phantom line-spanning literal.
                    push(&mut out, rest, false);
                    break;
                }
                if let Some((consumed, opened)) = spanning_opener(rest) {
                    state = opened;
                    push(&mut out, &rest[..consumed], false);
                    consumed
                } else if rest.starts_with('"') || rest.starts_with('\'') {
                    state = Scan::Quoted(rest.chars().next().unwrap_or('"'));
                    push(&mut out, &rest[..one_char], false);
                    one_char
                } else {
                    push(&mut out, &rest[..one_char], true);
                    one_char
                }
            }
        };
        i += n;
    }
    match state {
        // A `"` still open at end of line has reached the next line one of two ways:
        // a raw newline, which Rust permits inside `"…"` and which is the commonest
        // multi-line fixture shape there, or a trailing `\` continuation. A `'` can
        // only ever do the latter — no language spans lines with an unescaped `'…'`.
        // Either way the literal is now *confirmed* multi-line, so it runs to its
        // closing quote instead of resetting at every subsequent end of line.
        Scan::Quoted(quote) if quote == '"' || line.ends_with('\\') => Scan::Spanning {
            close: quote.to_string(),
            escapes: true,
        },
        // A lone `'` is a lifetime (`&'a T`) or an apostrophe in prose, not a literal.
        // Resetting bounds the misreading to the line it appeared on.
        Scan::Quoted(_) => Scan::Code,
        other => other,
    }
}

/// Blank the non-code spans of every line in `block`: string-literal delimiters and
/// contents, and everything from a line-comment opener to end of line. Code bytes
/// survive verbatim, every other byte becomes [`MASK_FILL`], so each line keeps its byte
/// length and its column positions.
///
/// The filler is **not a space**, and substituting one back reintroduces a shipped bug:
/// this function's one consumer matches needles that end in a space, so space filler let
/// the mask satisfy a needle the source did not contain. [`MASK_FILL`] carries the
/// argument and the constraints on any replacement.
///
/// Each line is scanned INDEPENDENTLY, starting in code. That is deliberate, and it
/// is what makes the function correct for its caller rather than merely cheaper:
/// `find_def_keyword` passes the lines an edit CHANGED, which are not contiguous
/// source. A quote on one changed line and a quote three changed lines later never
/// opened a literal in the file, and carrying scanner state between them would blank
/// the real code lying between two unrelated quotes — a false negative, which for
/// that caller is the strictly worse direction.
///
/// Block comments (`/* … */`) are NOT recognised: a keyword inside one, on a line
/// that does not itself begin with `/*` or `*`, still reads as code. Callers that
/// care handle the line-leading shapes themselves; the residual is named at
/// `edit_file`'s refusal site rather than silently narrowed here.
pub fn blank_non_code(block: &str, line_comment: &[&str]) -> String {
    let mut out = String::with_capacity(block.len());
    for (n, line) in block.lines().enumerate() {
        if n > 0 {
            out.push('\n');
        }
        scan_line_into(line, Scan::Code, line_comment, Some(&mut out));
    }
    out
}

/// Which lines of `block` begin inside a string literal opened on an earlier
/// line — meaning that line's leading whitespace is part of the string's
/// *value*, not code indentation. Reindenting such a line changes what the
/// program says while leaving the surrounding code looking correctly formatted,
/// and rustfmt's default `format_strings = false` will not undo it.
///
/// Deliberately a scanner, not a parser: the `reindent_*` helpers run on
/// fragments in every language `edit_code` supports, so there is no tree to
/// consult. Recognised line-spanning literals, each closed by the token that
/// opened it:
///
/// - a `"` literal left open at end of line, whether by a raw newline (Rust
///   permits those inside `"…"`) or a trailing `\` continuation
/// - a `'` literal held open by a trailing `\` (C, shell)
/// - a triple-quoted Python literal
/// - a backtick literal (JS/TS templates, Go raw strings)
/// - a Rust raw string, at any hash count
///
/// Where the scanner cannot tell, it errs toward calling a line code, because a
/// mis-indented code line is a loud failure — compiler, formatter, review — and
/// a mutated string literal is a silent one. That is why a lone `'` resets at
/// end of line rather than latching: a lifetime or an apostrophe in prose is far
/// likelier than a `'…'` spanning lines, which no supported language allows
/// unescaped. An unbalanced `"` is the opposite bet, and deliberately so — `//`
/// comments open nothing, so outside them an unclosed `"` is much likelier a
/// multi-line literal than a typo.
///
/// The worst case is a line-spanning literal that never closes: it masks every
/// line after the opener, so at most that one line is reindented and the rest
/// comes back byte-for-byte. Known blind spot: a `/* … */` block comment is not
/// tracked, so an unbalanced `"` or an odd backtick count inside one lands in
/// that worst case.
fn literal_continuation_mask(block: &str) -> Vec<bool> {
    let mut mask = Vec::with_capacity(block.split('\n').count());
    let mut state = Scan::Code;
    for line in block.split('\n') {
        mask.push(!matches!(state, Scan::Code));
        state = scan_line(line, state);
    }
    mask
}

/// [`min_indent`], blind to lines that are string-literal content. Their
/// leading whitespace is not indentation, and letting it set the base is what
/// defeats [`reindent_to`]'s no-op guard: a literal whose interior sits at
/// column 0 makes an already-correctly-indented block look dedented, so every
/// line shifts — including the literal that caused it.
///
/// The first line can never be a continuation, so the fallback to [`min_indent`]
/// is reachable only for an empty or all-blank block, where both agree on `""`.
fn min_indent_outside_literals<'a>(block: &'a str, mask: &[bool]) -> &'a str {
    block
        .split('\n')
        .zip(mask.iter().copied())
        .filter(|(line, masked)| !*masked && !line.trim().is_empty())
        .map(|(line, _)| leading_ws(line))
        .min_by_key(|ws| ws.len())
        .unwrap_or_else(|| min_indent(block))
}

/// Re-base an indented block from `agent_base` to `file_base`, preserving the
/// relative (inner) indentation of every line.
///
/// For each non-blank line: strip the `agent_base` prefix if present and prepend
/// `file_base`; for a ragged line that does not start with `agent_base`, fall
/// back to `file_base` + the trimmed line. Blank lines are emitted empty.
///
/// Lines that are string-literal continuations are emitted **verbatim** — their
/// leading whitespace is part of the string's value, so shifting it would edit
/// the program's data while looking like a formatting change. See
/// [`literal_continuation_mask`].
pub fn reindent_block(new_string: &str, agent_base: &str, file_base: &str) -> String {
    let mask = literal_continuation_mask(new_string);
    let mut out = String::with_capacity(new_string.len());
    for (idx, line) in new_string.split('\n').enumerate() {
        if idx > 0 {
            out.push('\n');
        }
        if mask.get(idx).copied().unwrap_or(false) {
            out.push_str(line);
            continue;
        }
        if line.trim().is_empty() {
            continue;
        }
        if let Some(rest) = line.strip_prefix(agent_base) {
            out.push_str(file_base);
            out.push_str(rest);
        } else {
            out.push_str(file_base);
            out.push_str(line.trim_start());
        }
    }
    out
}

/// Re-base a block so its least-indented line sits at `target_base`, preserving
/// inner structure. Returns the block **unchanged** when it is already based at
/// `target_base` — so correctly-indented input is never disturbed.
///
/// "Already based" means either of two things. The block's least-indented code
/// line is at `target_base`, or its **first** code line is. The second matters
/// when a caller has already indented the body to the symbol's column but one
/// line sits shallower — a column-0 comment, a top-level sibling. The minimum is
/// then a column the caller never chose, and shifting by it pushes every other
/// line too deep while the shallow one stays put: an `IndentationError` in
/// Python, a silently nested class in a mixed-level insert. The first line is the
/// declaration, the line that has to land at the target, so when it is already
/// there the caller has placed the block and no single shift could improve it.
///
/// The base is measured over code lines only. Measuring it over every line lets
/// a multi-line string literal whose interior sits at column 0 report the block
/// as dedented, which defeats this no-op guard and shifts the literal's contents
/// along with the code. [`reindent_block`] then leaves any literal continuation
/// in place, so a block that genuinely does need shifting keeps its strings
/// intact too.
pub fn reindent_to(block: &str, target_base: &str) -> String {
    let mask = literal_continuation_mask(block);
    match shift_source(block, &mask, target_base) {
        Some(agent_base) => reindent_block(block, agent_base, target_base),
        None => block.to_string(),
    }
}

/// Multi-line state for [`first_code_base`] while skipping leading comments,
/// Rust attributes (`#[...]` / `#![...]`), and decorators (`@Name(...)`).
enum PrefixState {
    None,
    BlockComment,
    Delimited(DelimitedState),
}

/// Scanner state for a balanced-delimiter prefix (`#[...]` / `#![...]` or `@Dec(...)`).
struct DelimitedState {
    open: char,
    close: char,
    depth: usize,
    /// `true` for Rust attributes (`#[...]`/`#![...]`), where `'` can introduce a lifetime
    /// (`'a`) rather than a string and `r#"..."#` is a raw string; `false` for `@Dec(...)`,
    /// where `'` opens a single-quoted string and `#` can start a line comment.
    rust_mode: bool,
    in_block_comment: bool,
    str_state: Scan,
}

impl DelimitedState {
    fn rust_attr() -> Self {
        Self {
            open: '[',
            close: ']',
            depth: 1,
            rust_mode: true,
            in_block_comment: false,
            str_state: Scan::Code,
        }
    }

    fn decorator_args() -> Self {
        Self {
            open: '(',
            close: ')',
            depth: 1,
            rust_mode: false,
            in_block_comment: false,
            str_state: Scan::Code,
        }
    }
}

/// Byte length of a Rust character literal starting at `s` (which begins with `'`), or `None`
/// for a lifetime (`'a`, `'static`, `'_`).
fn rust_char_literal_len(s: &str) -> Option<usize> {
    let after = s.strip_prefix('\'')?;
    if let Some(esc) = after.strip_prefix('\\') {
        if let Some(hex) = esc.strip_prefix("u{") {
            let end = hex.find('}')?;
            if end == 0
                || !hex[..end]
                    .chars()
                    .all(|c| c.is_ascii_hexdigit() || c == '_')
            {
                return None;
            }
            if hex[end + 1..].starts_with('\'') {
                // `'` + `\` + `u{` + hex + `}` + `'`
                return Some(1 + 1 + 2 + end + 1 + 1);
            }
            return None;
        }
        if let Some(hex) = esc.strip_prefix('x') {
            if hex.len() >= 3
                && hex.as_bytes()[0].is_ascii_hexdigit()
                && hex.as_bytes()[1].is_ascii_hexdigit()
                && hex.as_bytes()[2] == b'\''
            {
                // `'` + `\` + `x` + 2 hex + `'`
                return Some(6);
            }
            return None;
        }
        let c = esc.chars().next()?;
        if esc[c.len_utf8()..].starts_with('\'') {
            return Some(1 + 1 + c.len_utf8() + 1);
        }
        return None;
    }
    let c = after.chars().next()?;
    if c != '\'' && c != '\r' && after[c.len_utf8()..].starts_with('\'') {
        return Some(1 + c.len_utf8() + 1);
    }
    None
}

/// Advance a balanced-delimiter scan across `rest`. Returns `Some(after_close)` if `depth`
/// reaches 0 on this line, or `None` if the delimiter stays open at end of line.
fn scan_delimited<'a>(rest: &'a str, state: &mut DelimitedState) -> Option<&'a str> {
    let mut i = 0;
    let mut prev_char: Option<char> = None;
    while i < rest.len() {
        let slice = &rest[i..];
        let ch = slice.chars().next()?;
        let one = ch.len_utf8();

        if state.in_block_comment {
            if slice.starts_with("*/") {
                state.in_block_comment = false;
                i += 2;
                prev_char = Some('/');
            } else {
                i += one;
                prev_char = Some(ch);
            }
            continue;
        }

        match &state.str_state {
            Scan::Spanning { close, escapes } => {
                if slice.starts_with(close.as_str()) {
                    let n = close.len();
                    state.str_state = Scan::Code;
                    i += n;
                    prev_char = None;
                } else if *escapes && ch == '\\' {
                    let n = 1 + slice[1..].chars().next().map_or(0, char::len_utf8);
                    i += n;
                    prev_char = None;
                } else {
                    i += one;
                    prev_char = Some(ch);
                }
                continue;
            }
            Scan::Quoted(q) => {
                let q = *q;
                if ch == '\\' {
                    let n = 1 + slice[1..].chars().next().map_or(0, char::len_utf8);
                    i += n;
                    prev_char = None;
                } else {
                    if ch == q {
                        state.str_state = Scan::Code;
                    }
                    i += one;
                    prev_char = Some(ch);
                }
                continue;
            }
            Scan::Code => {}
        }

        if slice.starts_with("//") {
            break;
        }
        if !state.rust_mode && ch == '#' && prev_char != Some('.') {
            break;
        }
        if slice.starts_with("/*") {
            state.in_block_comment = true;
            i += 2;
            prev_char = Some('*');
            continue;
        }

        if state.rust_mode {
            if ch == '\'' {
                if let Some(n) = rust_char_literal_len(slice) {
                    i += n;
                    prev_char = Some('\'');
                    continue;
                }
                // Lifetime token (`'a`, `'static`), not a literal.
                i += one;
                prev_char = Some('\'');
                continue;
            }
            let prev_is_ident = prev_char.is_some_and(|c| c.is_alphanumeric() || c == '_');
            if let Some((n, opened)) = (!prev_is_ident)
                .then(|| rust_raw_string_opener(slice))
                .flatten()
            {
                state.str_state = opened;
                i += n;
                prev_char = None;
                continue;
            }
            if ch == '"' {
                state.str_state = Scan::Quoted('"');
                i += one;
                prev_char = Some('"');
                continue;
            }
        } else {
            if let Some((n, opened)) = non_rust_spanning_opener(slice) {
                state.str_state = opened;
                i += n;
                prev_char = None;
                continue;
            }
            if ch == '"' || ch == '\'' {
                state.str_state = Scan::Quoted(ch);
                i += one;
                prev_char = Some(ch);
                continue;
            }
        }

        if ch == state.open {
            state.depth += 1;
        } else if ch == state.close {
            state.depth -= 1;
            if state.depth == 0 {
                return Some(&rest[i + one..]);
            }
        }
        i += one;
        prev_char = Some(ch);
    }

    state.str_state = match std::mem::replace(&mut state.str_state, Scan::Code) {
        Scan::Quoted(q) if (state.rust_mode && q == '"') || rest.ends_with('\\') => {
            Scan::Spanning {
                close: q.to_string(),
                escapes: true,
            }
        }
        Scan::Quoted(_) => Scan::Code,
        other => other,
    };
    None
}

/// Parse `@<dotted-ident>` (or Kotlin `@<use-site>:<dotted-ident>`, e.g. `@get:Rule`,
/// `@file:Suppress("UNCHECKED_CAST")`) at the start of `rest`, returning the slice immediately
/// after the name, or `None` if `rest` does not begin with a valid decorator name.
fn parse_decorator_ident(rest: &str) -> Option<&str> {
    let is_start = |c: char| c.is_alphabetic() || c == '_' || c == '$';
    let is_cont = |c: char| c.is_alphanumeric() || c == '_' || c == '$';
    let consume_ident = |s: &str| -> Option<usize> {
        let first = s.chars().next()?;
        if !is_start(first) {
            return None;
        }
        let mut n = first.len_utf8();
        while let Some(c) = s[n..].chars().next() {
            if is_cont(c) {
                n += c.len_utf8();
            } else {
                break;
            }
        }
        Some(n)
    };

    let after_at = rest.strip_prefix('@')?;
    let mut i = consume_ident(after_at)?;
    // Optional Kotlin use-site target (`@get:Rule`, `@file:Suppress(...)`) on the first segment.
    if let Some(n) = after_at[i..].strip_prefix(':').and_then(consume_ident) {
        i += 1 + n;
    }
    while let Some(after_dot) = after_at[i..].strip_prefix('.') {
        let Some(n) = consume_ident(after_dot) else {
            break;
        };
        i += 1 + n;
    }
    Some(&after_at[i..])
}

/// Whether a `#`-prefixed line (already known not to be a Rust `#[...]` / `#![...]` attribute)
/// is a comment or preprocessor directive rather than code (such as a JS/TS private class member
/// `#compute() {`, `#error(msg) {`, or `#x = 1`).
fn is_hash_trivia(rest: &str) -> bool {
    let Some(after) = rest.strip_prefix('#') else {
        return false;
    };
    let Some(first) = after.chars().next() else {
        return true;
    };
    // Any character that cannot start a JS/TS private identifier (whitespace, `!`, `#`, `-`,
    // `:`, `%`, `/`, digits, etc.) is safely a comment or heading line.
    if !(first.is_alphabetic() || first == '_' || first == '$') {
        return true;
    }
    const DIRECTIVES: &[&str] = &[
        "if",
        "ifdef",
        "ifndef",
        "elif",
        "elifdef",
        "elifndef",
        "else",
        "endif",
        "define",
        "undef",
        "include",
        "import",
        "pragma",
        "error",
        "warning",
        "line",
        "region",
        "endregion",
        "nullable",
    ];
    DIRECTIVES.iter().any(|&kw| {
        let Some(tail) = after.strip_prefix(kw) else {
            return false;
        };
        let trimmed = tail.trim_start();
        if trimmed.is_empty() {
            return true;
        }
        if trimmed.starts_with('=') {
            return false;
        }
        if let Some(after_open) = trimmed.strip_prefix('(') {
            return matches!(kw, "if" | "elif")
                && !after_open.trim().is_empty()
                && !after_open.contains('{');
        }
        if trimmed.starts_with('<') {
            return matches!(kw, "include" | "import");
        }
        if trimmed.starts_with('"') {
            if tail.len() == trimmed.len() {
                return matches!(kw, "include" | "import");
            }
            return matches!(kw, "include" | "import" | "error" | "warning");
        }
        tail.len() != trimmed.len()
    })
}

/// The leading whitespace of the first line of `block` that holds a declaration: blank lines and
/// leading non-declaration prefix constructs (`//` lines, `/* ... */` / `/** doc */` blocks,
/// single-line `#` comments and preprocessor directives, Rust `#[...]` / `#![...]` attributes,
/// and `@<dotted-ident>` / `@<dotted-ident>(...)` decorators including Kotlin use-site targets)
/// are skipped, because a column-0 comment, attribute, or decorator says nothing about the column
/// its declaration sits at.
///
/// Any line where non-comment code follows a closed comment, attribute, or decorator on the SAME
/// line (e.g. `/* n */ run(x)`, `#[inline] pub fn foo()`, `@Override public void run()`) IS the
/// declaration line and returns its leading whitespace. Non-directive `#ident` lines (such as
/// JS/TS private class members `#compute() {`, `#error(msg) {`, or `#x = 1`) are likewise kept as
/// code. Because this scanner is language-agnostic, it skips `@...` decorators uniformly (it
/// cannot prevent an `IndentationError` if a caller supplies a column-0 Python decorator above an
/// already-indented `def`/`class`, though Python's syntax check still catches that; valid Python
/// edits place both at the same column and shift together). A block with no declaration line (or
/// an unclosed prefix reaching EOF) falls back to the indentation of its first non-blank line.
fn first_code_base(block: &str) -> Option<&str> {
    let mut state = PrefixState::None;
    let mut first_non_blank = None;

    for line in block.split('\n') {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        first_non_blank.get_or_insert_with(|| leading_ws(line));

        let mut rest = trimmed;
        loop {
            match &mut state {
                PrefixState::BlockComment => match rest.find("*/") {
                    None => break,
                    Some(end) => {
                        state = PrefixState::None;
                        rest = rest[end + 2..].trim_start();
                        if rest.is_empty() {
                            break;
                        }
                    }
                },
                PrefixState::Delimited(delim) => match scan_delimited(rest, delim) {
                    None => break,
                    Some(after) => {
                        state = PrefixState::None;
                        rest = after.trim_start();
                        if rest.is_empty() {
                            break;
                        }
                    }
                },
                PrefixState::None => {
                    if rest.starts_with("//") {
                        break;
                    }
                    if rest.starts_with("/*") {
                        match rest[2..].find("*/") {
                            None => {
                                state = PrefixState::BlockComment;
                                break;
                            }
                            Some(end) => {
                                rest = rest[2 + end + 2..].trim_start();
                                if rest.is_empty() {
                                    break;
                                }
                                continue;
                            }
                        }
                    }
                    if let Some(after_attr) =
                        rest.strip_prefix("#![").or_else(|| rest.strip_prefix("#["))
                    {
                        let mut delim = DelimitedState::rust_attr();
                        match scan_delimited(after_attr, &mut delim) {
                            None => {
                                state = PrefixState::Delimited(delim);
                                break;
                            }
                            Some(after) => {
                                rest = after.trim_start();
                                if rest.is_empty() {
                                    break;
                                }
                                continue;
                            }
                        }
                    }
                    if is_hash_trivia(rest) {
                        // Single-line skip for `# comment`, shebangs, `##` headings, and
                        // C/C++/C# preprocessor directives — never enters bracket tracking,
                        // and leaves JS/TS private class members (`#compute() {`) as code.
                        break;
                    }
                    if let Some(after_ident) = parse_decorator_ident(rest) {
                        if let Some(after_open) = after_ident.strip_prefix('(') {
                            let mut delim = DelimitedState::decorator_args();
                            match scan_delimited(after_open, &mut delim) {
                                None => {
                                    state = PrefixState::Delimited(delim);
                                    break;
                                }
                                Some(after) => {
                                    rest = after.trim_start();
                                    if rest.is_empty() {
                                        break;
                                    }
                                    continue;
                                }
                            }
                        }
                        let after_ws = after_ident.trim_start();
                        if after_ws.is_empty() {
                            break;
                        }
                        // Require whitespace (or a comment opener) after `@Name` so expressions
                        // like `@foo[0] = 1` or `@foo.` are treated as code, not a decorator.
                        if after_ws.len() == after_ident.len()
                            && !after_ws.starts_with("//")
                            && !after_ws.starts_with("/*")
                            && !is_hash_trivia(after_ws)
                        {
                            return Some(leading_ws(line));
                        }
                        rest = after_ws;
                        continue;
                    }
                    return Some(leading_ws(line));
                }
            }
        }
    }
    first_non_blank
}

/// The base [`reindent_to`] would shift FROM, or `None` when it returns the block untouched.
///
/// One decision, asked by both [`reindent_to`] and [`indent_unit_conflict`], so the predicate
/// can never describe a shift the function does not make.
fn shift_source<'a>(block: &'a str, mask: &[bool], target_base: &str) -> Option<&'a str> {
    let agent_base = min_indent_outside_literals(block, mask);
    // The first line can never be a literal continuation, so the mask needs no
    // consulting here; blank lines and the comments, attributes, and decorators
    // that open the block carry no indentation signal ([`first_code_base`]).
    let first_base = first_code_base(block);
    if agent_base == target_base || first_base == Some(target_base) {
        None
    } else {
        Some(agent_base)
    }
}

/// The whitespace character an indentation is made of.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IndentUnit {
    Tabs,
    Spaces,
}

impl IndentUnit {
    /// The plural a message shows a caller.
    pub fn name(self) -> &'static str {
        match self {
            IndentUnit::Tabs => "tabs",
            IndentUnit::Spaces => "spaces",
        }
    }
}

/// A body whose inner indentation is in one unit, headed for a file that indents in the other.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UnitConflict {
    /// The unit the body's own inner indentation uses.
    pub body: IndentUnit,
    /// The unit the target's indentation uses.
    pub file: IndentUnit,
}

/// Would [`reindent_to`] leave one block indented with both tabs and spaces?
///
/// [`reindent_block`] swaps the shared base and keeps every line's remaining indentation in the
/// caller's own unit, so a tab-indented body re-based onto a space-indented file comes out as the
/// file's spaces followed by the body's tabs — valid to an interpreter that accepts it, and a
/// layout whose depth depends on the reader's tab width.
/// `docs/issues/archive/2026-09-30-edit-code-rebasing-a-tab-indented-body-onto-a-space-file-mixes-indent-units.md`.
///
/// Reports a conflict only for what the shift itself would create: a line's inner indentation,
/// left in the body's unit under a base in the file's. So it stays silent where the result is
/// one unit — a body with no inner indentation converts cleanly — and where nothing is
/// re-based, where the target names no single unit, or where the text is a string literal's
/// value that [`reindent_block`] emits verbatim. A body that mixes units on its own, placed
/// where no shift happens, is the caller's bytes and not this check's to judge.
pub fn indent_unit_conflict(block: &str, target_base: &str) -> Option<UnitConflict> {
    // A base of no characters, or of both kinds, names no unit to be inconsistent with.
    let file = pure_unit(target_base)?;
    let mask = literal_continuation_mask(block);
    let agent_base = shift_source(block, &mask, target_base)?;
    block
        .split('\n')
        .zip(mask.iter().copied())
        .filter(|(line, masked)| !*masked && !line.trim().is_empty())
        // A ragged line — one not starting with the base — is rebuilt from its trimmed text by
        // `reindent_block`, so it keeps no inner indentation of its own.
        .filter_map(|(line, _)| line.strip_prefix(agent_base))
        .find_map(|rest| {
            let inner = leading_ws(rest);
            let body = match file {
                IndentUnit::Spaces => inner.contains('\t').then_some(IndentUnit::Tabs),
                IndentUnit::Tabs => inner.contains(' ').then_some(IndentUnit::Spaces),
            }?;
            Some(UnitConflict { body, file })
        })
}
/// The single unit `ws` is made of, or `None` for an empty run or one that mixes both kinds.
fn pure_unit(ws: &str) -> Option<IndentUnit> {
    match (ws.contains('\t'), ws.contains(' ')) {
        (true, false) => Some(IndentUnit::Tabs),
        (false, true) => Some(IndentUnit::Spaces),
        _ => None,
    }
}
/// The indentation unit a file is written in, as far as the file itself says.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FileIndent {
    Tabs,
    /// One indentation level is this many spaces.
    Spaces(usize),
}

impl FileIndent {
    /// What a message shows a caller: `tabs`, or `4 spaces`.
    pub fn describe(self) -> String {
        match self {
            FileIndent::Tabs => "tabs".to_string(),
            FileIndent::Spaces(n) => format!("{n} spaces"),
        }
    }
}

/// The unit `lines` are indented in, or `None` when the file does not settle it.
///
/// Read from the file, never assumed: a tab has no width of its own, so converting a tab body
/// into a space file needs the width the file actually uses, and a file that mixes both units
/// has no single answer. `None` is returned for a mixed file, for a line whose own indentation
/// mixes both, for a file with no indentation at all, and for a space width the file does not
/// firmly show (the common divisor of every indent width is below 2, or fewer than two lines
/// sit at exactly that width, so one stray comment could have set it). Multi-line string
/// literal interiors are not indentation and are skipped.
pub fn file_indent(lines: &[&str]) -> Option<FileIndent> {
    let text = lines.join("\n");
    let mask = literal_continuation_mask(&text);
    let mut tab_lines = 0usize;
    let mut widths: Vec<usize> = Vec::new();
    for (line, masked) in text.split('\n').zip(mask.iter().copied()) {
        if masked || line.trim().is_empty() {
            continue;
        }
        let ws = leading_ws(line);
        match (ws.contains('\t'), ws.contains(' ')) {
            (true, true) => return None,
            (true, false) => tab_lines += 1,
            (false, true) => widths.push(ws.len()),
            (false, false) => {}
        }
    }
    match (tab_lines > 0, widths.is_empty()) {
        (true, true) => Some(FileIndent::Tabs),
        (false, false) => {
            let step = widths.iter().copied().fold(0, gcd);
            let at_step = widths.iter().filter(|w| **w == step).count();
            (step >= 2 && at_step >= 2).then_some(FileIndent::Spaces(step))
        }
        // Both units present, or neither.
        _ => None,
    }
}

/// Convert every code line's leading whitespace in `block` to `file`'s unit, leaving string
/// literal interiors and blank lines as they are. `None` when the conversion would be a guess:
/// a line whose own indentation mixes tabs and spaces, or (into tabs) a body whose space step
/// is not at least 2.
///
/// A step is read from the body itself when converting spaces to tabs: the common divisor of
/// its indentation widths, so `    a` / `        b` is two levels of four.
pub fn convert_indent_unit(block: &str, file: FileIndent) -> Option<String> {
    let mask = literal_continuation_mask(block);
    let lines: Vec<&str> = block.split('\n').collect();
    let is_code = |i: usize| !mask.get(i).copied().unwrap_or(false) && !lines[i].trim().is_empty();
    let mut space_widths: Vec<usize> = Vec::new();
    for i in (0..lines.len()).filter(|&i| is_code(i)) {
        let ws = leading_ws(lines[i]);
        match (ws.contains('\t'), ws.contains(' ')) {
            (true, true) => return None,
            (false, true) => space_widths.push(ws.len()),
            _ => {}
        }
    }
    let tab_step = match file {
        FileIndent::Tabs => {
            let step = space_widths.iter().copied().fold(0, gcd);
            if !space_widths.is_empty() && step < 2 {
                return None;
            }
            step
        }
        FileIndent::Spaces(_) => 0,
    };
    let converted: Vec<String> = lines
        .iter()
        .enumerate()
        .map(|(i, line)| {
            if !is_code(i) {
                return (*line).to_string();
            }
            let ws = leading_ws(line);
            let rest = &line[ws.len()..];
            let new_ws = match file {
                FileIndent::Spaces(n) => ws.replace('\t', &" ".repeat(n)),
                FileIndent::Tabs if ws.contains(' ') => "\t".repeat(ws.len() / tab_step),
                FileIndent::Tabs => ws.to_string(),
            };
            format!("{new_ws}{rest}")
        })
        .collect();
    Some(converted.join("\n"))
}
/// Greatest common divisor, with `gcd(0, n) == n` so it can seed a fold.
fn gcd(a: usize, b: usize) -> usize {
    if b == 0 {
        a
    } else {
        gcd(b, a % b)
    }
}

/// Extract lines from `start_line` to `end_line` (1-indexed, inclusive) without
/// exceeding `byte_budget` bytes. Returns `(content, lines_shown, complete)`.
///
/// - `content`: the extracted lines joined with `\n`
/// - `lines_shown`: number of lines included
/// - `complete`: true if all lines in the requested range were included
///
/// **Safety valve:** always includes at least 1 line (even if it exceeds the budget)
/// to prevent infinite retry loops where the agent keeps requesting the same range.
/// Exception: if byte_budget is 0, returns nothing (edge case for testing).
///
/// # Deprecated: the caller class this serves is empty
///
/// `7712d8e6` (2026-08-25) migrated all four call sites to
/// [`extract_lines_to_json_budget`] and kept this one on the stated grounds that
/// it "keeps its raw-byte contract for callers whose budget really is raw
/// bytes". Measured 2026-08-29: that class has **no members and no place to
/// acquire one**. Every use of `INLINE_BYTE_BUDGET` in this crate feeds content
/// into a `json!({...})` tool response, where the escaped cost is the binding
/// one — which is the entire reason the JSON-aware sibling exists.
///
/// Retained rather than removed only because this crate is published and this
/// function is reachable as `codescout::util::text::extract_lines_to_budget`;
/// deleting a `pub` item is a breaking change, not a cleanup. Scheduled for
/// removal in the next breaking release — see `docs/RELEASE-TODO.md`.
///
/// Its tests are NOT dead weight: they are the direct coverage of the shared
/// [`extract_lines_with_cost`] core, including the only test that pins the
/// safety valve. Retarget them before removing this wrapper.
#[deprecated(
    note = "the raw-byte caller class is empty — every budgeted path in this crate \
            serializes to JSON. Use extract_lines_to_json_budget. Scheduled for removal \
            in the next breaking release."
)]
pub fn extract_lines_to_budget(
    text: &str,
    start_line: usize,
    end_line: usize,
    byte_budget: usize,
) -> (String, usize, bool) {
    extract_lines_with_cost(text, start_line, end_line, byte_budget, |line| {
        line.len() + 1 // +1 for the \n join separator
    })
}

/// Like [`extract_lines_to_budget`], but charges each line what it will cost
/// **after JSON string escaping** — which is the size the response is actually
/// measured against.
///
/// A tool that inlines a chunk gets buffered by `call_content` when its
/// *serialized* form exceeds `TOOL_OUTPUT_BUFFER_THRESHOLD`, yet the raw budget
/// charges `line.len() + 1`. Inside a JSON string every `\n` is two bytes, so
/// the escaping charge scales with line COUNT and short lines overshoot: a
/// 9000-byte chunk of ~1000 short lines serialized to 10169 bytes against a
/// 10000-byte threshold (measured 2026-08-25). The caller then received a
/// `@tool_*` envelope wrapping the response instead of the response itself —
/// and that envelope's hint routes into yet another buffer, which is the
/// nesting reported in
/// `docs/issues/archive/2026-08-25-run-command-nested-buffer-recursion.md`.
///
/// Use this for every budgeted chunk in this crate. The raw-byte variant
/// [`extract_lines_to_budget`] is deprecated and its caller class is empty:
/// measured 2026-08-29, every use of `INLINE_BYTE_BUDGET` here feeds a
/// `json!({...})` tool response, so the escaped charge is always the binding
/// one. This doc line previously pointed readers at that variant "where the
/// budget really is raw bytes" — a class that had zero members from the moment
/// the sentence was written, in the same commit that emptied it.
pub fn extract_lines_to_json_budget(
    text: &str,
    start_line: usize,
    end_line: usize,
    byte_budget: usize,
) -> (String, usize, bool) {
    extract_lines_with_cost(text, start_line, end_line, byte_budget, |line| {
        json_escaped_len(line) + 2 // the \n separator escapes to two bytes
    })
}

/// Byte length of `s` inside a JSON string literal, matching `serde_json`'s
/// default escaping. Computed rather than serialized, so budgeting a chunk
/// costs no allocation per line.
pub(crate) fn json_escaped_len(s: &str) -> usize {
    s.chars()
        .map(|c| match c {
            '"' | '\\' | '\n' | '\r' | '\t' | '\u{08}' | '\u{0c}' => 2,
            c if (c as u32) < 0x20 => 6, // \u00XX
            c => c.len_utf8(),
        })
        .sum()
}
/// `s` as a JSON string literal, quotes included: the form a path (or a key) takes inside a
/// `read_file("…", …)` route, which a caller copies and parses as JSON arguments. A `"` or `\` in a
/// raw path ends the string early or starts an escape; this writes them `\"` and `\\`, and a
/// control character as `\n`, `\u0001`, and so on. Non-ASCII text stays as it is.
///
/// The escaping is `serde_json`'s, the same as [`json_escaped_len`] counts, and a string always
/// serializes, so there is no error to hide behind a raw fallback.
pub(crate) fn json_quote(s: &str) -> String {
    serde_json::to_string(s).expect("a str serializes as a JSON string")
}

/// `s` as ONE POSIX shell word, or `None` when no one-line command can carry it.
///
/// A word of only `[A-Za-z0-9_@%+=:,./-]` is left as it is. Anything else is single-quoted, with
/// each `'` written `'\''`: inside single quotes the shell reads every byte as itself, so a space,
/// `"`, `\`, `$`, a backtick, `*`, `~` and non-ASCII text arrive intact, in `dash` as in `bash`.
/// Only POSIX `sh` syntax is used. A line break, a carriage return or a NUL is refused: a
/// command with one is not one line, and a tool that must name a route names none instead of a
/// broken one. The quoted word is meant for an ARGUMENT position; a leading `-` is the caller's
/// to guard (`./` before the word), because it is the command's option parser that reads it.
pub(crate) fn shell_quote(s: &str) -> Option<String> {
    if s.contains(['\n', '\r', '\0']) {
        return None;
    }
    if s.is_empty() {
        return Some("''".to_string());
    }
    let plain = |c: char| c.is_ascii_alphanumeric() || "_@%+=:,./-".contains(c);
    if s.chars().all(plain) {
        return Some(s.to_string());
    }
    Some(format!("'{}'", s.replace('\'', r"'\''")))
}
/// Test instrument: the JSON string literal that follows `marker` in `text`, parsed with a real
/// JSON parser, and the text after the literal.
///
/// A route in a hint or a refusal is text a caller copies and runs, so the check on a builder that
/// writes a path into one is to read the argument back the way the caller's parser would, not to
/// look for the path as a substring (a raw path contains itself). A literal that does not parse
/// (`marker` followed by `"a"b"`, or by a bare word) panics with the whole text.
#[cfg(test)]
pub(crate) fn json_string_after<'a>(text: &'a str, marker: &str) -> (String, &'a str) {
    let at = text
        .find(marker)
        .unwrap_or_else(|| panic!("{marker:?} is not in {text:?}"))
        + marker.len();
    let mut values = serde_json::Deserializer::from_str(&text[at..]).into_iter::<String>();
    let value = values
        .next()
        .unwrap_or_else(|| panic!("no value after {marker:?} in {text:?}"))
        .unwrap_or_else(|e| panic!("no JSON string after {marker:?} ({e}) in {text:?}"));
    (value, &text[at + values.byte_offset()..])
}

/// Shared walk behind the two budgeted extractors — they differ only in what a
/// line is charged.
///
/// **Safety valve:** always includes at least 1 line (even if it exceeds the
/// budget) to prevent infinite retry loops where the caller keeps requesting the
/// same range. Exception: a zero budget returns nothing.
fn extract_lines_with_cost(
    text: &str,
    start_line: usize,
    end_line: usize,
    byte_budget: usize,
    cost: impl Fn(&str) -> usize,
) -> (String, usize, bool) {
    // Edge case: zero budget returns nothing
    if byte_budget == 0 {
        return ("".to_string(), 0, false);
    }

    let mut result_lines: Vec<&str> = Vec::new();
    let mut bytes_used: usize = 0;
    let mut hit_end = true; // assume complete unless budget breaks us out

    for (i, line) in text.lines().enumerate() {
        let lineno = i + 1;
        if lineno < start_line {
            continue;
        }
        if lineno > end_line {
            break;
        }

        let line_bytes = cost(line);
        if bytes_used + line_bytes > byte_budget && !result_lines.is_empty() {
            hit_end = false;
            break;
        }

        result_lines.push(line);
        bytes_used += line_bytes;
    }

    let lines_shown = result_lines.len();
    (result_lines.join("\n"), lines_shown, hit_end)
}
/// Clip `s` to at most `max` bytes, keeping the START, on a `char` boundary.
pub(crate) fn clip_to_bytes(s: &str, max: usize) -> &str {
    if s.len() <= max {
        return s;
    }
    let mut end = max;
    while end > 0 && !s.is_char_boundary(end) {
        end -= 1;
    }
    &s[..end]
}

/// Clip `s` to at most its last `max` bytes, on a `char` boundary.
///
/// The mirror of [`clip_to_bytes`]: the boundary search moves FORWARD, so the result is
/// never longer than `max` and never starts inside a character.
pub(crate) fn clip_tail_to_bytes(s: &str, max: usize) -> &str {
    if s.len() <= max {
        return s;
    }
    let mut start = s.len() - max;
    while start < s.len() && !s.is_char_boundary(start) {
        start += 1;
    }
    &s[start..]
}

/// Bound `text` to `budget` bytes by eliding its MIDDLE: the first and last halves of the
/// budget survive, and a marker sits between them.
///
/// **Both ends, because each is where something different lives.** The head of a JSON
/// document shows its shape; the tail of a stream is where a wrapper writes its verdict; a
/// failure section opens with the first panic and closes on the list of failing names.
/// Keeping one end would answer one question and silently drop the other.
///
/// `original_len` is the text as its SOURCE wrote it, which can be longer than `text` when an
/// earlier step already cut it (a line summary does), and the marker reports THAT: "N of M
/// bytes shown" with `M` measured after an earlier elision would under-report what is behind
/// the handle. Text already within `budget` is returned untouched, so no short input changes.
///
/// `label` names what was cut (`stdout`, `failures`, a JSON key). `remedy` is the rest of the
/// marker's sentence and must be TRUE of this caller: `all of it: output_id` is right for a
/// stream whose raw bytes sit behind that handle, and wrong for a field that exists only in
/// the response. It is spelled by the caller and never substituted afterwards, because
/// `stdout` is the command's own bytes and must not be rewritten after the fact.
pub(crate) fn elide_middle_bytes(
    text: String,
    original_len: usize,
    budget: usize,
    label: &str,
    remedy: &str,
) -> String {
    if text.len() <= budget {
        return text;
    }
    let half = budget / 2;
    let head = clip_to_bytes(&text, half);
    let tail = clip_tail_to_bytes(&text, half);
    let shown = head.len() + tail.len();
    format!("{head}\n--- {label}: {shown} of {original_len} bytes shown; {remedy} ---\n{tail}")
}
/// Longest prefix of `s` whose JSON-escaped length is at most `max`, on a `char` boundary.
///
/// The unit differs from [`clip_to_bytes`] where it matters: a control character is 1 raw byte
/// and 6 serialized, so a raw-byte clip of control-heavy text overflows the response it was sized
/// for. Returns the empty string only when `max` is smaller than the first character's cost.
pub(crate) fn clip_head_escaped(s: &str, max: usize) -> &str {
    let mut used = 0usize;
    for (i, c) in s.char_indices() {
        let cost = json_escaped_len(c.encode_utf8(&mut [0u8; 4]));
        if used + cost > max {
            return &s[..i];
        }
        used += cost;
    }
    s
}

/// Longest suffix of `s` whose JSON-escaped length is at most `max`, on a `char` boundary: the
/// mirror of [`clip_head_escaped`].
pub(crate) fn clip_tail_escaped(s: &str, max: usize) -> &str {
    let mut used = 0usize;
    for (i, c) in s.char_indices().rev() {
        let cost = json_escaped_len(c.encode_utf8(&mut [0u8; 4]));
        if used + cost > max {
            return &s[i + c.len_utf8()..];
        }
        used += cost;
    }
    s
}

/// [`elide_middle_bytes`], bounded in JSON-ESCAPED bytes: the result, marker included, serializes
/// to at most `max_escaped` bytes, and uses all but a character or two of them.
///
/// One pass, no reserve and no shrink loop. The marker's own escaped cost is computed (with
/// `shown` at its widest, the original length, so the real marker can only be shorter), and the
/// rest is split into two halves that are each clipped in ESCAPED bytes. Text dense in quotes,
/// newlines or control characters (2 to 6 serialized bytes each) therefore keeps as much as fits
/// instead of overflowing, and ordinary text is not under-filled by a guessed reserve. The head and
/// tail cannot overlap: together they hold at most `max_escaped` less the marker, which is less
/// than the whole text's escaped length, or the text would have fit.
///
/// Text that already fits is returned untouched. With no room for a marker beside any text at all
/// the head alone is returned: showing something beats showing nothing, and it is clipped in
/// escaped bytes too, so even then the result fits. Never over `max_escaped`.
pub(crate) fn elide_middle_escaped(
    text: &str,
    original_len: usize,
    max_escaped: usize,
    label: &str,
    remedy: &str,
) -> String {
    if json_escaped_len(text) <= max_escaped {
        return text.to_string();
    }
    let widest =
        format!("\n--- {label}: {original_len} of {original_len} bytes shown; {remedy} ---\n");
    let marker_len = json_escaped_len(&widest);
    if max_escaped <= marker_len + 1 {
        return clip_head_escaped(text, max_escaped).to_string();
    }
    let half = (max_escaped - marker_len) / 2;
    let head = clip_head_escaped(text, half);
    let tail = clip_tail_escaped(text, half);
    let shown = head.len() + tail.len();
    format!("{head}\n--- {label}: {shown} of {original_len} bytes shown; {remedy} ---\n{tail}")
}

/// Leading token of the header that opens a summarized, tail-kept `stderr` field.
///
/// Distinct from [`lines_omitted_marker`], and the distinction is the point: that marker elides a
/// MIDDLE, this one drops a HEAD. A reader who mistakes which end was cut goes looking for the
/// missing lines in the wrong place, and both markers sit in the same envelope. Text for the reader
/// only: whether a field was cut travels in the envelope's cut record (`crate::tools::record_cut`),
/// never in this literal, which a program can print.
pub(crate) const STDERR_TAIL_MARKER: &str = "--- stderr TAIL:";

/// The line a line-eliding summary puts where it dropped `omitted` lines from the middle, newline
/// not included. Text for the reader only, like [`STDERR_TAIL_MARKER`]: a program can print the same
/// line, so nothing reads it back to decide whether a field was cut.
pub(crate) fn lines_omitted_marker(omitted: usize) -> String {
    format!("--- {omitted} lines omitted ---")
}

// `extract_lines_to_budget` is deprecated but deliberately still exercised here:
// its nine tests are the direct coverage of the shared `extract_lines_with_cost`
// core, and one of them is the only test pinning the safety valve. Scoped to the
// test module so a deprecated call in production code still fails the gate.
#[allow(deprecated)]
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn truncate_short_unchanged() {
        assert_eq!(truncate("hello", 10), "hello");
    }
    // -- json_quote / shell_quote: a path inside a route a caller copies and runs --

    /// Names a path can carry that break a route written raw: a space, `"`, `'`, `\`, `$`, a backtick,
    /// glob and operator characters, a leading `-`, a tab, a line break, and non-ASCII text.
    const AWKWARD: [&str; 19] = [
        "sp ace",
        "q\"uote",
        "it's",
        "back\\slash",
        "dollar $HOME $(echo pwned) ${x}",
        "back`tick`",
        "ünï€😀 日本",
        "glob *?[a]",
        "semi;amp&pipe|gt>lt<",
        "-dash",
        "~tilde",
        "~",
        "tab\there",
        "#hash !bang %pct =eq",
        "a\"b\\c 'd' $e `f` ü",
        "''",
        "{a,b}",
        "x{1..3}y",
        "line\nbreak",
    ];

    #[test]
    fn json_quote_parses_back_to_the_exact_name_with_a_real_json_parser() {
        for name in AWKWARD {
            let q = json_quote(name);
            assert!(
                q.starts_with('"') && q.ends_with('"') && !q.contains('\n'),
                "{name:?}: not one quoted line: {q}"
            );
            let back: String = serde_json::from_str(&q)
                .unwrap_or_else(|e| panic!("{name:?}: {q} is not a JSON string: {e}"));
            assert_eq!(back, name, "{name:?} did not round-trip through {q}");
        }
        // Exact bytes for the two characters that end a string or start an escape: the parser
        // above would accept a lenient reading of either, so pin them.
        assert_eq!(json_quote("a\"b\\c"), r#""a\"b\\c""#);
        assert_eq!(json_quote("x\ny"), r#""x\ny""#);
    }

    /// Run `script` under `sh -c` (and under `dash` when this machine has it: Ubuntu CI's
    /// `/bin/sh` is dash, and a quoting that only `bash` reads right would pass here and fail
    /// there). Returns `(shell, stdout)` per shell that ran.
    #[cfg(unix)]
    fn run_in_shells(script: &str) -> Vec<(&'static str, Vec<u8>)> {
        let mut ran = Vec::new();
        for shell in ["sh", "dash"] {
            let out = match std::process::Command::new(shell)
                .arg("-c")
                .arg(script)
                .output()
            {
                Ok(o) => o,
                Err(e) => {
                    eprintln!("shell {shell} not run: {e}");
                    continue;
                }
            };
            assert!(
                out.status.success(),
                "{shell} -c {script:?} failed: {}",
                String::from_utf8_lossy(&out.stderr)
            );
            ran.push((shell, out.stdout));
        }
        assert!(!ran.is_empty(), "no POSIX shell ran");
        ran
    }

    #[test]
    #[cfg(unix)]
    fn shell_quote_makes_one_word_that_the_shell_reads_back_byte_for_byte() {
        for name in AWKWARD.into_iter().filter(|n| !n.contains('\n')) {
            let quoted = shell_quote(name).unwrap_or_else(|| panic!("{name:?} refused"));
            // `$#` is the number of words, `$1` the first: one word, equal to the name.
            let script = format!("set -- {quoted}; printf '%s' \"$#:$1\"");
            for (shell, out) in run_in_shells(&script) {
                assert_eq!(
                    out,
                    format!("1:{name}").into_bytes(),
                    "{shell}: {name:?} quoted as {quoted} is not one word equal to the name"
                );
            }
        }
    }
    /// The set of characters `shell_quote` leaves bare is the one place a widening is silent: a name
    /// made only of the added character reads back right when the shell has no use for it, and
    /// wrongly when it does. So every printable ASCII character is read back, alone, doubled and
    /// inside a word, by one shell process per shell.
    #[test]
    #[cfg(unix)]
    fn shell_quote_reads_back_every_printable_ascii_character_alone_and_inside_a_word() {
        let mut names = Vec::new();
        for b in (0x20u8..0x7f).chain([b'\t', 0x1b]) {
            let c = b as char;
            names.push(c.to_string());
            names.push(format!("{c}{c}"));
            names.push(format!("x{c}y"));
        }
        let script: String = names
            .iter()
            .map(|n| {
                format!(
                    "set -- {}; printf '%s\\n' \"$#:$1\"\n",
                    shell_quote(n).unwrap()
                )
            })
            .collect();
        let want: String = names.iter().map(|n| format!("1:{n}\n")).collect();
        for (shell, out) in run_in_shells(&script) {
            let got = String::from_utf8(out).unwrap();
            for (g, w) in got.lines().zip(want.lines()) {
                assert_eq!(g, w, "{shell}");
            }
            assert_eq!(got, want, "{shell}");
        }
    }

    #[test]
    fn shell_quote_names_no_word_for_a_line_break_a_carriage_return_or_a_nul() {
        for name in ["a\nb", "\n", "a\r", "a\0b", "trailing\n"] {
            assert_eq!(shell_quote(name), None, "{name:?}");
        }
        // Control: a tab is one line and is quoted, not refused.
        assert!(shell_quote("a\tb").is_some());
    }

    #[test]
    fn shell_quote_leaves_a_plain_word_and_a_buffer_ref_as_they_are() {
        for plain in [
            "@cmd_0123abcd",
            "@cmd_0123abcd.err",
            "@file_89abcdef",
            "src/util/text.rs",
            "/tmp/a-b_c.d/e+f=g,h:i%j@k",
        ] {
            assert_eq!(shell_quote(plain).as_deref(), Some(plain), "{plain}");
        }
        assert_eq!(shell_quote("").as_deref(), Some("''"));
        assert_eq!(shell_quote("a b").as_deref(), Some("'a b'"));
        assert_eq!(shell_quote("it's").as_deref(), Some(r"'it'\''s'"));
        assert_eq!(shell_quote("$x").as_deref(), Some("'$x'"));
        // Brace expansion (`{a,b}`, `{1..3}`) happens in bash and zsh, so a brace is never bare.
        assert_eq!(shell_quote("{a,b}").as_deref(), Some("'{a,b}'"));
        assert_eq!(shell_quote("x{1..3}y").as_deref(), Some("'x{1..3}y'"));
    }

    // -- elide_middle_escaped: the unit is serialized bytes, and the marker tells the truth --

    #[test]
    fn elide_middle_escaped_cuts_text_whose_raw_length_fits_but_whose_escaped_length_does_not() {
        // 500 control characters are 500 raw bytes and 3,000 serialized. Under a budget of 1,000
        // the RAW length fits and the response would not: the cut must be decided on the
        // serialized length (mutation U3, 2026-10-05).
        let text = "\u{1}".repeat(500);
        let cut = elide_middle_escaped(&text, text.len(), 1_000, "stderr", "R");
        assert!(
            json_escaped_len(&cut) <= 1_000,
            "{} B escaped",
            json_escaped_len(&cut)
        );
        assert!(cut.contains("bytes shown"), "a cut must say so");
    }

    #[test]
    fn elide_middle_escaped_reports_the_bytes_it_actually_kept() {
        // `shown` is head plus tail, `of` is the original length: parsed out of the marker and
        // compared with the real halves (mutation U7, 2026-10-05).
        let text = format!("HEAD{}TAIL", "m".repeat(5_000));
        let cut = elide_middle_escaped(&text, text.len(), 1_000, "x", "R");
        let (head, rest) = cut.split_once("\n--- x: ").expect("a marker");
        let (marker, tail) = rest.split_once(" bytes shown; R ---\n").expect("its end");
        let (shown, of) = marker.split_once(" of ").expect("shown of total");
        assert_eq!(shown.parse::<usize>().unwrap(), head.len() + tail.len());
        assert_eq!(of.parse::<usize>().unwrap(), text.len());
        assert!(head.starts_with("HEAD") && tail.ends_with("TAIL"));
    }
    /// The marker's `shown` is the RAW bytes of head plus tail, whatever their escaped cost and
    /// whatever the budget's parity. The first version of this test used ASCII and an even remainder,
    /// where `max_escaped - marker_len` (the escaped budget) and `head.len() + tail.len()` are the same
    /// number, so the mutant `shown = max_escaped - marker_len` survived it (2026-10-05 review).
    /// Each input below separates them: control characters (6 serialized B per raw B), quotes (2), a
    /// 3-byte character whose boundary rounds the halves down, and ASCII with an ODD remainder, where
    /// the halves hold one byte fewer than the remainder.
    #[test]
    fn elide_middle_escaped_reports_raw_bytes_kept_for_escape_heavy_and_odd_remainders() {
        fn marker_len(label: &str, remedy: &str, original: usize) -> usize {
            json_escaped_len(&format!(
                "\n--- {label}: {original} of {original} bytes shown; {remedy} ---\n"
            ))
        }
        let ctrl = "\u{1}".repeat(2_000);
        let quotes = format!("HEAD{}TAIL", "\"".repeat(2_000));
        let euros = "€".repeat(2_000);
        let ascii = format!("HEAD{}TAIL", "m".repeat(5_000));
        let ml = |t: &str| marker_len("x", "R", t.len());
        let cases: Vec<(&str, &str, usize)> = vec![
            ("control characters", &ctrl, 1_000),
            ("quotes", &quotes, 1_000),
            ("a 3-byte character", &euros, 1_000),
            // remainders of exactly 1,001 (odd) and 1,000 (even) bytes beside the marker
            ("ascii, odd remainder", &ascii, ml(&ascii) + 1_001),
            ("ascii, even remainder", &ascii, ml(&ascii) + 1_000),
        ];
        for (what, text, max) in cases {
            let cut = elide_middle_escaped(text, text.len(), max, "x", "R");
            let (head, rest) = cut
                .split_once("\n--- x: ")
                .unwrap_or_else(|| panic!("{what}: no marker"));
            let (marker, tail) = rest
                .split_once(" bytes shown; R ---\n")
                .unwrap_or_else(|| panic!("{what}: unterminated marker"));
            let (shown, of) = marker.split_once(" of ").expect("shown of total");
            assert_eq!(
                shown.parse::<usize>().unwrap(),
                head.len() + tail.len(),
                "{what}: `shown` is not the raw bytes kept"
            );
            assert_eq!(of.parse::<usize>().unwrap(), text.len(), "{what}");
            assert!(
                json_escaped_len(&cut) <= max,
                "{what}: {} B escaped over {max}",
                json_escaped_len(&cut)
            );
        }
    }

    #[test]
    fn elide_middle_escaped_never_splits_a_character_and_keeps_text_that_fits() {
        let euros = "€".repeat(5_000);
        let cut = elide_middle_escaped(&euros, euros.len(), 1_000, "x", "R");
        assert!(json_escaped_len(&cut) <= 1_000);
        assert!(cut.starts_with('€') && cut.ends_with('€'));
        let small = "fits";
        assert_eq!(elide_middle_escaped(small, 4, 1_000, "x", "R"), small);
    }

    #[test]
    fn leading_ws_extracts_indent() {
        assert_eq!(leading_ws("    x"), "    ");
        assert_eq!(leading_ws("\t\tx"), "\t\t");
        assert_eq!(leading_ws("x"), "");
        assert_eq!(leading_ws("   "), "   ");
    }

    #[test]
    fn min_indent_picks_least_indented_nonblank() {
        // signature at 4, body at 8 -> base is the shallower 4.
        assert_eq!(min_indent("    def f():\n        return 1"), "    ");
        // blank lines carry no signal and are ignored.
        assert_eq!(min_indent("\n    a\n\n        b\n"), "    ");
        // all-blank / empty -> "".
        assert_eq!(min_indent("\n  \n"), "");
        assert_eq!(min_indent(""), "");
    }

    #[test]
    fn reindent_to_shifts_dedented_body_to_target() {
        // The reported bug: a method body dedented to column 0, re-based into a
        // class at column 4 — the inner +4 step is preserved (lands at 8).
        let body = "def method(self):\n    return self.x";
        let out = reindent_to(body, "    ");
        assert_eq!(out, "    def method(self):\n        return self.x");
    }

    #[test]
    fn reindent_to_noop_when_already_based() {
        let body = "    def method(self):\n        return self.x";
        // Already at the target column -> returned byte-for-byte unchanged.
        assert_eq!(reindent_to(body, "    "), body);
    }

    #[test]
    fn reindent_to_dedents_when_target_shallower() {
        let body = "        a = 1\n            b = 2";
        assert_eq!(reindent_to(body, ""), "a = 1\n    b = 2");
    }

    #[test]
    fn reindent_to_preserves_blank_lines() {
        let body = "a\n\nb";
        assert_eq!(reindent_to(body, "  "), "  a\n\n  b");
    }
    #[test]
    fn reindent_to_trusts_a_first_line_already_at_the_target_over_a_shallower_later_line() {
        // A caller who already indented the body to the symbol's column, then put ONE
        // column-0 line in it -- a comment, a preprocessor line, a top-level sibling. The
        // minimum indent is then 0, which is not the caller's base, and shifting by it
        // pushes every OTHER line four columns too deep while the column-0 line stays put.
        // In Python that is an IndentationError; edit_code's sibling-drop guard then
        // reports it as a "stale LSP range". The FIRST line is the declaration -- the line
        // that must land at the target -- so when it is already there, nothing needs moving.
        let body = "    def a(self):\n        x = 1\n# note\n        return x";
        assert_eq!(reindent_to(body, "    "), body);
    }

    #[test]
    fn reindent_to_leaves_a_mixed_level_body_alone_when_its_first_line_is_at_the_target() {
        // The shape from the open mixed-level insert bug: a method at the target column
        // followed by a top-level class at column 0. One shift cannot place both levels, so
        // the only correct answer is the caller's own layout. Shifting nests `class B`
        // inside the method's class, which Python accepts and pytest silently stops
        // collecting.
        let body = "    def m(self):\n        pass\n\nclass B:\n    pass";
        assert_eq!(reindent_to(body, "    "), body);
    }

    #[test]
    fn reindent_to_still_shifts_when_the_first_line_is_not_at_the_target() {
        // Bounds the two tests above from the other side: the first-line rule must fire
        // only when the first line IS at the target. A column-0 first line with a column-0
        // comment below it is the ordinary dedented body and must still be re-based.
        let body = "def a(self):\n    x = 1\n# note\n    return x";
        assert_eq!(
            reindent_to(body, "    "),
            "    def a(self):\n        x = 1\n    # note\n        return x"
        );
    }

    #[test]
    fn reindent_to_measures_the_first_base_on_the_first_code_line_after_a_doc_comment() {
        // The shape a `symbols include_body` copy of a class method has: the range starts at
        // the first token, so the `/** doc */` is at column 0, while every later line keeps
        // the column it has in the file. The doc says nothing about the base of the block; the
        // declaration under it does, and it is already at the target. Shifting by the doc's
        // column 0 pushes `run(` and its body two columns too deep.
        let body = "/** mixed doc */\n  run(x) {\n    return x;\n  }";
        assert_eq!(reindent_to(body, "  "), body);
    }

    #[test]
    fn reindent_to_skips_a_multi_line_doc_block_and_a_line_comment_to_find_the_first_base() {
        let block_doc = "/**\n * doc\n * more\n */\n  run(x) {\n    return x;\n  }";
        assert_eq!(reindent_to(block_doc, "  "), block_doc);
        let line_note = "// note\n  run(x) {\n    return x;\n  }";
        assert_eq!(reindent_to(line_note, "  "), line_note);
    }

    #[test]
    fn reindent_to_still_shifts_a_dedented_body_that_starts_with_a_doc_comment() {
        // Bounds the test above: when the declaration under the doc is not at the target
        // either, this is the ordinary dedented body and the whole block moves together.
        let body = "/** doc */\nrun(x) {\n  return x;\n}";
        assert_eq!(
            reindent_to(body, "  "),
            "  /** doc */\n  run(x) {\n    return x;\n  }"
        );
    }

    #[test]
    fn reindent_to_counts_a_line_that_holds_code_after_a_closed_comment_as_the_first_code_line() {
        // `/* n */ run(x) {` is code. Skipping it as a comment would take the base from the
        // `return` line, which sits at the target by chance, and leave the block unshifted.
        let body = "/* n */ run(x) {\n  return x;\n}";
        assert_eq!(
            reindent_to(body, "  "),
            "  /* n */ run(x) {\n    return x;\n  }"
        );
    }

    #[test]
    fn reindent_to_falls_back_to_the_first_line_when_the_block_is_only_comments() {
        let body = "// only\n// notes";
        assert_eq!(reindent_to(body, "  "), "  // only\n  // notes");
    }

    #[test]
    fn reindent_to_skips_hash_comments_and_directives_to_find_first_code_base() {
        // Python col-0 `# comment` above a method already at the target column: no double-indent.
        let py_indented = "# helper\n    def run(self):\n        return 1";
        assert_eq!(reindent_to(py_indented, "    "), py_indented);

        // Bare `#`, non-identifier `#` comment markers (`#!`, `##`, `#-----`, `#:`, `#%%`), and
        // C/C++/C# preprocessor directives all skip as trivia.
        for prefix in [
            "#",
            "#!/usr/bin/env bash",
            "## section",
            "#-----",
            "#: note",
            "#%%",
            "#ifdef DEBUG",
            "#elif (BAR)",
            "#elifdef FOO",
            "#elifndef BAR",
            "#pragma once",
            "#region helpers",
            "#nullable enable",
            "#if(FOO)",
            "#include<stdio.h>",
            "#include\"local.h\"",
            "#import \"Foo.h\"",
            "#error \"unsupported\"",
        ] {
            let block = format!("{prefix}\n    void run() {{\n        work();\n    }}");
            assert_eq!(reindent_to(&block, "    "), block, "prefix {prefix:?}");
        }

        // Dedented `# comment` + col-0 `def`: both are at col 0, so the whole block shifts.
        let py_dedented = "# helper\ndef run(self):\n    return 1";
        assert_eq!(
            reindent_to(py_dedented, "    "),
            "    # helper\n    def run(self):\n        return 1"
        );
    }

    #[test]
    fn reindent_to_keeps_js_ts_private_class_members_as_code_and_shifts_them() {
        // B1 regression guard: `#compute() {` and `#x = ...` are JS/TS private class members,
        // NOT `#` comments or preprocessor directives — skipping line 1 would read `  return 1;`
        // at `target_base` and leave the declaration stranded at column 0.
        let private_method = "#compute() {\n  return 1;\n}";
        assert_eq!(
            reindent_to(private_method, "  "),
            "  #compute() {\n    return 1;\n  }"
        );

        let private_field = "#x = () => {\n  return 1;\n};";
        assert_eq!(
            reindent_to(private_field, "  "),
            "  #x = () => {\n    return 1;\n  };"
        );

        // Private member whose name starts with a directive keyword (`if`, `line`, `error`) must
        // still be treated as code because the next character is an identifier char, not a delimiter.
        let directive_prefix = "#if_ready() {\n  return true;\n}";
        assert_eq!(
            reindent_to(directive_prefix, "  "),
            "  #if_ready() {\n    return true;\n  }"
        );

        // Private members whose EXACT name matches a C/C++ directive (`#error`, `#line`):
        // method calls, arrow-function initializers, multi-line signatures, and TS generics must
        // all stay code and shift onto `target_base`.
        let error_method = "#error(msg) {\n  console.error(msg);\n}";
        assert_eq!(
            reindent_to(error_method, "  "),
            "  #error(msg) {\n    console.error(msg);\n  }"
        );
        let error_field = "#error = (msg) => {\n  return msg;\n};";
        assert_eq!(
            reindent_to(error_field, "  "),
            "  #error = (msg) => {\n    return msg;\n  };"
        );
        let line_method = "#line (x) {\n  return x;\n}";
        assert_eq!(
            reindent_to(line_method, "  "),
            "  #line (x) {\n    return x;\n  }"
        );
        let error_multiline = "#error(\n  msg,\n) {\n  return msg;\n}";
        assert_eq!(
            reindent_to(error_multiline, "  "),
            "  #error(\n    msg,\n  ) {\n    return msg;\n  }"
        );
        let error_generic = "#error<T>(x: T) {\n  return x;\n}";
        assert_eq!(
            reindent_to(error_generic, "  "),
            "  #error<T>(x: T) {\n    return x;\n  }"
        );
    }

    #[test]
    fn reindent_to_does_not_enter_bracket_tracking_for_plain_hash_comments() {
        // Plain `# [TODO] note` and `# [unclosed` are single-line comments, NOT Rust attributes:
        // they must never enter `[`/`]` tracking or swallow the col-0 `def` underneath.
        let todo_note = "# [TODO] note\ndef run():\n    return 1";
        assert_eq!(
            reindent_to(todo_note, "    "),
            "    # [TODO] note\n    def run():\n        return 1"
        );
        let unclosed_bracket = "# [unclosed\ndef run():\n    return 1";
        assert_eq!(
            reindent_to(unclosed_bracket, "    "),
            "    # [unclosed\n    def run():\n        return 1"
        );
    }

    #[test]
    fn reindent_to_skips_standalone_decorators_and_shifts_dedented_ones() {
        // Col-0 `@Get()` above an already-indented TS method: no double-indent.
        let ts_indented = "@Get()\n  run() {\n    return 1;\n  }";
        assert_eq!(reindent_to(ts_indented, "  "), ts_indented);

        // Col-0 `@Override` and dotted Java annotation with trailing comment above indented method.
        let java_indented = "@Override\n    public void run() {\n        work();\n    }";
        assert_eq!(reindent_to(java_indented, "    "), java_indented);
        let java_dotted =
            "@java.lang.SuppressWarnings(\"unchecked\") // note\n    public void run() {\n        work();\n    }";
        assert_eq!(reindent_to(java_dotted, "    "), java_dotted);

        // Kotlin use-site target decorators (`@get:Rule`, `@file:Suppress(...)`) above indented decls.
        let kotlin_rule = "@get:Rule\n    val tempFolder = TemporaryFolder()";
        assert_eq!(reindent_to(kotlin_rule, "    "), kotlin_rule);
        let kotlin_suppress =
            "@file:Suppress(\"UNCHECKED_CAST\")\n    fun run() {\n        work()\n    }";
        assert_eq!(reindent_to(kotlin_suppress, "    "), kotlin_suppress);
        let kotlin_dotted_target = "@get:com.example.MyAnn(1)\n    val value: Int = 1";
        assert_eq!(
            reindent_to(kotlin_dotted_target, "    "),
            kotlin_dotted_target
        );

        // Inline Kotlin use-site target + decl at col 0 is code -> shifts.
        let kotlin_inline = "@get:Rule val x = 1\n    val y = 2";
        assert_eq!(
            reindent_to(kotlin_inline, "    "),
            "    @get:Rule val x = 1\n        val y = 2"
        );
        // Malformed `@foo: bar` / `@:Rule` are NOT decorators -> shift as code.
        let bad_colon = "@foo: bar\n    baz()";
        assert_eq!(
            reindent_to(bad_colon, "    "),
            "    @foo: bar\n        baz()"
        );
        let leading_colon = "@:Rule\n    baz()";
        assert_eq!(
            reindent_to(leading_colon, "    "),
            "    @:Rule\n        baz()"
        );

        // Col-0 `@Get()` + col-0 method (TS) and col-0 `@dataclass` + col-0 `class` (Python):
        // both shift together onto `target_base`.
        let ts_dedented = "@Get()\nrun() {\n  return 1;\n}";
        assert_eq!(
            reindent_to(ts_dedented, "  "),
            "  @Get()\n  run() {\n    return 1;\n  }"
        );
        let py_dedented = "@dataclass  # immutable\nclass Item:\n    x: int";
        assert_eq!(
            reindent_to(py_dedented, "    "),
            "    @dataclass  # immutable\n    class Item:\n        x: int"
        );
    }

    #[test]
    fn reindent_to_skips_multiline_decorators_including_strings_and_comments_inside() {
        // Multi-line TS decorator with nested parens/strings/comments containing `)`.
        let multi = "@Component({\n  selector: 'a)b',\n  // trailing ) in comment\n  template: `<div>)</div>`,\n})\n  export class App {\n    run() {}\n  }";
        assert_eq!(reindent_to(multi, "  "), multi);

        // Multi-line decorator + col-0 class (TS) and col-0 Python multi-line decorator with
        // `# comment )` + col-0 `def`: both shift cleanly to target.
        let multi_dedented =
            "@Component({\n  selector: 'app',\n})\nexport class App {\n  run() {}\n}";
        assert_eq!(
            reindent_to(multi_dedented, "  "),
            "  @Component({\n    selector: 'app',\n  })\n  export class App {\n    run() {}\n  }"
        );
        let py_multi_dedented = "@app.route(\n    '/home',  # note )\n)\ndef home():\n    return 1";
        assert_eq!(
            reindent_to(py_multi_dedented, "    "),
            "    @app.route(\n        '/home',  # note )\n    )\n    def home():\n        return 1"
        );
    }

    #[test]
    fn reindent_to_does_not_skip_inline_decorators_or_invalid_at_tokens() {
        // Inline decorator + declaration on the same line: MUST NOT skip the line, otherwise
        // `first_code_base` would read the indented body line and fail to shift.
        let inline_override = "@Override public void run() {\n    work();\n}";
        assert_eq!(
            reindent_to(inline_override, "    "),
            "    @Override public void run() {\n        work();\n    }"
        );
        let inline_field = "@NotNull String name;\n    int age;";
        assert_eq!(
            reindent_to(inline_field, "    "),
            "    @NotNull String name;\n        int age;"
        );
        let inline_call = "@SuppressWarnings(\"unchecked\") public void run() {\n    work();\n}";
        assert_eq!(
            reindent_to(inline_call, "    "),
            "    @SuppressWarnings(\"unchecked\") public void run() {\n        work();\n    }"
        );

        // Invalid `@` / `@123` and Ruby instance-variable expressions are code, not decorators.
        let bare_at = "@\n    x = 1";
        assert_eq!(reindent_to(bare_at, "    "), "    @\n        x = 1");
        let digit_at = "@123\n    x = 1";
        assert_eq!(reindent_to(digit_at, "    "), "    @123\n        x = 1");
        let ruby_ivar = "@count = 0\n  return @count";
        assert_eq!(
            reindent_to(ruby_ivar, "  "),
            "  @count = 0\n    return @count"
        );
        let ruby_index = "@items[0] = 1\n  return @items";
        assert_eq!(
            reindent_to(ruby_index, "  "),
            "  @items[0] = 1\n    return @items"
        );
    }

    #[test]
    fn reindent_to_skips_rust_attributes_single_and_multiline() {
        // Single-line col-0 `#[inline]` and `#![allow(unused)]` above indented `fn`.
        let single = "#[inline]\n    pub fn foo() {\n        work();\n    }";
        assert_eq!(reindent_to(single, "    "), single);
        let inner = "#![allow(unused)]\n    fn foo() {\n        work();\n    }";
        assert_eq!(reindent_to(inner, "    "), inner);

        // Multi-line `#[allow(\n    dead_code,\n)]` above indented `fn`.
        let multi = "#[allow(\n    dead_code,\n)]\n    fn foo() {\n        work();\n    }";
        assert_eq!(reindent_to(multi, "    "), multi);

        // Col-0 `#[test]` + col-0 `fn`: still shifts.
        let dedented = "#[test]\nfn foo() {\n    assert!(true);\n}";
        assert_eq!(
            reindent_to(dedented, "    "),
            "    #[test]\n    fn foo() {\n        assert!(true);\n    }"
        );
    }

    #[test]
    fn reindent_to_respects_strings_chars_and_lifetimes_inside_rust_attributes() {
        // `]` inside double-quoted string, escaped quote, raw string, and char literal must not
        // close the attribute prematurely.
        let str_bracket = "#[doc = \"a]b\"]\n    fn foo() {\n        work();\n    }";
        assert_eq!(reindent_to(str_bracket, "    "), str_bracket);

        let escaped_quote = "#[doc = \"a\\\"b]c\"]\n    fn foo() {\n        work();\n    }";
        assert_eq!(reindent_to(escaped_quote, "    "), escaped_quote);

        let raw_str = "#[doc = r#\"a]b\"#]\n    fn foo() {\n        work();\n    }";
        assert_eq!(reindent_to(raw_str, "    "), raw_str);

        let char_lit = "#[attr(']')]\n    fn foo() {\n        work();\n    }";
        assert_eq!(reindent_to(char_lit, "    "), char_lit);

        // Lifetime `'a` inside an attribute must NOT open a single-quoted string and swallow `]`.
        let lifetime = "#[attr('a)]\n    fn foo() {\n        work();\n    }";
        assert_eq!(reindent_to(lifetime, "    "), lifetime);

        // Inline `#[inline] pub fn foo() {}` at col 0 is code -> shifts to target.
        let inline_attr = "#[inline] pub fn foo() {\n    work();\n}";
        assert_eq!(
            reindent_to(inline_attr, "    "),
            "    #[inline] pub fn foo() {\n        work();\n    }"
        );

        // Trailing comment after `#[inline]` is still trivia, not code.
        let trailing_comment = "#[inline] // hot\n    pub fn foo() {\n        work();\n    }";
        assert_eq!(reindent_to(trailing_comment, "    "), trailing_comment);
    }

    #[test]
    fn reindent_to_skips_stacked_comments_attributes_and_decorators_in_any_order() {
        let rust_stack = "/// doc\n#[inline]\n#[allow(\n    dead_code,\n)]\n    fn run() {\n        work();\n    }";
        assert_eq!(reindent_to(rust_stack, "    "), rust_stack);

        let ts_stack =
            "// doc\n/** more */\n@Get()\n@UseGuards(Auth)\n  run() {\n    return 1;\n  }";
        assert_eq!(reindent_to(ts_stack, "  "), ts_stack);

        let java_stack =
            "/** doc */\n@Override\n@Deprecated\n    public void run() {\n        work();\n    }";
        assert_eq!(reindent_to(java_stack, "    "), java_stack);

        // Valid Python shape: col-0 `# comment` + col-0 decorators + col-0 `class` shifts together.
        let py_stack_dedented = "# comment\n@dataclass\n@final\nclass Box:\n    v: int";
        assert_eq!(
            reindent_to(py_stack_dedented, "    "),
            "    # comment\n    @dataclass\n    @final\n    class Box:\n        v: int"
        );
    }

    #[test]
    fn reindent_to_handles_escaped_rust_char_literals_and_block_comments_inside_delimiters() {
        // Each fixture puts a closing `']'` right after the escaped char literal (or embeds `\"`
        // inside `'\"'`), so deleting the matching branch in `rust_char_literal_len` mispairs
        // quotes, exposes `]` (or opens an unclosed `"`), and causes double-indentation.
        for attr in [
            "#[attr('\\u{41}',']')]",
            "#[attr('\\x41',']')]",
            "#[attr('\\'',']')]",
            "#[attr('\\\\',']')]",
            "#[attr('\\\"')]",
        ] {
            let block = format!("{attr}\n    fn run() {{\n        work();\n    }}");
            assert_eq!(reindent_to(&block, "    "), block, "attr {attr}");
        }

        // Block comments containing `]` or `)` inside delimiters (single- and multi-line).
        let rust_block_comment =
            "#[allow(/* ] */ dead_code)]\n    fn run() {\n        work();\n    }";
        assert_eq!(reindent_to(rust_block_comment, "    "), rust_block_comment);
        let rust_multiline_bc =
            "#[allow(\n    /*\n     ] not a close\n    */\n    dead_code,\n)]\n    fn run() {\n        work();\n    }";
        assert_eq!(reindent_to(rust_multiline_bc, "    "), rust_multiline_bc);

        let dec_block_comment =
            "@Component(/* ) */ { selector: 'app' })\n  export class App {\n    run() {}\n  }";
        assert_eq!(reindent_to(dec_block_comment, "  "), dec_block_comment);
        let dec_multiline_bc =
            "@Component(\n  /*\n   ) not a close\n  */\n  { selector: 'app' }\n)\n  export class App {\n    run() {}\n  }";
        assert_eq!(reindent_to(dec_multiline_bc, "  "), dec_multiline_bc);

        // Inline code after closed delimiter containing `/* ] */` / `/* ) */` still shifts.
        let inline_rust_bc = "#[allow(/* ] */ dead_code)] fn run() {\n    work();\n}";
        assert_eq!(
            reindent_to(inline_rust_bc, "    "),
            "    #[allow(/* ] */ dead_code)] fn run() {\n        work();\n    }"
        );
    }

    #[test]
    fn reindent_to_handles_triple_quoted_and_multiline_strings_inside_delimiters() {
        // Triple-quoted strings (`"""..."""` and `'''...'''`) containing `)` inside `@Dec(...)`.
        let triple_double = "@Doc(\"\"\"a)b\"\"\")\n    fun run() {\n        work()\n    }";
        assert_eq!(reindent_to(triple_double, "    "), triple_double);
        let triple_double_multi =
            "@Doc(\"\"\"\n    line )\n\"\"\")\n    fun run() {\n        work()\n    }";
        assert_eq!(
            reindent_to(triple_double_multi, "    "),
            triple_double_multi
        );
        let triple_single_multi =
            "@Dec('''\n  line )\n''')\n  export class App {\n    run() {}\n  }";
        assert_eq!(reindent_to(triple_single_multi, "  "), triple_single_multi);

        // Multi-line strings inside Rust attributes (raw-newline `"..."` and raw `r#"..."#`).
        let rust_multiline_str =
            "#[doc = \"line 1\n]\nline 3\"]\n    fn run() {\n        work();\n    }";
        assert_eq!(reindent_to(rust_multiline_str, "    "), rust_multiline_str);
        let rust_multiline_raw =
            "#[doc = r#\"line 1\n]\nline 3\"#]\n    fn run() {\n        work();\n    }";
        assert_eq!(reindent_to(rust_multiline_raw, "    "), rust_multiline_raw);

        // Multi-line JS/TS template literal and backslash-continued string inside `@Dec(...)`.
        let ts_multiline_tpl =
            "@Component({\n  template: `<div>\n  )\n</div>`,\n})\n  export class App {\n    run() {}\n  }";
        assert_eq!(reindent_to(ts_multiline_tpl, "  "), ts_multiline_tpl);
        let backslash_cont = "@Dec(\"a\\\n)b\")\n  export class App {\n    run() {}\n  }";
        assert_eq!(reindent_to(backslash_cont, "  "), backslash_cont);
    }

    #[test]
    fn reindent_to_guards_dot_hash_in_decorators_prev_ident_raw_strings_and_utf8() {
        // `.#field` inside a JS/TS decorator must NOT be read as a `#` comment that swallows `)`.
        let dot_hash = "@Dec(obj.#field)\n  run() {\n    return 1;\n  }";
        assert_eq!(reindent_to(dot_hash, "  "), dot_hash);

        // `prev_is_ident` guard: `foo_r"a\"b]"` is NOT a Rust raw string (`r` follows `_`), so
        // `\"` stays escaped and `]` stays inside the string rather than closing `#[...]` early.
        let ident_before_r = "#[attr(foo_r\"a\\\"b]\")]\n    fn run() {\n        work();\n    }";
        assert_eq!(reindent_to(ident_before_r, "    "), ident_before_r);

        // Contrast: genuine Rust raw strings where ordinary `"..."` scanning fails loudly:
        // - `r"a\"` ends with `\"`, which an ordinary string treats as escaped (unclosed to EOF).
        // - `r#"a"]b"#` holds `"]`, which an ordinary string closes at `"` so `]` ends `#[...]` early.
        let raw_trailing_backslash = "#[doc = r\"a\\\"]\n    fn run() {\n        work();\n    }";
        assert_eq!(
            reindent_to(raw_trailing_backslash, "    "),
            raw_trailing_backslash
        );
        let raw_embedded_quote_bracket =
            "#[doc = r#\"a\"]b\"#]\n    fn run() {\n        work();\n    }";
        assert_eq!(
            reindent_to(raw_embedded_quote_bracket, "    "),
            raw_embedded_quote_bracket
        );

        // Multi-byte UTF-8 text across comments, attributes, decorators, and declarations.
        let utf8_rust =
            "// résumé 日本語\n#[doc = \"héllo ] 世界\"]\n    fn café() {\n        let s = \"😀\";\n    }";
        assert_eq!(reindent_to(utf8_rust, "    "), utf8_rust);
        let utf8_dec = "@Décorateur(\"héllo ) 世界\")\n  fun naïve() {\n    val s = \"€\"\n  }";
        assert_eq!(reindent_to(utf8_dec, "  "), utf8_dec);
    }

    #[test]
    fn reindent_to_falls_back_to_first_non_blank_for_prefix_only_or_unclosed_blocks() {
        assert_eq!(
            reindent_to("#[inline]\n#[cold]", "    "),
            "    #[inline]\n    #[cold]"
        );
        assert_eq!(
            reindent_to("@Get()\n@UseGuards(Auth)", "  "),
            "  @Get()\n  @UseGuards(Auth)"
        );
        assert_eq!(reindent_to("# one\n# two", "    "), "    # one\n    # two");
        // Unclosed attribute / decorator reaching EOF falls back to `first_non_blank`.
        assert_eq!(
            reindent_to("#[allow(\n    dead_code,", "    "),
            "    #[allow(\n        dead_code,"
        );
        assert_eq!(
            reindent_to("@Component({\n  selector: 'app',", "  "),
            "  @Component({\n    selector: 'app',"
        );
    }

    #[test]
    fn indent_unit_conflict_parity_with_col0_decorators_and_attributes_on_tab_bodies() {
        // Col-0 multi-line decorator with space-indented args above a tab-indented declaration
        // already at `\t`: `first_code_base` returns `Some("\t")`, so `shift_source` is `None`
        // and no false unit conflict is reported.
        let ts_tab = "@Component({\n  selector: 'app',\n})\n\tclass App {\n\t\trun() {}\n\t}";
        assert_eq!(indent_unit_conflict(ts_tab, "\t"), None);
        assert_eq!(reindent_to(ts_tab, "\t"), ts_tab);

        // Same for a col-0 multi-line Rust attribute with space-indented args above a tab `fn`.
        let rust_tab = "#[allow(\n    dead_code,\n)]\n\tfn run() {\n\t\twork();\n\t}";
        assert_eq!(indent_unit_conflict(rust_tab, "\t"), None);
        assert_eq!(reindent_to(rust_tab, "\t"), rust_tab);

        // Opposite side: col-0 attribute + col-0 `fn` with space-indented body headed for `\t`
        // STILL reports the unit conflict so `checked_rebase` can convert it.
        let rust_dedented = "#[inline]\nfn run() {\n    work();\n}";
        assert_eq!(
            indent_unit_conflict(rust_dedented, "\t"),
            Some(UnitConflict {
                body: IndentUnit::Spaces,
                file: IndentUnit::Tabs,
            })
        );
    }

    // Every fixture below uses `\n`-escaped strings rather than multi-line literals.
    // That is deliberate: a multi-line literal here would be re-indented by the very
    // defect these tests pin, so writing one would corrupt the fixture on the way in.

    #[test]
    fn reindent_to_leaves_multi_line_literal_contents_alone() {
        // The reported bug. The code lines already sit at the target column, but the
        // literal's interior is at column 0 — measuring the base over every line
        // reported the whole block as dedented and shifted the string's value by 4.
        //
        // The fixture is a real multi-line literal held open by a raw newline, which is
        // both the natural way to write one and the form the first cut of this fix did
        // not cover. edit_code wrote it through its own reindent, so a regression in
        // either half would corrupt this fixture rather than fail loudly elsewhere.
        let body = "    fn t() {
        let content = \"\\
# Gotchas

## MCP Binary Symlink
\";
        assert!(content.starts_with('#'));
    }";
        assert_eq!(
            reindent_to(body, "    "),
            body,
            "a block whose code is already based at the target must come back byte-for-byte"
        );
    }

    #[test]
    fn reindent_to_shifts_code_and_leaves_the_literal_where_it_was() {
        // The case option 1 in the bug file would not have fixed: the code genuinely
        // does need shifting, and the literal must sit out the shift.
        let body = "fn t() {\n    let s = \"\\\nraw line\n\";\n}";
        let out = reindent_to(body, "    ");
        assert!(
            out.starts_with("    fn t() {\n        let s ="),
            "code lines shift: {out:?}"
        );
        assert!(
            out.contains("\nraw line\n"),
            "literal keeps its value: {out:?}"
        );
        assert!(
            !out.contains("    raw line"),
            "literal must not gain indentation: {out:?}"
        );
        assert!(
            out.contains("\n\";\n"),
            "the closing line is literal content too: {out:?}"
        );
    }
    #[test]
    fn an_indent_unit_conflict_names_both_units_in_each_direction() {
        // The bug's own shape: a tab-indented body onto a file that indents with four spaces. The
        // base changes unit, but the inner level keeps its tab, so one block carries both.
        assert_eq!(
            indent_unit_conflict("\tdef d(self):\n\t\treturn 40", "    "),
            Some(UnitConflict {
                body: IndentUnit::Tabs,
                file: IndentUnit::Spaces
            })
        );
        // The reverse direction, which the bug file named as untested.
        assert_eq!(
            indent_unit_conflict("    def d(self):\n        return 40", "\t"),
            Some(UnitConflict {
                body: IndentUnit::Spaces,
                file: IndentUnit::Tabs
            })
        );
        // A body dedented to column 0 has no base to swap, but its inner step is still in the
        // body's own unit, and the shift puts the file's base in front of it.
        assert_eq!(
            indent_unit_conflict("def d():\n    return 1", "\t"),
            Some(UnitConflict {
                body: IndentUnit::Spaces,
                file: IndentUnit::Tabs
            })
        );
    }

    #[test]
    fn no_indent_unit_conflict_when_the_shifted_block_is_one_unit() {
        // Same unit on both sides: the ordinary case, and the one a check that disliked any shift
        // would refuse.
        assert_eq!(indent_unit_conflict("def d():\n    return 1", "    "), None);
        assert_eq!(indent_unit_conflict("def d():\n\treturn 1", "\t"), None);
        // A body with NO inner indentation converts cleanly — `\t` becomes four spaces on every
        // line — so refusing it would block the one case where the unit change is harmless.
        assert_eq!(indent_unit_conflict("\tx = 1\n\ty = 2", "    "), None);
        // Nothing to put in front of the block: column 0 has no unit.
        assert_eq!(indent_unit_conflict("\tdef d():\n\t\treturn 1", ""), None);
        // A target that already mixes both units gives no unit to be inconsistent with.
        assert_eq!(
            indent_unit_conflict("def d():\n    return 1", "\t    "),
            None
        );
        // `reindent_to` returns a block already based at the target untouched (its first line is
        // there), so nothing is re-based and nothing is mixed by us.
        assert_eq!(
            indent_unit_conflict("    def d(self):\n\treturn 1", "    "),
            None
        );
        // The tab inside a multi-line string literal is the literal's value, and
        // `reindent_block` emits it verbatim, so it cannot be a unit conflict.
        assert_eq!(
            indent_unit_conflict("s = \"\"\"a\n\tb\n\"\"\"", "    "),
            None
        );
        // A whitespace-only line is emitted empty.
        assert_eq!(
            indent_unit_conflict("def d():\n\t\n    return 1", "    "),
            None
        );
        // A ragged line — one that does not start with the block's base — is rebuilt from its
        // trimmed text, so its own tabs are dropped rather than kept. The first line's two spaces
        // set the base (`min_by_key` keeps the first of two equal-length candidates).
        assert_eq!(indent_unit_conflict("  a\n\t\tb", "    "), None);
    }
    #[test]
    fn reindent_to_returns_a_block_whose_minimum_is_the_target_byte_for_byte() {
        // The first line is DEEPER than the target, so the first-line clause of the no-op guard does
        // not apply; only `agent_base == target_base` does. Shifting from a base to itself would
        // still empty the whitespace-only line, which is what tells the two paths apart.
        let body = "        a\n   \n    b";
        assert_eq!(reindent_to(body, "    "), body);
    }
    #[test]
    fn file_indent_reads_the_unit_the_file_shows() {
        let four = [
            "class A:",
            "    def a(self):",
            "        return 1",
            "",
            "    def b(self):",
            "        return 2",
        ];
        assert_eq!(file_indent(&four), Some(FileIndent::Spaces(4)));
        let two = ["a:", "  b:", "    c: 1", "  d: 2"];
        assert_eq!(file_indent(&two), Some(FileIndent::Spaces(2)));
        let tabs = ["class A:", "\tdef a(self):", "\t\treturn 1"];
        assert_eq!(file_indent(&tabs), Some(FileIndent::Tabs));
        // The description a message shows.
        assert_eq!(FileIndent::Spaces(4).describe(), "4 spaces");
        assert_eq!(FileIndent::Tabs.describe(), "tabs");
    }

    #[test]
    fn file_indent_declines_to_name_a_unit_the_file_does_not_settle() {
        // A line whose own indentation mixes both. The space lines beside it are what make this
        // discriminate: a mixed line that is merely skipped would leave a plain four-space file.
        assert_eq!(file_indent(&["a", "    b", "    c", "  \td"]), None);
        // A file that mixes the two units has no single answer.
        assert_eq!(file_indent(&["a:", "\tb", "    c"]), None);
        // A line whose own indentation mixes both.
        assert_eq!(file_indent(&["a:", "  \tb"]), None);
        // No indentation at all: nothing to read a unit from.
        assert_eq!(file_indent(&["a", "b", ""]), None);
        // Widths with no common step of at least 2 (an aligned continuation at 7 beside 4s).
        assert_eq!(file_indent(&["a", "    b", "    c", "       d"]), None);
        // A step shown by one line only is not evidence: one stray comment could have set it.
        assert_eq!(file_indent(&["a", "    b"]), None);
        // A step of one space is not a unit, however many lines show it.
        assert_eq!(file_indent(&["a", " b", " c"]), None);
    }

    #[test]
    fn file_indent_ignores_what_is_not_indentation() {
        // The tab inside the string literal is the literal's value. Read as indentation it would
        // make this a mixed file.
        let lines = [
            "def f():",
            "    s = \"\"\"",
            "\tinside",
            "    \"\"\"",
            "    return s",
            "    x = 1",
        ];
        assert_eq!(file_indent(&lines), Some(FileIndent::Spaces(4)));
        // A whitespace-only line is not a code line, whatever its whitespace.
        let blank = ["def f():", "\t", "    a = 1", "    b = 2"];
        assert_eq!(file_indent(&blank), Some(FileIndent::Spaces(4)));
    }

    #[test]
    fn convert_indent_unit_turns_tabs_into_the_files_spaces() {
        assert_eq!(
            convert_indent_unit("\tdef d(self):\n\t\treturn 40", FileIndent::Spaces(4)).as_deref(),
            Some("    def d(self):\n        return 40")
        );
        assert_eq!(
            convert_indent_unit("\ta:\n\t\tb", FileIndent::Spaces(2)).as_deref(),
            Some("  a:\n    b")
        );
        // Blank lines are left as they are.
        assert_eq!(
            convert_indent_unit("\ta\n\n\tb", FileIndent::Spaces(4)).as_deref(),
            Some("    a\n\n    b")
        );
        // A whitespace-only line is not a code line: its tab stays a tab, where converting it would
        // treat blank space as indentation.
        assert_eq!(
            convert_indent_unit("\ta\n\t\n\tb", FileIndent::Spaces(4)).as_deref(),
            Some("    a\n\t\n    b")
        );
    }

    #[test]
    fn convert_indent_unit_turns_spaces_into_tabs_by_the_bodys_own_step() {
        assert_eq!(
            convert_indent_unit("    def d(self):\n        return 40", FileIndent::Tabs).as_deref(),
            Some("\tdef d(self):\n\t\treturn 40")
        );
        // The step is the body's, not an assumed four.
        assert_eq!(
            convert_indent_unit("  a:\n    b", FileIndent::Tabs).as_deref(),
            Some("\ta:\n\t\tb")
        );
    }

    #[test]
    fn convert_indent_unit_declines_where_it_would_be_a_guess() {
        // A step of one space says nothing about what a level is.
        assert_eq!(convert_indent_unit("a\n b", FileIndent::Tabs), None);
        // Widths with no common step of 2 or more.
        assert_eq!(
            convert_indent_unit("    a\n       b", FileIndent::Tabs),
            None
        );
        // A line whose own indentation mixes both units, in either direction.
        assert_eq!(
            convert_indent_unit("\ta\n  \tb", FileIndent::Spaces(4)),
            None
        );
        assert_eq!(convert_indent_unit("    a\n  \tb", FileIndent::Tabs), None);
    }

    #[test]
    fn convert_indent_unit_leaves_string_literal_interiors_alone() {
        let body = "\tx = \"\"\"a\n\t\tb\n\t\"\"\"\n\ty = 1";
        let out = convert_indent_unit(body, FileIndent::Spaces(4)).expect("convertible");
        // The code lines are converted; the literal's interior lines keep their tabs, since that
        // whitespace is the literal's value.
        assert!(out.starts_with("    x = \"\"\"a\n"), "{out:?}");
        assert!(
            out.contains("\n\t\tb\n"),
            "interior must be untouched: {out:?}"
        );
        assert!(out.ends_with("\n    y = 1"), "{out:?}");
    }
    #[test]
    fn convert_indent_unit_leaves_a_body_already_in_the_files_unit_alone() {
        // Into tabs, a body that is already tabs has no space step to read, and must not be refused
        // for lacking one.
        assert_eq!(
            convert_indent_unit("\ta\n\t\tb", FileIndent::Tabs).as_deref(),
            Some("\ta\n\t\tb")
        );
        // Into spaces, a body that is already spaces is returned as it is.
        assert_eq!(
            convert_indent_unit("    a\n        b", FileIndent::Spaces(4)).as_deref(),
            Some("    a\n        b")
        );
    }

    #[test]
    fn literal_continuation_mask_covers_each_line_spanning_form() {
        // Python triple-quote.
        assert_eq!(
            literal_continuation_mask("s = \"\"\"\nbody\n\"\"\"\nx = 1"),
            vec![false, true, true, false]
        );
        // JS/TS template, Go raw string.
        assert_eq!(
            literal_continuation_mask("let t = `a\nb`;"),
            vec![false, true]
        );
        // Rust raw string, hashed.
        assert_eq!(
            literal_continuation_mask("let r = r#\"\nline\n\"#;"),
            vec![false, true, true]
        );
        // Backslash-continued literal: confirmed multi-line, so it runs to its
        // closing quote instead of resetting at the next end of line.
        assert_eq!(
            literal_continuation_mask("let s = \"\\\none\ntwo\n\";"),
            vec![false, true, true, true]
        );
    }

    #[test]
    fn literal_continuation_mask_covers_a_raw_newline_double_quoted_literal() {
        // Rust permits a raw newline inside `"…"`, with no trailing `\`, and that is how
        // a multi-line fixture is usually written — the commonest shape, and the one the
        // original bug report did not use. Treating an unclosed `"` at end of line as
        // prose would leave exactly this form unprotected.
        assert_eq!(
            literal_continuation_mask("let c = \"\n# Gotchas\n\n## Section\n\";"),
            vec![false, true, true, true, true]
        );
        // The opener line is never masked (its indent is real code) and the closing line
        // always is (the bytes before its quote are still string content).
        let block = "    let c = \"\n# Gotchas\n\";";
        assert_eq!(
            reindent_to(block, "        "),
            "        let c = \"\n# Gotchas\n\";"
        );
    }

    #[test]
    fn literal_continuation_mask_does_not_latch_on_prose_quotes() {
        // A lone lifetime tick leaves the scanner mid-quote at end of line. Latching
        // there would mask the rest of the block and suppress every shift after it.
        assert_eq!(
            literal_continuation_mask("fn f<'a>(x: u8) {\n    body()\n}"),
            vec![false, false, false]
        );
        // A line comment cannot open a literal — otherwise the odd backtick count in
        // a markdown-flavoured doc comment would mask everything below it.
        assert_eq!(
            literal_continuation_mask("// see `a` and `b\n    body()"),
            vec![false, false]
        );
    }

    #[test]
    fn blank_non_code_keeps_code_and_blanks_comments_and_literals() {
        use super::blank_non_code;

        // Expectations are built from `MASK_FILL` rather than written as literals. Two
        // reasons, and the second is new: hand-counted padding is a fixture detail that
        // goes wrong silently and reads as a bug here, AND a literal would re-pin the
        // filler byte, which is `MASK_FILL`'s to choose and not this test's to assert.
        // What this test is about is WHICH SPANS are blanked, never what they become.
        let fill = |n: usize| super::MASK_FILL.to_string().repeat(n);

        // Byte length per line is the contract callers index against, so assert it
        // directly rather than trusting the shapes below to imply it.
        let line = "    1 // mentions a fn";
        let masked = blank_non_code(line, &["//"]);
        assert_eq!(masked.len(), line.len(), "mask must preserve byte length");
        assert_eq!(masked, format!("    1 {}", fill("// mentions a fn".len())));

        // The literal's delimiters go too — otherwise `"fn ` still reads as a word start.
        assert_eq!(
            blank_non_code(r#"assert!(s.contains("fn "));"#, &["//"]),
            format!("assert!(s.contains({}));", fill(r#""fn ""#.len()))
        );

        // Code survives verbatim, including a keyword that really is one.
        assert_eq!(
            blank_non_code("pub fn real() {", &["//"]),
            "pub fn real() {"
        );

        // The token set is a parameter: `#` is a comment in Python and an attribute in
        // Rust, and passing the wrong set silently blanks real code.
        let py = "x = 1  # class later";
        assert_eq!(
            blank_non_code(py, &["#"]),
            format!("x = 1  {}", fill("# class later".len())),
            "`#` opens a comment in python"
        );
        assert_eq!(
            blank_non_code(py, &["//"]),
            py,
            "`#` is NOT a comment when the token set says `//` — nothing is blanked"
        );
    }

    /// The mask must never MANUFACTURE the evidence its caller reports.
    ///
    /// Blanked bytes used to be spaces, and every `find_def_keyword` needle carries a
    /// TRAILING SPACE to supply its right word boundary — so mask spaces and source
    /// spaces were the same byte. A possessive read as a string opener (`class's`
    /// blanks to `class` + filler) therefore satisfied `"class "`, a sequence appearing
    /// nowhere in the input, and the caller could search for what the refusal named and
    /// not find it. `4d2e4052e1272a69`.
    ///
    /// The apostrophe reading itself is deliberate and stays: it is what stops a char
    /// literal containing a quote (`let q = '"';`) latching the scanner across the rest
    /// of a block for `edit_code`'s reindent path, which reads the STATE this function
    /// also produces. The filler is the half that only the mask consumer sees.
    ///
    /// Mutation that must kill this: make the non-code branch of `push` emit `' '` again.
    #[test]
    fn blank_non_code_cannot_manufacture_a_word_boundary() {
        use super::blank_non_code;

        let prose = "each class's field is the authoritative copy";
        let masked = blank_non_code(prose, &["#"]);
        assert_eq!(
            masked.len(),
            prose.len(),
            "the byte-length contract still holds"
        );
        assert!(
            !masked.contains("class "),
            "no needle may be satisfied by filler the source did not supply: {masked:?}"
        );
        // The opposite direction, and the reason this is a pair: a filler change that
        // also stopped blanking would satisfy the assertion above and fail this one.
        assert!(
            !masked.contains("field"),
            "everything after the apostrophe is still blanked: {masked:?}"
        );
    }

    /// Lines are scanned independently, and this is the test that would red if someone
    /// "optimised" `blank_non_code` by threading scanner state across them — which reads
    /// like a correctness improvement and is the one change that breaks its caller.
    ///
    /// The two lines are NON-ADJACENT in the file they came from: `find_def_keyword`
    /// receives the lines an edit changed, joined. Carried state would treat the first
    /// quote as opening a literal that the second closes, blanking `fn genuine` in
    /// between — a definition silently admitted.
    #[test]
    fn blank_non_code_does_not_carry_literal_state_between_lines() {
        use super::blank_non_code;

        let changed_lines = "let a = \"open;\nfn genuine() {}\nlet b = \"close;";
        let masked = blank_non_code(changed_lines, &["//"]);
        assert!(
            masked.contains("fn genuine"),
            "a code line between two unrelated quotes must survive: {masked:?}"
        );
    }

    #[test]
    fn literal_continuation_mask_honours_escapes_inside_a_continued_literal() {
        // Without escape handling the `\"` would read as the closing quote, the mask
        // would end early, and the literal's own closing line would get shifted.
        assert_eq!(
            literal_continuation_mask("let s = \"\\\nhe said \\\"hi\\\" today\n\";"),
            vec![false, true, true]
        );
        // A raw string is the opposite: `\` is data there, so it must not hide `\"#`.
        assert_eq!(
            literal_continuation_mask("let r = r#\"\nc:\\path\n\"#;"),
            vec![false, true, true]
        );
    }

    #[test]
    fn reindent_block_emits_literal_continuations_verbatim() {
        // edit_file's whitespace-normalized-match repair calls this directly with its
        // own bases. Its post-edit syntax check cannot catch a mutated literal, since
        // the shifted result still parses.
        //
        // Both fixtures below are real multi-line literals rather than `\n`-escapes,
        // and that is the point: edit_code wrote them through the very reindent this
        // module fixes. If it still shifted literal interiors, `col 0` would have
        // arrived indented and this assertion would fail rather than pass quietly.
        let block = "    let s = \"\\
col 0
\";";
        assert_eq!(
            reindent_block(block, "    ", "        "),
            "        let s = \"\\
col 0
\";"
        );
    }

    #[test]
    fn truncate_exact_length_unchanged() {
        assert_eq!(truncate("hello", 5), "hello");
    }

    #[test]
    fn truncate_long_appends_ellipsis() {
        assert_eq!(truncate("hello world", 5), "hello…");
    }

    #[test]
    fn truncate_unicode_counts_chars_not_bytes() {
        // "é" is 2 bytes but 1 char
        assert_eq!(truncate("héllo", 3), "hél…");
    }

    #[test]
    fn count_lines_empty() {
        assert_eq!(count_lines(""), 0);
    }

    #[test]
    fn count_lines_single() {
        assert_eq!(count_lines("hello"), 1);
    }

    #[test]
    fn count_lines_multi() {
        assert_eq!(count_lines("a\nb\nc"), 3);
    }

    #[test]
    fn extract_lines_full_range() {
        assert_eq!(extract_lines("a\nb\nc", 1, 3), "a\nb\nc");
    }

    #[test]
    fn extract_lines_middle() {
        assert_eq!(extract_lines("a\nb\nc\nd\ne", 2, 4), "b\nc\nd");
    }

    #[test]
    fn extract_lines_single() {
        assert_eq!(extract_lines("a\nb\nc", 2, 2), "b");
    }

    #[test]
    fn extract_lines_out_of_bounds_returns_empty() {
        assert_eq!(extract_lines("a\nb", 10, 20), "");
    }

    #[test]
    fn extract_lines_first_line() {
        assert_eq!(extract_lines("first\nsecond\nthird", 1, 1), "first");
    }

    #[test]
    fn extract_lines_to_budget_fits_all() {
        let text = "short\nlines\nhere\n";
        let (content, lines_shown, complete) = extract_lines_to_budget(text, 1, 100, 10_000);
        assert_eq!(lines_shown, 3);
        assert!(complete);
        assert_eq!(content, "short\nlines\nhere");
    }

    #[test]
    fn extract_lines_to_budget_truncates_at_budget() {
        // Each line is 10 bytes ("line NNNN\n"). Budget of 25 bytes fits 2 full lines.
        let text: String = (1..=10).map(|i| format!("line {:04}\n", i)).collect();
        let (content, lines_shown, complete) = extract_lines_to_budget(&text, 1, 100, 25);
        assert_eq!(lines_shown, 2);
        assert!(!complete);
        assert_eq!(content, "line 0001\nline 0002");
    }

    #[test]
    fn extract_lines_to_budget_respects_start_line() {
        let text = "aaa\nbbb\nccc\nddd\neee\n";
        let (content, lines_shown, complete) = extract_lines_to_budget(text, 3, 100, 10_000);
        assert_eq!(lines_shown, 3); // lines 3, 4, 5
        assert!(complete);
        assert_eq!(content, "ccc\nddd\neee");
    }

    #[test]
    fn extract_lines_to_budget_respects_end_line() {
        let text = "aaa\nbbb\nccc\nddd\neee\n";
        let (content, lines_shown, complete) = extract_lines_to_budget(text, 2, 4, 10_000);
        assert_eq!(lines_shown, 3); // lines 2, 3, 4
        assert!(complete); // all requested lines fit
        assert_eq!(content, "bbb\nccc\nddd");
    }

    #[test]
    fn extract_lines_to_budget_budget_hit_before_end_line() {
        // Request lines 1-100 but budget only fits ~2 lines
        let text: String = (1..=100).map(|i| format!("line {:04}\n", i)).collect();
        let (content, lines_shown, complete) = extract_lines_to_budget(&text, 1, 100, 25);
        assert_eq!(lines_shown, 2);
        assert!(!complete);
        assert_eq!(content, "line 0001\nline 0002");
    }

    #[test]
    fn extract_lines_to_budget_zero_budget_returns_nothing() {
        let text = "aaa\nbbb\n";
        let (content, lines_shown, complete) = extract_lines_to_budget(text, 1, 100, 0);
        assert_eq!(lines_shown, 0);
        assert!(!complete);
        assert_eq!(content, "");
    }

    #[test]
    fn extract_lines_to_budget_single_line_exceeds_budget() {
        // A single very long line — must still return at least 1 line if budget > 0
        // to avoid infinite loops (agent would retry same range forever).
        let text = "a".repeat(1000);
        let (content, lines_shown, complete) = extract_lines_to_budget(&text, 1, 1, 50);
        assert_eq!(lines_shown, 1);
        // complete = true because we reached end_line, even though it exceeded budget
        assert!(complete);
        assert_eq!(content.len(), 1000);
    }

    #[test]
    fn extract_lines_to_budget_empty_text() {
        let (content, lines_shown, complete) = extract_lines_to_budget("", 1, 100, 10_000);
        assert_eq!(lines_shown, 0);
        assert!(complete); // no lines to show, so "all" lines were shown
        assert_eq!(content, "");
    }

    #[test]
    fn extract_lines_to_budget_start_beyond_total() {
        let text = "aaa\nbbb\nccc\n";
        let (content, lines_shown, complete) = extract_lines_to_budget(text, 500, 600, 10_000);
        assert_eq!(lines_shown, 0);
        assert!(complete); // no lines in range, nothing to show
        assert_eq!(content, "");
    }

    // ── extract_lines_to_json_budget ────────────────────────────────────────
    //
    // Added 2026-08-29. Until then this function had FOUR production callers
    // and ZERO direct tests, while its unused sibling above had zero callers
    // and nine tests — the coverage was attached to the wrapper that was
    // retired, not the one that shipped. Everything below tests the live path.

    /// The reason this function exists, stated as a difference the code must
    /// exhibit. If someone ever "simplifies" it to delegate to the raw cost
    /// closure, these two counts become equal and this test dies.
    #[test]
    fn json_budget_charges_escaping_so_it_fits_fewer_lines_than_the_raw_budget() {
        // 20 quotes per line: 20 raw bytes, 40 escaped (each `"` -> `\"`).
        let text: String = std::iter::repeat_n("\"".repeat(20), 20)
            .collect::<Vec<_>>()
            .join("\n");

        let (_, raw_lines, _) = extract_lines_to_budget(&text, 1, 100, 100);
        let (_, json_lines, _) = extract_lines_to_json_budget(&text, 1, 100, 100);

        // raw: 20+1 = 21/line -> 4 lines (84), a 5th would reach 105.
        assert_eq!(raw_lines, 4, "raw cost model charges 21 per line");
        // json: 40+2 = 42/line -> 2 lines (84), a 3rd would reach 126.
        assert_eq!(json_lines, 2, "escaped cost model charges 42 per line");
        assert!(
            json_lines < raw_lines,
            "the whole point of the JSON variant is that it fits FEWER lines \
             into the same budget; equal counts mean the escaping charge was lost"
        );
    }

    /// The contract in the units that actually bind: a chunk is measured after
    /// JSON escaping, because that is the form the response is serialized in.
    ///
    /// The raw variant is exercised on the same input as a control — it
    /// overshoots, which is the miniature of the measured 10169-vs-10000
    /// overshoot that caused
    /// `docs/issues/archive/2026-08-25-run-command-nested-buffer-recursion.md`.
    /// Without the control this test would pass against any budget large
    /// enough, and prove nothing about the cost model.
    #[test]
    fn json_budget_chunk_still_fits_the_budget_after_serialization() {
        // cap-class: NOT_A_CAP — a unit test's own budget argument; it bounds no shipped path
        const BUDGET: usize = 200;
        let text: String = std::iter::repeat_n("ab", 100)
            .collect::<Vec<_>>()
            .join("\n");

        // `to_string` wraps the value in quotes; the payload is what is budgeted.
        let escaped_len = |s: &str| serde_json::to_string(s).unwrap().len() - 2;

        let (json_chunk, _, _) = extract_lines_to_json_budget(&text, 1, 200, BUDGET);
        assert!(
            escaped_len(&json_chunk) <= BUDGET,
            "escaped chunk must fit the budget it was measured against; got {} vs {BUDGET}",
            escaped_len(&json_chunk)
        );

        let (raw_chunk, _, _) = extract_lines_to_budget(&text, 1, 200, BUDGET);
        assert!(
            escaped_len(&raw_chunk) > BUDGET,
            "control: the raw-byte variant must OVERSHOOT once escaped, or this \
             fixture cannot tell the two cost models apart; got {} vs {BUDGET}",
            escaped_len(&raw_chunk)
        );
    }

    /// The safety valve, exercised through the wrapper production actually
    /// calls. It was previously pinned only via the retired sibling, so the
    /// live path's guarantee rested on a test of a function nothing calls.
    ///
    /// `read_file`'s `clamp_over_budget_line` depends on this behaviour: it
    /// exists precisely to catch the oversized line the valve emits here.
    #[test]
    fn json_budget_safety_valve_yields_one_line_even_when_it_busts_the_budget() {
        let text = "x".repeat(1000);
        let (content, lines_shown, complete) = extract_lines_to_json_budget(&text, 1, 1, 50);
        assert_eq!(lines_shown, 1, "the valve must always make progress");
        assert!(
            complete,
            "reaching end_line is 'complete' even when oversized"
        );
        assert_eq!(
            content.len(),
            1000,
            "the line is emitted WHOLE — callers that inline it must clamp it \
             themselves (see read_file::clamp_over_budget_line)"
        );
    }
}
