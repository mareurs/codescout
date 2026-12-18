//! The `--text` grammar and the control-escape guard, as pure functions.
//!
//! `--text <field> <source>` fills one string field of a JSON input from stdin
//! or a file, so the text never passes through JSON escaping. The guard refuses
//! a JSON input whose strings hold a control character decoded from an escape
//! (`\t`, `\r`, `\b`, `\f`, `\u00XX`): the usual cause is a `\` sequence such as
//! `C:\temp` written by hand. The shared case table
//! `tests/data/text_fields_cases.json` holds the exact behaviour; the Python box
//! verbs are tested against the same table.

use serde_json::Value;
use std::io::Read;

/// One `--text <field> <source>` occurrence.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct TextArg {
    /// A bare top-level key or a JSON Pointer.
    pub(crate) field: String,
    /// `-` (stdin) or a file path; with `inline`, the text itself.
    pub(crate) source: String,
    /// `source` is the text itself, not a place to read it from.
    pub(crate) inline: bool,
}

/// The first control character the guard found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ControlHit {
    /// JSON Pointer of the string (or key) that holds it; control characters
    /// of a key are written as their JSON escape so the pointer stays one line.
    pub(crate) pointer: String,
    /// JSON-style escape name of the character: `\t`, `\b`, `\f`, `\r`, `\u00xx`.
    pub(crate) escape: String,
    /// About 40 characters around it, the character written as its escape.
    pub(crate) context: String,
}

/// Characters of context kept on each side of a hit.
const CONTEXT_RADIUS: usize = 20;
/// Keys listed when a refusal says what an object holds.
const KEYS_SHOWN: usize = 10;

/// Refuse a second reader of stdin, by name, before anything is read.
pub(crate) fn check_stdin_use(input_is_stdin: bool, texts: &[TextArg]) -> Result<(), String> {
    let stdin_texts: Vec<&TextArg> = texts
        .iter()
        .filter(|t| !t.inline && t.source == "-")
        .collect();
    if input_is_stdin {
        if let Some(text) = stdin_texts.first() {
            return Err(format!(
                "`--text {} -` and the JSON input `-` both read stdin, and stdin is read once. \
                 Give one of them as a file.",
                text.field
            ));
        }
    }
    if let [first, second, ..] = stdin_texts.as_slice() {
        return Err(format!(
            "`--text {} -` and `--text {} -` both read stdin, and stdin is read once. \
             Give one of them as a file.",
            first.field, second.field
        ));
    }
    Ok(())
}

/// Read a `--text` source whole: `-` reads `stdin`, anything else is a file
/// path. The bytes must be UTF-8; the text is returned exactly, trailing
/// newline included.
pub(crate) fn read_source(source: &str, stdin: &mut dyn Read) -> Result<String, String> {
    let (label, bytes) = if source == "-" {
        let mut buf = Vec::new();
        stdin
            .read_to_end(&mut buf)
            .map_err(|e| format!("cannot read stdin for `--text`: {e}"))?;
        ("stdin (`-`)".to_string(), buf)
    } else {
        let bytes = std::fs::read(source)
            .map_err(|e| format!("cannot read the `--text` source `{source}`: {e}"))?;
        (format!("`{source}`"), bytes)
    };
    String::from_utf8(bytes).map_err(|e| {
        format!(
            "{label} is not valid UTF-8 (first invalid byte at offset {}); `--text` takes UTF-8 text",
            e.utf8_error().valid_up_to()
        )
    })
}

/// The text of `arg`: the text itself when it is `inline`, else what [`read_source`] reads.
pub(crate) fn read_text(arg: &TextArg, stdin: &mut dyn Read) -> Result<String, String> {
    if arg.inline {
        Ok(arg.source.clone())
    } else {
        read_source(&arg.source, stdin)
    }
}

/// The normalized JSON Pointer a `--text` field names (`body` and `/body` both give `/body`),
/// or the refusal for a field that is not one. It reads no input, so a caller can compare the
/// fields of two `--text` occurrences before it reads any source.
pub(crate) fn field_pointer(field: &str) -> Result<String, String> {
    parse_field(field).map(|segments| pointer_of(&segments))
}

