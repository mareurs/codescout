//! The detector: is a grep pattern concept-shaped (a keyword list about an idea)
//! rather than a literal text fragment, regex or identifier?

use serde::Serialize;

/// Bumped whenever a rule, a weight, `THRESHOLD` or `FLOOR_SCORE` changes, so
/// recorded verdicts stay comparable.
pub const DETECTOR_VERSION: u32 = 3;
/// Set at the calibration gate on 2026-12-07 from the replay simulation; see the
/// probe entry `2026-12-07-would-attaching-a-semantic-search-to-a-concept-shaped-grep`
/// in the quality/probes box. A plain phrase (0.5) stays below it; an alternation
/// (0.6) or a phrase with another signal fires.
// cap-class: NOT_A_CAP — a score threshold deciding whether an attachment is made at all; nothing is read, shown or returned in part because of it
pub const THRESHOLD: f32 = 0.6;
/// Stays 0.0: the default hybrid search stack returns no hit scores, so a floor
/// cannot be calibrated (same probe entry, 2026-12-07). The code path stays.
pub const FLOOR_SCORE: f32 = 0.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Source {
    McpGrep,
    RunCommand,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case", tag = "kind", content = "path")]
pub enum Scope {
    Project,
    /// A directory (or a path that does not exist on disk).
    Path(String),
    /// An existing single file: a search scoped to it can only return the file
    /// the agent already greps, so the detector vetoes it.
    File(String),
    Glob,
    Buffer,
    Outside,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct GrepHits {
    pub lines: usize,
    pub files: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct GrepEvent {
    pub source: Source,
    pub pattern: String,
    pub ignore_case: bool,
    pub fixed_string: bool,
    /// A `|` in `pattern` separates alternatives: a regex dialect where it does (the MCP
    /// `grep`, `rg`, `grep -E`/`-P`) or several `-e` patterns we joined. False for `grep -F`
    /// and BRE `grep`, where a bare `|` is a literal character.
    pub pipe_alternates: bool,
    pub scope: Scope,
    pub hits: Option<GrepHits>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Verdict {
    pub score: f32,
    pub vetoed: bool,
    pub signals: Vec<&'static str>,
    pub query: Option<String>,
    pub reason: &'static str,
}

impl Verdict {
    pub fn fires(&self, threshold: f32) -> bool {
        !self.vetoed && self.score >= threshold
    }

    fn veto(reason: &'static str) -> Self {
        Verdict {
            score: 0.0,
            vetoed: true,
            signals: Vec::new(),
            query: None,
            reason,
        }
    }
}

const REGEX_CHARS: &[char] = &[
    '\\', '^', '$', '.', '*', '+', '?', '(', ')', '[', ']', '{', '}',
];
const CODE_TOKENS: &[&str] = &["::", "->", "=>", "__", "#[", "&&"];
/// Copied from `cs_heuristics.py::_DEFINITION_FIRST_WORDS`.
const DEFINITION_FIRST_WORDS: &[&str] = &[
    "function",
    "class",
    "fn",
    "def",
    "export",
    "const",
    "let",
    "var",
    "interface",
    "struct",
    "enum",
    "type",
    "impl",
    "import",
    "pub",
    "async",
];
const QUESTION_WORDS: &[&str] = &["how", "where", "what", "why", "which", "when", "who"];

/// Copied from `cs_heuristics.py::_FUNCTION_WORDS` (claude-plugins/buddy/scripts).
const FUNCTION_WORDS: &[&str] = &[
    "a", "an", "the", "is", "are", "was", "were", "be", "been", "am", "do", "does", "did", "has",
    "have", "had", "not", "no", "only", "as", "at", "by", "for", "from", "in", "into", "of", "on",
    "onto", "to", "with", "about", "against", "another", "that", "this", "these", "those", "it",
    "its", "while", "when", "if", "or", "and", "but", "than", "then", "so", "also", "which", "who",
    "whom", "whose", "can", "could", "will", "would", "shall", "should", "may", "might", "must",
    "there",
];

fn words(pattern: &str) -> Vec<&str> {
    pattern
        .split(|c: char| c == '|' || c.is_whitespace())
        .filter(|w| !w.is_empty())
        .collect()
}

/// The pattern's words joined by one space, in pattern order, case kept.
/// `None` when the pattern has fewer than two words.
pub fn query_words(pattern: &str) -> Option<String> {
    let w = words(pattern);
    (w.len() >= 2).then(|| w.join(" "))
}

fn has_inner_capital(word: &str) -> bool {
    word.as_bytes()
        .windows(2)
        .any(|p| p[0].is_ascii_lowercase() && p[1].is_ascii_uppercase())
}

pub fn detect(event: &GrepEvent) -> Verdict {
    match event.scope {
        Scope::Buffer => return Verdict::veto("scope_buffer"),
        Scope::Glob => return Verdict::veto("scope_glob"),
        Scope::Outside => return Verdict::veto("scope_outside"),
        Scope::File(_) => return Verdict::veto("scope_file"),
        Scope::Project | Scope::Path(_) => {}
    }
    let pattern = event.pattern.as_str();
    // Regex and code-token checks precede the word count: `fn\s+main` is one
    // whitespace-free "word" but its reason is the regex, not a lone word.
    if pattern.contains(REGEX_CHARS) {
        return Verdict::veto("regex_syntax");
    }
    if CODE_TOKENS.iter().any(|t| pattern.contains(t)) {
        return Verdict::veto("code_token");
    }
    // A literal pipe is text to find, not a keyword list.
    if !event.pipe_alternates && pattern.contains('|') {
        return Verdict::veto("literal_pipe");
    }
    let ws = words(pattern);
    if ws.len() < 2 {
        return Verdict::veto("one_word");
    }
    let alternation = pattern.contains('|');
    if DEFINITION_FIRST_WORDS.contains(&ws[0].to_ascii_lowercase().as_str()) {
        return Verdict::veto("definition_keyword");
    }
    if ws.iter().any(|w| w.chars().count() < 2) {
        return Verdict::veto("short_word");
    }
    if ws.iter().any(|w| {
        has_inner_capital(w) || w.contains('_') || !w.bytes().all(|b| b.is_ascii_alphabetic())
    }) {
        return Verdict::veto("identifier");
    }
    if ws.iter().all(|w| w.bytes().all(|b| b.is_ascii_uppercase())) {
        return Verdict::veto("all_caps");
    }
    if !alternation {
        let first_word = ws[0];
        if first_word.starts_with(|c: char| c.is_ascii_uppercase()) {
            return Verdict::veto("literal_message");
        }
        let first = first_word.to_ascii_lowercase();
        let question = QUESTION_WORDS.contains(&first.as_str());
        if !question
            && ws
                .iter()
                .any(|w| FUNCTION_WORDS.contains(&w.to_ascii_lowercase().as_str()))
        {
            return Verdict::veto("prose");
        }
    }

    let mut score = 0.0f32;
    let mut signals = Vec::new();
    if alternation {
        score += 0.6;
        signals.push("alternation");
    } else {
        score += 0.5;
        signals.push("phrase");
    }
    if event.ignore_case {
        score += 0.2;
        signals.push("ignore_case_words");
    }
    if let Some(h) = &event.hits {
        if h.lines == 0 {
            score += 0.2;
            signals.push("zero_hits");
        } else if h.lines > 200 {
            score += 0.1;
            signals.push("many_hits");
        }
    }
    Verdict {
        score: score.min(1.0),
        vetoed: false,
        signals,
        query: query_words(pattern),
        reason: "scored",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ev(pattern: &str) -> GrepEvent {
        GrepEvent {
            source: Source::McpGrep,
            pattern: pattern.to_string(),
            ignore_case: false,
            fixed_string: false,
            pipe_alternates: true,
            scope: Scope::Project,
            hits: None,
        }
    }

    #[test]
    fn an_alternation_of_plain_words_fires() {
        let v = detect(&ev("route|forward|resume"));
        assert!(v.fires(THRESHOLD));
        assert!(v.signals.contains(&"alternation"));
        assert_eq!(v.query, Some("route forward resume".to_string()));
    }

    #[test]
    fn a_lowercase_phrase_fires() {
        let mut e = ev("retry backoff logic");
        e.ignore_case = true;
        let v = detect(&e);
        assert!(v.fires(THRESHOLD));
        assert!(v.signals.contains(&"phrase"));
    }

    #[test]
    fn a_file_scope_never_fires() {
        let mut e = ev("route|forward");
        e.scope = Scope::File("src/main.rs".to_string());
        let v = detect(&e);
        assert!(v.vetoed);
        assert_eq!(v.reason, "scope_file");
        assert!(!v.fires(THRESHOLD));
    }

    #[test]
    fn the_threshold_is_0_6_so_a_plain_phrase_does_not_fire() {
        assert_eq!(THRESHOLD, 0.6f32);
        let phrase = detect(&ev("retry backoff logic"));
        assert_eq!(phrase.score, 0.5f32);
        assert!(!phrase.fires(THRESHOLD));
        let alt = detect(&ev("route|forward"));
        // The alternation score is the literal 0.6f32: equality with the
        // threshold must fire, with no float drift.
        assert_eq!(alt.score, THRESHOLD);
        assert!(alt.fires(THRESHOLD));
    }

    #[test]
    fn create_table_does_not_fire() {
        let v = detect(&ev("CREATE TABLE"));
        assert!(v.vetoed);
        assert_eq!(v.reason, "all_caps");
    }

    #[test]
    fn an_identifier_does_not_fire() {
        assert_eq!(detect(&ev("parseConfig|load_config")).reason, "identifier");
    }

    #[test]
    fn a_regex_does_not_fire() {
        assert_eq!(detect(&ev(r"fn\s+main")).reason, "regex_syntax");
    }

    #[test]
    fn quoted_prose_does_not_fire() {
        assert_eq!(detect(&ev("index is not ready")).reason, "prose");
    }

    #[test]
    fn a_question_phrase_is_not_prose() {
        assert!(!detect(&ev("where is the retry")).vetoed);
    }

    #[test]
    fn one_word_does_not_fire() {
        assert_eq!(detect(&ev("retry")).reason, "one_word");
    }

    #[test]
    fn a_buffer_scope_never_fires() {
        let mut e = ev("route|forward");
        e.scope = Scope::Buffer;
        assert_eq!(detect(&e).reason, "scope_buffer");
    }

    fn reason(pattern: &str) -> &'static str {
        detect(&ev(pattern)).reason
    }

    #[test]
    fn a_definition_keyword_opener_does_not_fire() {
        assert_eq!(reason("fn main"), "definition_keyword");
        assert_eq!(reason("struct Config"), "definition_keyword");
        assert_eq!(reason("class|function"), "definition_keyword");
    }

    #[test]
    fn a_capitalised_message_does_not_fire() {
        assert_eq!(reason("Permission denied"), "literal_message");
        assert_eq!(reason("Internal Server Error"), "literal_message");
        assert_eq!(reason("Connection refused"), "literal_message");
    }

    #[test]
    fn a_capitalised_alternation_is_not_a_message() {
        assert!(detect(&ev("Route|forward")).fires(THRESHOLD));
    }

    #[test]
    fn todo_is_one_word() {
        assert_eq!(reason("TODO"), "one_word");
    }

    #[test]
    fn a_one_letter_word_does_not_fire() {
        assert_eq!(reason("a|b"), "short_word");
        assert_eq!(reason("I|O"), "short_word");
    }

    #[test]
    fn a_code_token_does_not_fire() {
        assert_eq!(reason("foo::bar baz"), "code_token");
        assert_eq!(reason("a => b"), "code_token");
    }

    #[test]
    fn a_glob_and_an_outside_scope_never_fire() {
        let mut e = ev("route|forward");
        e.scope = Scope::Glob;
        assert_eq!(detect(&e).reason, "scope_glob");
        e.scope = Scope::Outside;
        assert_eq!(detect(&e).reason, "scope_outside");
    }

    #[test]
    fn a_path_scope_can_fire() {
        let mut e = ev("route|forward");
        e.scope = Scope::Path("src/".to_string());
        assert!(detect(&e).fires(THRESHOLD));
    }

    #[test]
    fn ignore_case_adds_to_a_phrase() {
        let base = detect(&ev("retry backoff")).score;
        let mut e = ev("retry backoff");
        e.ignore_case = true;
        let v = detect(&e);
        assert!(v.signals.contains(&"ignore_case_words"));
        assert!((v.score - base - 0.2).abs() < 1e-6);
    }

    #[test]
    fn many_hits_add_a_tenth() {
        let base = detect(&ev("route|forward")).score;
        let mut e = ev("route|forward");
        e.hits = Some(GrepHits {
            lines: 201,
            ..Default::default()
        });
        let v = detect(&e);
        assert!(v.signals.contains(&"many_hits"));
        assert!((v.score - base - 0.1).abs() < 1e-6);
        e.hits = Some(GrepHits {
            lines: 200,
            ..Default::default()
        });
        assert!(!detect(&e).signals.contains(&"many_hits"));
    }

    #[test]
    fn the_score_never_exceeds_one() {
        let mut e = ev("route|forward");
        e.ignore_case = true;
        e.hits = Some(GrepHits {
            lines: 0,
            ..Default::default()
        });
        let v = detect(&e);
        assert!(v.score <= 1.0);
        assert!((v.score - 1.0).abs() < 1e-6);
    }

    #[test]
    fn zero_hits_raise_the_score() {
        let base = detect(&ev("route|forward")).score;
        let mut e = ev("route|forward");
        e.hits = Some(GrepHits {
            lines: 0,
            ..Default::default()
        });
        let raised = detect(&e).score;
        assert!((raised - base - 0.2).abs() < 1e-6, "{raised} vs {base}");
    }
}