/// Put `text` at `field` in `input`; return the normalized JSON Pointer filled.
///
/// `field` is a bare top-level key (no `/`, no `~`) or an RFC 6901 pointer.
/// Every segment but the last must exist; the last must be a new key of an
/// existing object. Nothing is created on the way, and a refusal leaves
/// `input` untouched. `source` names where `text` came from.
pub(crate) fn apply_text(
    input: &mut Value,
    field: &str,
    text: String,
    source: &str,
) -> Result<String, String> {
    let segments = parse_field(field)?;
    let pointer = pointer_of(&segments);
    let (last, parents) = segments
        .split_last()
        .expect("parse_field returns at least one segment");
    let mut current = &mut *input;
    let mut here = String::new();
    for segment in parents {
        let next = match current {
            Value::Object(map) => {
                if !map.contains_key(segment) {
                    return Err(format!(
                        "`--text {field}`: segment `{segment}` does not exist: {} {}",
                        shown(&here),
                        holds_keys(map)
                    ));
                }
                map.get_mut(segment).expect("key checked above")
            }
            Value::Array(items) => {
                let len = items.len();
                match array_index(segment) {
                    Some(i) if i < len => &mut items[i],
                    Some(_) => {
                        return Err(format!(
                            "`--text {field}`: segment `{segment}` is past the end: {} is an array of {len} item(s)",
                            shown(&here)
                        ))
                    }
                    None => {
                        return Err(format!(
                            "`--text {field}`: segment `{segment}` is not an index: {} is an array of {len} item(s)",
                            shown(&here)
                        ))
                    }
                }
            }
            other => {
                return Err(format!(
                    "`--text {field}`: segment `{segment}` cannot be followed: {} holds {}, not an object or an array",
                    shown(&here),
                    describe(other)
                ))
            }
        };
        here.push('/');
        here.push_str(&escape_segment(segment));
        current = next;
    }
    match current {
        Value::Object(map) => {
            if map.contains_key(last) {
                return Err(format!(
                    "`--text {field}`: `{pointer}` already holds a value, from the JSON input or an earlier \
                     `--text`; the source `{source}` would be a second source for it. Give the text once."
                ));
            }
            map.insert(last.clone(), Value::String(text));
            Ok(pointer)
        }
        Value::Array(items) => Err(format!(
            "`--text {field}`: {} holds an array of {} item(s), and the last segment must be a key of an \
             object. Name the item first: `{here}/0/{last}`.",
            shown(&here),
            items.len()
        )),
        other => Err(format!(
            "`--text {field}`: {} holds {}, and the last segment must be a key of an object.",
            shown(&here),
            describe(other)
        )),
    }
}

/// The first string or key in `input` that holds a control character other
/// than newline. Walks object keys and string values; arrays by index.
pub(crate) fn find_control_escape(input: &Value) -> Option<ControlHit> {
    scan(input, "")
}

/// The refusal for a hit: `(error, hint)`. The hint is two lines: the
/// `--text` form first, then the `--encoded` declaration for an encoder.
pub(crate) fn guard_refusal(tool: &str, hit: &ControlHit) -> (String, String) {
    let target = if hit.pointer.is_empty() {
        "the input".to_string()
    } else {
        format!("`{}`", hit.pointer)
    };
    let error = format!(
        "{target} holds a {} decoded from an escape in the JSON text, probably a `\\` sequence \
         such as `C:\\temp` written by hand: …{}…",
        hit.escape, hit.context
    );
    let field = match hit.pointer.strip_prefix('/') {
        Some(rest) if !rest.contains('/') && !rest.contains('~') => rest,
        Some(_) => hit.pointer.as_str(),
        None => "body",
    };
    let hint = format!(
        "{}\nIf this JSON came from jq or json.dumps, add --encoded.",
        text_hint_line(tool, field)
    );
    (error, hint)
}

/// The `--text` hint for a JSON parse error that sits at a backslash, else
/// `None`. A stray `\` (`C:\Users`, `\d`) makes the text invalid JSON.
pub(crate) fn parse_error_hint(tool: &str, raw: &str, err: &serde_json::Error) -> Option<String> {
    let (line, column) = (err.line(), err.column());
    if line == 0 || column == 0 {
        return None;
    }
    let mut line_start = 0usize;
    let mut lines = raw.split('\n');
    for _ in 1..line {
        line_start += lines.next()?.len() + 1;
    }
    let at = line_start + column - 1;
    let bytes = raw.as_bytes();
    let near_backslash = bytes.get(at) == Some(&b'\\')
        || at
            .checked_sub(1)
            .is_some_and(|before| bytes.get(before) == Some(&b'\\'));
    near_backslash.then(|| text_hint_line(tool, "body"))
}

fn text_hint_line(tool: &str, field: &str) -> String {
    format!(
        "Send the text raw instead: codescout call {tool} '<json without {field}>' --text {field} - <<'EOF' … EOF"
    )
}

fn parse_field(field: &str) -> Result<Vec<String>, String> {
    if field.is_empty() {
        return Err(
            "the `--text` field is empty; name a top-level key (`body`) or a JSON Pointer \
             (`/patch/body_edits/0/content`)"
                .to_string(),
        );
    }
    if let Some(rest) = field.strip_prefix('/') {
        return rest
            .split('/')
            .map(unescape_segment)
            .collect::<Result<Vec<_>, _>>()
            .map_err(|e| format!("`--text {field}`: {e}"));
    }
    if field.contains('/') || field.contains('~') {
        return Err(format!(
            "the `--text` field `{field}` holds a `/` or a `~` but does not start with `/`; a bare \
             key holds neither. Write it as a JSON Pointer: start with `/`, and write `~1` for a `/` \
             and `~0` for a `~` inside a key."
        ));
    }
    Ok(vec![field.to_string()])
}

fn unescape_segment(segment: &str) -> Result<String, String> {
    let mut out = String::with_capacity(segment.len());
    let mut chars = segment.chars();
    while let Some(c) = chars.next() {
        if c != '~' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('0') => out.push('~'),
            Some('1') => out.push('/'),
            Some(other) => {
                return Err(format!(
                    "`~{other}` in `{segment}` is not an escape; a JSON Pointer writes `~0` for `~` and `~1` for `/`"
                ))
            }
            None => {
                return Err(format!(
                    "`{segment}` ends in a bare `~`; a JSON Pointer writes `~0` for `~` and `~1` for `/`"
                ))
            }
        }
    }
    Ok(out)
}

fn escape_segment(segment: &str) -> String {
    segment.replace('~', "~0").replace('/', "~1")
}

fn pointer_of(segments: &[String]) -> String {
    segments
        .iter()
        .map(|s| format!("/{}", escape_segment(s)))
        .collect()
}

/// An RFC 6901 array index: digits only, no leading zero except `0` itself.
fn array_index(segment: &str) -> Option<usize> {
    let digits = !segment.is_empty() && segment.bytes().all(|b| b.is_ascii_digit());
    if !digits || (segment.len() > 1 && segment.starts_with('0')) {
        return None;
    }
    segment.parse().ok()
}

fn shown(pointer: &str) -> String {
    if pointer.is_empty() {
        "the input".to_string()
    } else {
        format!("`{pointer}`")
    }
}

fn holds_keys(map: &serde_json::Map<String, Value>) -> String {
    if map.is_empty() {
        return "holds no keys".to_string();
    }
    let mut keys: Vec<String> = map
        .keys()
        .take(KEYS_SHOWN)
        .map(|k| format!("`{k}`"))
        .collect();
    if map.len() > KEYS_SHOWN {
        keys.push("…".to_string());
    }
    format!("holds the keys {}", keys.join(", "))
}

fn describe(value: &Value) -> &'static str {
    match value {
        Value::Null => "null",
        Value::Bool(_) => "a boolean",
        Value::Number(_) => "a number",
        Value::String(_) => "a string",
        Value::Array(_) => "an array",
        Value::Object(_) => "an object",
    }
}

fn scan(value: &Value, pointer: &str) -> Option<ControlHit> {
    match value {
        Value::String(s) => hit_in(s, pointer),
        Value::Array(items) => items
            .iter()
            .enumerate()
            .find_map(|(i, item)| scan(item, &format!("{pointer}/{i}"))),
        Value::Object(map) => map.iter().find_map(|(key, item)| {
            let at_key = format!("{pointer}/{}", display_key(key));
            hit_in(key, &at_key).or_else(|| scan(item, &at_key))
        }),
        _ => None,
    }
}

/// A key as a pointer segment: `~`/`/` escaped, control characters written
/// as their JSON escape.
fn display_key(key: &str) -> String {
    escape_segment(key)
        .chars()
        .map(|c| {
            if (c as u32) < 0x20 {
                escape_name(c)
            } else {
                c.to_string()
            }
        })
        .collect()
}

fn hit_in(s: &str, pointer: &str) -> Option<ControlHit> {
    let chars: Vec<char> = s.chars().collect();
    let at = chars.iter().position(|&c| is_refused(c))?;
    let start = at.saturating_sub(CONTEXT_RADIUS);
    let end = (at + 1 + CONTEXT_RADIUS).min(chars.len());
    let context = chars[start..end]
        .iter()
        .map(|&c| {
            if (c as u32) < 0x20 {
                escape_name(c)
            } else {
                c.to_string()
            }
        })
        .collect();
    Some(ControlHit {
        pointer: pointer.to_string(),
        escape: escape_name(chars[at]),
        context,
    })
}

/// A C0 control character other than newline.
fn is_refused(c: char) -> bool {
    (c as u32) < 0x20 && c != '\n'
}

fn escape_name(c: char) -> String {
    match c {
        '\t' => "\\t".to_string(),
        '\u{8}' => "\\b".to_string(),
        '\u{c}' => "\\f".to_string(),
        '\r' => "\\r".to_string(),
        '\n' => "\\n".to_string(),
        other => format!("\\u{:04x}", other as u32),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{json, Value};

    const CASES: &str = include_str!("../../tests/data/text_fields_cases.json");

    fn table() -> Value {
        serde_json::from_str(CASES).expect("the shared case table is valid JSON")
    }

    #[test]
    fn apply_cases_match_the_shared_table() {
        let table = table();
        let rows = table["apply"].as_array().expect("apply is an array");
        assert!(rows.len() >= 10, "the table must keep its rows");
        for row in rows {
            let name = row["name"].as_str().expect("row name");
            let mut input = row["input"].clone();
            let field = row["field"].as_str().expect("row field");
            let text = row["text"].as_str().expect("row text").to_string();
            let got = apply_text(&mut input, field, text, "body.md");
            let expect = &row["expect"];
            if let Some(substring) = expect.get("refused") {
                let substring = substring.as_str().expect("refused substring");
                let err = got.expect_err(&format!("{name}: must be refused"));
                assert!(
                    err.contains(substring),
                    "{name}: refusal {err:?} lacks {substring:?}"
                );
                assert_eq!(
                    input, row["input"],
                    "{name}: a refusal leaves the input untouched"
                );
            } else {
                let pointer = got.unwrap_or_else(|e| panic!("{name}: refused: {e}"));
                assert_eq!(pointer, expect["pointer"].as_str().unwrap(), "{name}");
                assert_eq!(input, expect["input"], "{name}");
            }
        }
    }

    #[test]
    fn guard_cases_match_the_shared_table() {
        let table = table();
        let rows = table["guard"].as_array().expect("guard is an array");
        assert!(rows.len() >= 7, "the table must keep its rows");
        for row in rows {
            let name = row["name"].as_str().expect("row name");
            let json_text = row["json_text"].as_str().expect("row json_text");
            let input: Value = serde_json::from_str(json_text)
                .unwrap_or_else(|e| panic!("{name}: json_text does not parse: {e}"));
            let hit = find_control_escape(&input);
            let expect = &row["expect"];
            if expect.is_null() {
                assert!(
                    hit.is_none(),
                    "{name}: must pass, got {:?}",
                    hit.map(|h| h.pointer)
                );
            } else {
                let hit = hit.unwrap_or_else(|| panic!("{name}: must be refused"));
                assert_eq!(hit.pointer, expect["pointer"].as_str().unwrap(), "{name}");
                assert_eq!(hit.escape, expect["escape"].as_str().unwrap(), "{name}");
            }
        }
    }

    #[test]
    fn guard_context_shows_the_character_as_its_escape_and_stays_short() {
        let long_before = "a".repeat(60);
        let long_after = "z".repeat(60);
        let input = json!({"body": format!("{long_before}\tmid{long_after}")});
        let hit = find_control_escape(&input).expect("a tab is refused");
        assert!(hit.context.contains("a\\tmid"), "context: {}", hit.context);
        assert!(!hit.context.contains('\t'), "context holds a raw tab");
        assert!(
            hit.context.chars().count() <= 45,
            "context is about 40 characters: {}",
            hit.context
        );
        let short = json!({"body": "ab\u{1}cd\nef"});
        let hit = find_control_escape(&short).expect("U+0001 is refused");
        assert_eq!(hit.context, "ab\\u0001cd\\nef");
    }

    #[test]
    fn field_pointer_gives_one_spelling_for_a_bare_key_and_its_pointer() {
        assert_eq!(field_pointer("body").unwrap(), "/body");
        assert_eq!(field_pointer("/body").unwrap(), "/body");
        assert_eq!(field_pointer("/a~1b/0/c").unwrap(), "/a~1b/0/c");
        assert!(field_pointer("").is_err());
        assert!(field_pointer("a/b").is_err());
        assert!(field_pointer("/a~2").is_err());
    }

    #[test]
    fn check_stdin_use_refuses_two_stdin_sources() {
        let texts = vec![
            TextArg {
                field: "body".into(),
                source: "-".into(),
                inline: false,
            },
            TextArg {
                field: "/patch/x".into(),
                source: "-".into(),
                inline: false,
            },
        ];
        let err = check_stdin_use(false, &texts).expect_err("two stdin sources");
        assert!(err.contains("body") && err.contains("/patch/x"), "{err}");
    }

    #[test]
    fn check_stdin_use_refuses_stdin_text_when_the_input_is_stdin() {
        let texts = vec![TextArg {
            field: "body".into(),
            source: "-".into(),
            inline: false,
        }];
        let err = check_stdin_use(true, &texts).expect_err("input and text both read stdin");
        assert!(err.contains("body"), "{err}");
    }

    #[test]
    fn check_stdin_use_allows_one_stdin_source_and_file_sources() {
        let one = vec![
            TextArg {
                field: "body".into(),
                source: "-".into(),
                inline: false,
            },
            TextArg {
                field: "x".into(),
                source: "x.md".into(),
                inline: false,
            },
        ];
        assert!(check_stdin_use(false, &one).is_ok());
        let files = vec![TextArg {
            field: "body".into(),
            source: "b.md".into(),
            inline: false,
        }];
        assert!(check_stdin_use(true, &files).is_ok());
        assert!(check_stdin_use(true, &[]).is_ok());
    }

    #[test]
    fn read_source_refuses_invalid_utf8_naming_the_source() {
        let mut stdin = std::io::Cursor::new(vec![b'a', 0xff, b'b']);
        let err = read_source("-", &mut stdin).expect_err("invalid UTF-8 on stdin");
        assert!(err.contains("stdin") && err.contains("UTF-8"), "{err}");

        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("bad.md");
        std::fs::write(&path, [0xc3, 0x28]).expect("write");
        let source = path.to_str().expect("utf-8 path");
        let err = read_source(source, &mut std::io::empty()).expect_err("invalid UTF-8 file");
        assert!(err.contains(source) && err.contains("UTF-8"), "{err}");
    }

    #[test]
    fn read_source_names_a_missing_file() {
        let err = read_source("/nonexistent-dir-door-text/none.md", &mut std::io::empty())
            .expect_err("a missing file");
        assert!(err.contains("/nonexistent-dir-door-text/none.md"), "{err}");
    }

    #[test]
    fn read_source_keeps_the_trailing_newline() {
        let mut stdin = std::io::Cursor::new(b"line one\nline two\n".to_vec());
        assert_eq!(
            read_source("-", &mut stdin).unwrap(),
            "line one\nline two\n"
        );

        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("body.md");
        std::fs::write(&path, "# T\n\ntext\t\\temp\r\n").expect("write");
        let got = read_source(path.to_str().unwrap(), &mut std::io::empty()).unwrap();
        assert_eq!(got, "# T\n\ntext\t\\temp\r\n");
    }

    #[test]
    fn guard_refusal_shows_text_first_and_encoded_second() {
        let input = json!({"body": "C:\temp"});
        let hit = find_control_escape(&input).expect("a tab is refused");
        let (error, hint) = guard_refusal("doc", &hit);
        assert!(
            error.contains("`/body`") && error.contains("\\t"),
            "{error}"
        );
        assert!(error.contains("…C:\\temp…"), "{error}");
        assert!(
            !error.contains('\n'),
            "the error stays on one line: {error}"
        );
        let mut lines = hint.lines();
        let first = lines.next().expect("hint line 1");
        assert!(first.contains("--text body -"), "{first}");
        assert!(!first.contains("--encoded"), "{first}");
        let rest: Vec<&str> = lines.collect();
        let second = rest.first().expect("hint line 2");
        assert!(second.contains("jq or json.dumps"), "{second}");
        assert!(second.contains("--encoded"), "{second}");
        assert!(
            hint.find("--encoded").unwrap() > hint.find("jq or json.dumps").unwrap(),
            "--encoded comes after the jq sentence: {hint}"
        );
    }

    #[test]
    fn guard_refusal_uses_the_pointer_as_the_field_when_it_is_nested() {
        let input = json!({"patch": {"body_edits": [{"content": "x\u{c}y"}]}});
        let hit = find_control_escape(&input).expect("a form feed is refused");
        let (_, hint) = guard_refusal("doc", &hit);
        assert!(
            hint.lines()
                .next()
                .unwrap()
                .contains("--text /patch/body_edits/0/content -"),
            "{hint}"
        );
    }

    #[test]
    fn parse_error_hint_names_text_when_the_error_is_at_a_backslash() {
        let raw = r#"{"body":"C:\Users"}"#;
        let err = serde_json::from_str::<Value>(raw).expect_err("a stray backslash");
        let hint = parse_error_hint("doc", raw, &err).expect("the error sits at a backslash");
        assert!(hint.contains("--text body -"), "{hint}");
        assert!(!hint.contains('\n'), "one line: {hint}");
    }

    #[test]
    fn parse_error_hint_finds_the_backslash_on_a_later_line() {
        let raw = "{\n  \"a\": \"x\",\n  \"body\": \"see \\d+\"\n}";
        let err = serde_json::from_str::<Value>(raw).expect_err("a stray backslash");
        assert!(parse_error_hint("doc", raw, &err).is_some(), "{err}");
    }

    // mutation: put the literal `doc` back into `text_hint_line`.
    #[test]
    fn the_text_hint_names_the_tool_it_is_given() {
        let input = json!({"query": "a\tb"});
        let hit = find_control_escape(&input).expect("a tab is refused");
        let (_, hint) = guard_refusal("search_by_description", &hit);
        assert!(
            hint.lines().next().unwrap().contains(
                "codescout call search_by_description '<json without query>' --text query -"
            ),
            "{hint}"
        );
        let raw = r#"{"query":"C:\Users"}"#;
        let err = serde_json::from_str::<Value>(raw).expect_err("a stray backslash");
        let hint = parse_error_hint("search_by_description", raw, &err).expect("at a backslash");
        assert!(
            hint.contains("codescout call search_by_description "),
            "{hint}"
        );
        assert!(!hint.contains("call doc"), "{hint}");
    }

    #[test]
    fn parse_error_hint_is_none_for_a_missing_brace() {
        let raw = r#"{"body":"text""#;
        let err = serde_json::from_str::<Value>(raw).expect_err("a missing brace");
        assert!(parse_error_hint("doc", raw, &err).is_none());
    }
}
