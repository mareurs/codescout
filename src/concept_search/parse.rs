//! Parsing a grep into an event: an MCP `grep` call or a `grep`/`rg` shell command
//! becomes a [`Pending`], and its result completes it into a [`GrepEvent`].

use std::path::Path;

use serde_json::Value;

use super::detect::{GrepEvent, GrepHits, Scope, Source};

/// A grep seen before its result: everything the detector needs except the hits.
#[derive(Debug, Clone)]
pub struct Pending {
    pub source: Source,
    pub pattern: String,
    pub ignore_case: bool,
    pub fixed_string: bool,
    /// A `|` in `pattern` separates alternatives; see [`GrepEvent::pipe_alternates`].
    pub pipe_alternates: bool,
    pub scope: Scope,
    /// The command's stdout is not plain match lines: a depth-0 pipe, another stage after `;`,
    /// `&&` or `||`, a stdout redirect, or an output mode that prints something else than the
    /// matching lines (`-q`, `-l`, `-L`, `-c`, `--count-matches`, `--json`, and the ones that
    /// change the line shape: `-h`, `-Z`, `--heading`, `--stats`). Its hit counts are unknown.
    /// Always false for an MCP `grep` call.
    pub stdout_not_matches: bool,
}

impl Pending {
    pub fn complete(self, hits: Option<GrepHits>) -> GrepEvent {
        GrepEvent {
            source: self.source,
            pattern: self.pattern,
            ignore_case: self.ignore_case,
            fixed_string: self.fixed_string,
            pipe_alternates: self.pipe_alternates,
            scope: self.scope,
            hits,
        }
    }
}

/// Scope of one search path: `@` buffer ref, absolute path outside the root,
/// otherwise the path (relative to the root when it lies under it); `.` is the project.
/// A path that is an existing file under `root` is `Scope::File`; a directory, or a
/// path that does not exist (it may be gone at HEAD), stays `Scope::Path`.
fn scope_of_path(path: &str, root: Option<&Path>) -> Scope {
    if path.starts_with('@') {
        return Scope::Buffer;
    }
    if path.is_empty() || path == "." {
        return Scope::Project;
    }
    let p = Path::new(path);
    if p.components().next() == Some(std::path::Component::ParentDir) {
        return Scope::Outside;
    }
    let rel = if p.is_absolute() {
        match root {
            Some(root) => match p.strip_prefix(root) {
                Ok(rel) if rel.as_os_str().is_empty() => return Scope::Project,
                Ok(rel) => rel.to_string_lossy().into_owned(),
                Err(_) => return Scope::Outside,
            },
            None => path.to_string(),
        }
    } else {
        path.to_string()
    };
    match root {
        Some(root) if root.join(&rel).is_file() => Scope::File(rel),
        _ => Scope::Path(rel),
    }
}

pub(crate) fn lenient_bool(v: Option<&Value>) -> bool {
    match v {
        Some(Value::Bool(b)) => *b,
        Some(Value::String(s)) => s.eq_ignore_ascii_case("true"),
        _ => false,
    }
}

/// The pending grep of an MCP `grep` call's input, or `None` without a string `pattern`.
pub fn pending_from_grep_input(input: &Value, root: Option<&Path>) -> Option<Pending> {
    let pattern = input.get("pattern")?.as_str()?.to_string();
    let path = input.get("path").and_then(Value::as_str);
    let scope = if path.is_some_and(|p| p.starts_with('@')) {
        Scope::Buffer
    } else if input.get("glob").is_some_and(|g| !g.is_null()) {
        Scope::Glob
    } else {
        path.map_or(Scope::Project, |p| scope_of_path(p, root))
    };
    Some(Pending {
        source: Source::McpGrep,
        pattern,
        ignore_case: lenient_bool(input.get("ignore_case")),
        fixed_string: false,
        pipe_alternates: true,
        scope,
        stdout_not_matches: false,
    })
}

/// Short flags whose value is the rest of the cluster, or the next word. Per
/// `grep --help` (GNU grep) and `rg --help` (ripgrep 16): `-r` and `-E` take a
/// value only in `rg` (replace, encoding), and are recursion / extended regex in `grep`.
fn short_takes_value(c: char, is_rg: bool) -> bool {
    match c {
        'A' | 'B' | 'C' | 'm' | 'e' | 'f' => true,
        'g' | 't' | 'T' | 'j' | 'M' | 'd' | 'E' | 'r' => is_rg,
        'D' => !is_rg,
        _ => false,
    }
}
/// Long flags that take a value (`--flag value` or `--flag=value`), common to both.
const LONG_WITH_VALUE: &[&str] = &[
    "--after-context",
    "--before-context",
    "--context",
    "--max-count",
    "--regexp",
    "--file",
];
/// Long flags that take a value in GNU grep only (`grep --help`).
const GREP_LONG_WITH_VALUE: &[&str] = &[
    "--include",
    "--exclude",
    "--exclude-dir",
    "--exclude-from",
    "--label",
    "--binary-files",
    "--directories",
    "--devices",
    "--group-separator",
];
/// Long flags that take a value in ripgrep only (`rg --help`).
const RG_LONG_WITH_VALUE: &[&str] = &[
    "--glob",
    "--iglob",
    "--type",
    "--type-not",
    "--type-add",
    "--type-clear",
    "--threads",
    "--max-depth",
    "--max-columns",
    "--encoding",
    "--replace",
    "--color",
    "--colors",
    "--context-separator",
    "--path-separator",
    "--sort",
    "--sortr",
    "--engine",
    "--pre",
    "--pre-glob",
    "--ignore-file",
];

/// Every long option of GNU grep, for resolving an abbreviation (`--files-with-match`).
const GREP_LONG_ALL: &[&str] = &[
    "--after-context",
    "--basic-regexp",
    "--before-context",
    "--binary",
    "--binary-files",
    "--byte-offset",
    "--color",
    "--colour",
    "--context",
    "--count",
    "--dereference-recursive",
    "--devices",
    "--directories",
    "--exclude",
    "--exclude-dir",
    "--exclude-from",
    "--extended-regexp",
    "--file",
    "--files-with-matches",
    "--files-without-match",
    "--fixed-regexp",
    "--fixed-strings",
    "--group-separator",
    "--help",
    "--ignore-case",
    "--include",
    "--initial-tab",
    "--invert-match",
    "--label",
    "--line-buffered",
    "--line-number",
    "--line-regexp",
    "--max-count",
    "--no-filename",
    "--no-group-separator",
    "--no-ignore-case",
    "--no-messages",
    "--null",
    "--null-data",
    "--only-matching",
    "--perl-regexp",
    "--quiet",
    "--recursive",
    "--regexp",
    "--silent",
    "--text",
    "--unix-byte-offsets",
    "--version",
    "--with-filename",
    "--word-regexp",
];

/// The GNU grep long option `flag` names: the exact option, else the one option it is a prefix
/// of. `None` when it is unknown or ambiguous (`--no` fits several).
fn gnu_long(flag: &str) -> Option<&'static str> {
    if let Some(exact) = GREP_LONG_ALL.iter().find(|o| **o == flag) {
        return Some(exact);
    }
    let mut fits = GREP_LONG_ALL.iter().filter(|o| o.starts_with(flag));
    match (fits.next(), fits.next()) {
        (Some(only), None) => Some(only),
        _ => None,
    }
}

/// The text of a shell stage up to its first unquoted `;`, `&&` or `||`. `None` when a
/// backslash sits inside a double quote: `posix_tokenize` drops that backslash, so the
/// parsed pattern would differ from what the shell passes (`"\bfoo\b"` is not `bfoob`).
fn stage_text(stage: &str) -> Option<&str> {
    let bytes = stage.as_bytes();
    let (mut single, mut double, mut i) = (false, false, 0);
    while i < bytes.len() {
        match bytes[i] {
            b'\\' if double => return None,
            b'\\' if !single => i += 1,
            b'\'' if !double => single = !single,
            b'"' if !single => double = !double,
            b';' if !single && !double => return Some(&stage[..i]),
            b'&' | b'|' if !single && !double && bytes.get(i + 1) == Some(&bytes[i]) => {
                return Some(&stage[..i]);
            }
            _ => {}
        }
        i += 1;
    }
    Some(stage)
}

/// A shell redirection word: `>f`, `2>/dev/null`, `2>&1`, `&>f`, `<f`, or a bare operator.
fn is_redirection(tok: &str) -> bool {
    tok.trim_start_matches(|c: char| c.is_ascii_digit())
        .starts_with(['<', '>', '&'])
}

/// A redirection that moves or mixes the command's stdout: `>f`, `>>f`, `1>f`, `&>f`, `>&2`,
/// and `2>&1` (stderr joins the stdout the caller reads). `2>f` and `<f` leave it alone.
fn redirects_stdout(tok: &str) -> bool {
    if tok.starts_with("&>") {
        return true;
    }
    let rest = tok.trim_start_matches(|c: char| c.is_ascii_digit());
    let fd = &tok[..tok.len() - rest.len()];
    rest.starts_with('>') && (fd.is_empty() || fd == "1" || rest.starts_with(">&1"))
}

/// A redirection operator with its target in the next word (`>`, `2>>`, `<`).
fn is_bare_redirection(tok: &str) -> bool {
    is_redirection(tok)
        && tok
            .chars()
            .all(|c| c.is_ascii_digit() || c == '<' || c == '>')
}

/// The pending grep of a shell command: `grep`, `egrep`, `fgrep` or `rg` as the first
/// stage of the pipeline (after one leading `cd <dir> &&`), else `None`.
pub fn pending_from_command(command: &str, root: Option<&Path>) -> Option<Pending> {
    let mut cmd = command.trim();
    let mut cd_outside = false;
    if let Some(rest) = cmd.strip_prefix("cd ") {
        if let Some(i) = rest.find("&&") {
            let dir = rest[..i].trim().trim_matches(['"', '\'']);
            cd_outside = scope_of_path(dir, root) == Scope::Outside;
            cmd = rest[i + 2..].trim_start();
        }
    }
    let first_pipe = crate::tools::command_summary::unquoted_pipes(cmd)
        .into_iter()
        .find(|&(_, depth)| depth == 0);
    let mut stdout_not_matches = first_pipe.is_some();
    let first_stage = match first_pipe {
        Some((i, _)) => &cmd[..i],
        None => cmd,
    };
    let grep_text = stage_text(first_stage)?;
    // Another stage after an unquoted `;`, `&&` or `||` shares the stdout: its lines are not
    // grep's, the same as a pipe's.
    stdout_not_matches |= grep_text.len() < first_stage.trim_end().len();
    let tokens = crate::platform::posix_tokenize(grep_text).ok()?;
    let mut words = Vec::with_capacity(tokens.len());
    let mut raw = tokens.into_iter();
    while let Some(t) = raw.next() {
        if is_redirection(&t) {
            stdout_not_matches |= redirects_stdout(&t);
            if is_bare_redirection(&t) {
                raw.next();
            }
        } else {
            words.push(t);
        }
    }
    let mut it = words.into_iter();
    let word = it.next()?;
    let name = word.rsplit('/').next().unwrap_or(&word);
    if !matches!(name, "grep" | "egrep" | "fgrep" | "rg") {
        return None;
    }
    let is_rg = name == "rg";

    let mut ignore_case = false;
    let mut fixed_string = name == "fgrep";
    // Where a bare `|` alternates: ripgrep and `egrep` always, `grep -E`/`-P` when given. Plain
    // `grep` is BRE, where `|` is a literal and `\|` (vetoed as regex syntax) alternates.
    let mut extended = is_rg || name == "egrep";
    let mut recursive = false;
    let mut glob = false;
    let mut e_patterns: Vec<String> = Vec::new();
    let mut positionals: Vec<String> = Vec::new();
    let mut flags_done = false;

    while let Some(tok) = it.next() {
        if flags_done || tok == "-" || !tok.starts_with('-') {
            positionals.push(tok);
        } else if tok == "--" {
            flags_done = true;
        } else if let Some(long) = tok.strip_prefix("--") {
            let (flag, inline) = match long.split_once('=') {
                Some((f, v)) => (format!("--{f}"), Some(v.to_string())),
                None => (format!("--{long}"), None),
            };
            // GNU grep takes any unambiguous prefix of a long option; ripgrep does not.
            let f: &str = if is_rg {
                flag.as_str()
            } else {
                gnu_long(&flag).unwrap_or(flag.as_str())
            };
            match f {
                "--ignore-case" => ignore_case = true,
                "--fixed-strings" => fixed_string = true,
                "--extended-regexp" | "--perl-regexp" => extended = true,
                "--basic-regexp" => extended = false,
                "--recursive" | "--dereference-recursive" => recursive = true,
                // Patterns come from a file: not a keyword query.
                "--file" => return None,
                "--quiet"
                | "--silent"
                | "--files-with-matches"
                | "--files-without-match"
                | "--count"
                | "--count-matches"
                | "--json"
                | "--no-filename"
                | "--null"
                | "--heading"
                | "--pretty"
                | "--stats" => stdout_not_matches = true,
                _ if LONG_WITH_VALUE.contains(&f)
                    || (is_rg && RG_LONG_WITH_VALUE.contains(&f))
                    || (!is_rg && GREP_LONG_WITH_VALUE.contains(&f)) =>
                {
                    let value = inline.or_else(|| it.next());
                    match f {
                        "--regexp" => e_patterns.extend(value),
                        "--glob" | "--iglob" | "--include" => glob = true,
                        _ => {}
                    }
                }
                _ => {}
            }
        } else {
            let cluster: Vec<char> = tok[1..].chars().collect();
            let mut i = 0;
            while i < cluster.len() {
                let c = cluster[i];
                i += 1;
                if short_takes_value(c, is_rg) {
                    let rest: String = cluster[i..].iter().collect();
                    let value = if rest.is_empty() {
                        it.next()
                    } else {
                        Some(rest)
                    };
                    i = cluster.len();
                    match c {
                        'e' => e_patterns.extend(value),
                        'f' => return None,
                        'g' => glob = true,
                        _ => {}
                    }
                } else {
                    match c {
                        'q' | 'l' | 'c' => stdout_not_matches = true,
                        'L' | 'h' | 'Z' if !is_rg => stdout_not_matches = true,
                        'I' | '0' | 'p' if is_rg => stdout_not_matches = true,
                        'i' => ignore_case = true,
                        'F' => fixed_string = true,
                        'E' | 'P' if !is_rg => extended = true,
                        'G' if !is_rg => extended = false,
                        'R' => recursive = true,
                        'r' if !is_rg => recursive = true,
                        _ => {}
                    }
                }
            }
        }
    }

    let many_e = e_patterns.len() >= 2;
    let (pattern, paths): (String, Vec<String>) = if e_patterns.is_empty() {
        let mut p = positionals.into_iter();
        (p.next()?, p.collect())
    } else {
        (e_patterns.join("|"), positionals)
    };
    // Plain `grep` with no path and no `-r` reads standard input: not a search of files.
    if !is_rg && paths.is_empty() && !recursive {
        return None;
    }
    let scope = if paths.iter().any(|p| p.starts_with('@')) {
        Scope::Buffer
    } else if glob {
        Scope::Glob
    } else if cd_outside {
        Scope::Outside
    } else if paths.len() >= 2 {
        Scope::Project
    } else {
        paths
            .first()
            .map_or(Scope::Project, |p| scope_of_path(p, root))
    };
    // Several `-e` patterns were joined with `|` above: that is alternation in every dialect.
    let pipe_alternates = many_e || (!fixed_string && extended);
    Some(Pending {
        source: Source::RunCommand,
        pattern,
        ignore_case,
        fixed_string,
        pipe_alternates,
        scope,
        stdout_not_matches,
    })
}

fn distinct_files<'a>(items: impl Iterator<Item = &'a Value>) -> Vec<String> {
    let mut files: Vec<String> = Vec::new();
    for f in items.filter_map(|v| v.get("file").and_then(Value::as_str)) {
        if !files.iter().any(|x| x == f) {
            files.push(f.to_string());
        }
    }
    files
}

/// Hits of an MCP `grep` result in any of its three shapes (grouped, context, per-file).
pub fn hits_from_grep_value(val: &Value) -> GrepHits {
    let lines = val["total"].as_u64().unwrap_or(0) as usize;
    let files = if let Some(groups) = val["file_groups"].as_array() {
        distinct_files(groups.iter())
    } else if let Some(matches) = val["matches"].as_array() {
        distinct_files(matches.iter())
    } else if let Some(files) = val["files"].as_array() {
        distinct_files(files.iter())
    } else {
        Vec::new()
    };
    GrepHits { lines, files }
}

/// Hits of a grep command's stdout: exit code 1 is "no match"; otherwise one hit per
/// non-empty line. The file is the text before the first `:` with a leading `./`
/// stripped, so it compares with the index's relative paths; an absolute path stays
/// absolute (no root here), and an all-digit prefix (a single-file `-n` grep prints
/// `12:text`) is a line number, not a file.
pub fn hits_from_stdout(stdout: &str, exit_code: i64) -> GrepHits {
    if exit_code == 1 {
        return GrepHits::default();
    }
    let mut hits = GrepHits::default();
    let mut seen: std::collections::HashSet<&str> = std::collections::HashSet::new();
    for line in stdout.lines().filter(|l| !l.is_empty()) {
        hits.lines += 1;
        let prefix = line.split(':').next().unwrap_or(line);
        let file = prefix.strip_prefix("./").unwrap_or(prefix);
        if file.is_empty() || file.bytes().all(|b| b.is_ascii_digit()) {
            continue;
        }
        if seen.insert(file) {
            hits.files.push(file.to_string());
        }
    }
    hits
}

/// The hit counts of a grep command from its own output, `None` when the output is not (only)
/// the grep's or does not say: `stdout_not_matches`, no exit code, a signal (negative), or a
/// grep/rg error (exit 2 or more) with no output. Exit 1 is the one zero-hit case.
pub fn hits_from_command_output(
    stdout: Option<&str>,
    exit_code: Option<i64>,
    stdout_not_matches: bool,
) -> Option<GrepHits> {
    let (stdout, code) = (stdout?, exit_code?);
    // Exit 0 means a line was selected, so an empty stdout went elsewhere; exit 2 or more with
    // no output is an error, not "no match".
    if stdout_not_matches
        || code < 0
        || (code == 0 && stdout.trim().is_empty())
        || (code >= 2 && stdout.is_empty())
    {
        return None;
    }
    Some(hits_from_stdout(stdout, code))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn cmd(c: &str) -> Option<Pending> {
        pending_from_command(c, Some(Path::new("/proj")))
    }

    fn inp(v: Value) -> Pending {
        pending_from_grep_input(&v, Some(Path::new("/proj"))).unwrap()
    }

    #[test]
    fn grep_input_with_a_buffer_path_is_buffer_scope() {
        let p = inp(json!({"pattern":"a|b","path":"@cmd_1"}));
        assert_eq!(p.scope, Scope::Buffer);
        assert_eq!(p.source, Source::McpGrep);
    }

    #[test]
    fn grep_input_with_a_glob_is_glob_scope() {
        assert_eq!(
            inp(json!({"pattern":"a b","glob":"*.rs"})).scope,
            Scope::Glob
        );
    }

    #[cfg(unix)]
    #[test]
    fn grep_input_with_a_sub_path_keeps_it() {
        let p = inp(json!({"pattern":"a b","path":"src/tools"}));
        assert_eq!(p.scope, Scope::Path("src/tools".into()));
        assert_eq!(
            inp(json!({"pattern":"a b","path":"."})).scope,
            Scope::Project
        );
        assert_eq!(inp(json!({"pattern":"a b"})).scope, Scope::Project);
        assert_eq!(
            inp(json!({"pattern":"a b","path":"/elsewhere/x"})).scope,
            Scope::Outside
        );
        assert_eq!(
            inp(json!({"pattern":"a b","path":"/proj/src","ignore_case":true})).scope,
            Scope::Path("src".into())
        );
        assert!(pending_from_grep_input(&json!({"path":"src"}), None).is_none());
    }

    #[test]
    fn a_file_under_the_root_is_file_scope_a_dir_or_a_missing_path_is_path_scope() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("src")).unwrap();
        std::fs::write(dir.path().join("src/x.rs"), "x").unwrap();
        let root = Some(dir.path());
        assert_eq!(
            scope_of_path("src/x.rs", root),
            Scope::File("src/x.rs".into())
        );
        let abs = dir.path().join("src/x.rs");
        assert_eq!(
            scope_of_path(abs.to_str().unwrap(), root),
            Scope::File("src/x.rs".into())
        );
        assert_eq!(scope_of_path("src", root), Scope::Path("src".into()));
        assert_eq!(
            scope_of_path("src/gone.rs", root),
            Scope::Path("src/gone.rs".into())
        );
        // No root: nothing to test existence against, so it stays a path.
        assert_eq!(
            scope_of_path("src/x.rs", None),
            Scope::Path("src/x.rs".into())
        );
        let p = pending_from_command("grep -n \"a b\" src/x.rs", root).unwrap();
        assert_eq!(p.scope, Scope::File("src/x.rs".into()));
        let p = pending_from_grep_input(&json!({"pattern":"a b","path":"src/x.rs"}), root).unwrap();
        assert_eq!(p.scope, Scope::File("src/x.rs".into()));
    }

    #[test]
    fn command_rg_with_combined_flags() {
        let p = cmd("rg -ni 'retry|backoff' src").unwrap();
        assert_eq!(p.pattern, "retry|backoff");
        assert!(p.ignore_case);
        assert_eq!(p.scope, Scope::Path("src".into()));
        assert_eq!(p.source, Source::RunCommand);
    }

    #[test]
    fn command_after_cd_is_parsed() {
        let p = cmd("cd sub && grep -rn \"a b\" .").unwrap();
        assert_eq!(p.pattern, "a b");
        assert_eq!(p.scope, Scope::Project);
    }

    #[test]
    fn command_pattern_from_e_flag() {
        let p = cmd("grep -r -e foo -i lib/").unwrap();
        assert_eq!(p.pattern, "foo");
        assert!(p.ignore_case);
        assert_eq!(p.scope, Scope::Path("lib/".into()));
    }

    #[test]
    fn command_flags_with_values_and_globs() {
        let p = cmd("rg -A 3 -g '*.rs' foo bar").unwrap();
        assert_eq!(p.pattern, "foo");
        assert_eq!(p.scope, Scope::Glob);
        let p = cmd("grep -rn --include=*.rs -m5 foo src").unwrap();
        assert_eq!(p.pattern, "foo");
        assert_eq!(p.scope, Scope::Glob);
        let p = cmd("fgrep -r foo src").unwrap();
        assert!(p.fixed_string);
        let p = cmd("/usr/bin/grep -F --regexp=x y -r .").unwrap();
        assert_eq!((p.pattern.as_str(), p.fixed_string), ("x", true));
        assert_eq!(cmd("rg foo").unwrap().scope, Scope::Project);
    }

    #[test]
    fn command_grep_on_a_buffer_is_buffer_scope() {
        assert_eq!(cmd("grep -n foo @cmd_abc").unwrap().scope, Scope::Buffer);
    }

    #[test]
    fn command_grep_without_a_path_is_not_an_event() {
        assert!(cmd("grep foo").is_none());
    }

    #[test]
    fn command_that_is_not_grep_is_not_an_event() {
        assert!(cmd("cargo test | grep foo").is_none());
        assert!(cmd("ls -la").is_none());
        assert!(cmd("grep 'unclosed -r .").is_none());
    }

    #[test]
    fn command_grep_before_a_pipe_is_an_event() {
        let p = cmd("grep -rn foo src | head -5").unwrap();
        assert_eq!(p.pattern, "foo");
    }

    #[test]
    fn hits_from_file_groups_shape() {
        let v = json!({
            "file_groups": [
                {"file":"a.rs","count":2,"items":[{"line":1},{"line":2}]},
                {"file":"b.rs","count":1,"items":[{"line":5}]},
            ],
            "total": 3,
            "files": 2,
        });
        assert_eq!(
            hits_from_grep_value(&v),
            GrepHits {
                lines: 3,
                files: vec!["a.rs".into(), "b.rs".into()]
            }
        );
    }

    #[test]
    fn hits_from_matches_shape() {
        let v = json!({
            "matches": [
                {"file":"a.rs","match_lines":[3],"start_line":1,"content":"x"},
                {"file":"a.rs","match_lines":[9],"start_line":7,"content":"y"},
                {"file":"c.rs","match_lines":[1],"start_line":1,"content":"z"},
            ],
            "total": 3,
            "context_lines": 2,
        });
        assert_eq!(
            hits_from_grep_value(&v),
            GrepHits {
                lines: 3,
                files: vec!["a.rs".into(), "c.rs".into()]
            }
        );
    }

    #[test]
    fn hits_from_files_mode_shape() {
        let v = json!({
            "files": [{"file":"x.rs","count":4},{"file":"y.rs","count":1}],
            "total": 5,
            "files_count": 2,
        });
        assert_eq!(
            hits_from_grep_value(&v),
            GrepHits {
                lines: 5,
                files: vec!["x.rs".into(), "y.rs".into()]
            }
        );
    }

    #[test]
    fn stdout_exit_one_is_zero_hits() {
        assert_eq!(hits_from_stdout("", 1), GrepHits::default());
    }

    #[test]
    fn stdout_lines_give_distinct_files() {
        let h = hits_from_stdout("a.rs:1:x\na.rs:2:y\nb.rs:3:z\n", 0);
        assert_eq!(h.lines, 3);
        assert_eq!(h.files, vec!["a.rs".to_string(), "b.rs".to_string()]);
        assert_eq!(
            hits_from_stdout("plain\n\n", 0).files,
            vec!["plain".to_string()]
        );
    }

    #[test]
    fn complete_carries_the_pending_fields() {
        let ev = cmd("rg -i foo bar")
            .unwrap()
            .complete(Some(GrepHits::default()));
        assert_eq!(ev.pattern, "foo");
        assert!(ev.ignore_case);
        assert!(ev.hits.is_some());
    }

    #[test]
    fn backslash_in_a_double_quoted_pattern_is_not_an_event() {
        assert!(cmd(r#"rg "\bfoo bar\b" src"#).is_none());
        assert!(cmd(r#"rg "\bretry\b|\bbackoff\b" src"#).is_none());
        // Single quotes keep the backslash, so the regex veto still sees it.
        let p = cmd(r"rg '\bfoo bar\b' src").unwrap();
        assert_eq!(p.pattern, r"\bfoo bar\b");
    }

    #[test]
    fn stdout_file_names_match_index_paths() {
        let h = hits_from_stdout("./src/a.rs:1:x\n./src/a.rs:2:y\nsrc/b.rs:3:z\n", 0);
        assert_eq!(
            h.files,
            vec!["src/a.rs".to_string(), "src/b.rs".to_string()]
        );
        // A single-file `grep -n` prints `LINE:text`: no file name.
        let h = hits_from_stdout("2:foo\n17:bar\n", 0);
        assert_eq!(h.lines, 2);
        assert!(h.files.is_empty());
        // An absolute path stays absolute (no root is known here).
        let h = hits_from_stdout("/proj/src/a.rs:1:x\n", 0);
        assert_eq!(h.files, vec!["/proj/src/a.rs".to_string()]);
    }

    #[test]
    fn a_later_stage_marks_the_command_like_a_pipe() {
        for tail in [" ; echo x", " && echo x", " || echo x"] {
            let c = format!("grep -rn \"a b\" src{tail}");
            assert!(cmd(&c).unwrap().stdout_not_matches, "{c}");
        }
        assert!(
            !cmd(r#"grep -rn "a;b && c" src"#)
                .unwrap()
                .stdout_not_matches
        );
        assert!(
            cmd(r#"cd src && grep -rn "a b" . | head"#)
                .unwrap()
                .stdout_not_matches
        );
        assert!(
            !cmd(r#"cd src && grep -rn "a b" ."#)
                .unwrap()
                .stdout_not_matches
        );
    }

    #[test]
    fn command_output_hits_are_unknown_unless_the_output_is_the_greps() {
        let out = Some("src/a.rs:1:x\nsrc/b.rs:2:y\n");
        let h = hits_from_command_output(out, Some(0), false).unwrap();
        assert_eq!((h.lines, h.files.len()), (2, 2));
        assert_eq!(hits_from_command_output(out, Some(0), true), None);
        assert_eq!(hits_from_command_output(None, Some(0), false), None);
        assert_eq!(hits_from_command_output(out, None, false), None);
        assert_eq!(hits_from_command_output(Some(""), Some(2), false), None);
        assert_eq!(hits_from_command_output(Some(""), Some(-1), false), None);
        // Exit 2 with output (an unreadable file among matches) keeps the lines it printed.
        assert_eq!(
            hits_from_command_output(out, Some(2), false).unwrap().lines,
            2
        );
        let zero = hits_from_command_output(Some(""), Some(1), false).unwrap();
        assert_eq!(zero.lines, 0);
    }

    #[test]
    fn a_stdout_that_is_not_match_lines_is_marked() {
        for c in [
            r#"grep -rq "a b" src"#,
            r#"grep -rn "a b" src > out.txt"#,
            r#"grep -rn "a b" src >> out.txt"#,
            r#"grep -rn "a b" src >out.txt"#,
            r#"grep -rn "a b" src &> out.txt"#,
            r#"grep -rn "a b" src 2>&1"#,
            r#"grep -rl "a b" src"#,
            r#"grep -rL "a b" src"#,
            r#"grep -rc "a b" src"#,
            r#"grep -rnc "a b" src"#,
            r#"grep --count -r "a b" src"#,
            r#"grep --quiet -r "a b" src"#,
            r#"grep --silent -r "a b" src"#,
            r#"grep --files-with-matches -r "a b" src"#,
            r#"grep --files-without-match -r "a b" src"#,
            r#"rg -q "a b" src"#,
            r#"rg -l "a b" src"#,
            r#"rg -c "a b" src"#,
            r#"rg --count-matches "a b" src"#,
            r#"rg --json "a b" src"#,
            r#"rg --files-without-match "a b" src"#,
        ] {
            assert!(cmd(c).unwrap().stdout_not_matches, "{c}");
        }
        for c in [
            r#"grep -rn "a b" src"#,
            r#"grep -rn "a b" src 2>/dev/null"#,
            r#"grep -rn "a b" src 2> err.txt"#,
            r#"rg -n "a b" src"#,
            // `-L` follows symlinks in ripgrep.
            r#"rg -L "a b" src"#,
        ] {
            assert!(!cmd(c).unwrap().stdout_not_matches, "{c}");
        }
    }

    #[test]
    fn exit_zero_with_no_output_is_unknown_not_zero_hits() {
        assert_eq!(hits_from_command_output(Some(""), Some(0), false), None);
        assert_eq!(
            hits_from_command_output(Some("\n  \n"), Some(0), false),
            None
        );
    }

    #[test]
    fn counting_a_large_output_is_not_quadratic_in_its_files() {
        // 200k lines over 20k distinct files: a linear scan of the files per line is ~4e9 steps.
        let out: String = (0..200_000)
            .map(|i| format!("src/dir/file_{}.rs:{}:fn x() {{}}\n", i % 20_000, i))
            .collect();
        // A linear pass over the same text, timed in this run. The load of the machine scales it and
        // the call under test alike, so the bound below holds on a loaded gate lane; an absolute
        // bound measured the load (7 to 10 s against 2 s on two cores shared with 128 busy loops).
        // Measured 2026-12-17: the call takes 1.0 to 1.4 times the pass, loaded or not; a scan of the
        // files per line takes 111 times (12.9 s against 116 ms). The bound sits between them.
        let reference_start = std::time::Instant::now();
        let distinct = out
            .lines()
            .map(|l| l.split(':').next().unwrap_or(l))
            .collect::<std::collections::HashSet<_>>()
            .len();
        let reference = reference_start
            .elapsed()
            .max(std::time::Duration::from_millis(1));
        assert_eq!(distinct, 20_000);
        let start = std::time::Instant::now();
        let h = hits_from_command_output(Some(&out), Some(0), false).unwrap();
        let took = start.elapsed();
        assert_eq!((h.lines, h.files.len()), (200_000, 20_000));
        assert_eq!(h.files[0], "src/dir/file_0.rs");
        assert_eq!(h.files[1], "src/dir/file_1.rs");
        assert!(
            took < reference * 20,
            "took {took:?} against a linear pass of {reference:?}"
        );
    }

    #[test]
    fn piped_is_set_by_a_depth_zero_pipe() {
        assert!(
            cmd(r#"grep -rn "a b" src | head -5"#)
                .unwrap()
                .stdout_not_matches
        );
        assert!(!cmd(r#"grep -rn "a b" src"#).unwrap().stdout_not_matches);
        assert!(!inp(json!({"pattern":"a b"})).stdout_not_matches);
    }

    #[test]
    fn a_flag_that_changes_the_line_shape_marks_the_stdout() {
        for c in [
            "grep -rh retry src",
            "grep -rn --no-filename 'a b' src",
            "grep -rZ 'a b' src",
            "grep -r --null 'a b' src",
            "rg --heading 'a b' src",
            "rg --stats 'a b' src",
            "rg -I 'a b' src",
            "rg --no-filename 'a b' src",
            "rg --null 'a b' src",
        ] {
            assert!(cmd(c).unwrap().stdout_not_matches, "{c}");
        }
        assert!(!cmd("grep -rn 'a b' src").unwrap().stdout_not_matches);
        assert!(!cmd("rg -n 'a b' src").unwrap().stdout_not_matches);
    }

    #[test]
    fn a_gnu_long_option_may_be_abbreviated_when_unambiguous() {
        for c in [
            "grep -r --files-with-match 'a b' src",
            "grep -r --coun 'a b' src",
            "grep -r --no-file 'a b' src",
        ] {
            assert!(cmd(c).unwrap().stdout_not_matches, "{c}");
        }
        // ambiguous (`--null`, `--null-data`) and unknown prefixes change nothing
        assert!(!cmd("grep -r --nul 'a b' src").unwrap().stdout_not_matches);
        // an abbreviated value flag still takes its value
        assert_eq!(cmd("grep -r --regex 'a b' src").unwrap().pattern, "a b");
        assert!(cmd("grep -r --fil pats src").is_some_and(|p| p.pattern == "pats"));
        // ripgrep takes no abbreviations
        assert!(!cmd("rg --coun 'a b' src").unwrap().stdout_not_matches);
    }

    #[test]
    fn a_pipe_alternates_only_where_the_dialect_says_so() {
        let alt = |c: &str| cmd(c).unwrap().pipe_alternates;
        assert!(alt("rg 'route|forward' src"));
        assert!(alt("grep -rE 'route|forward' src"));
        assert!(alt("grep -rP 'route|forward' src"));
        assert!(alt("egrep -r 'route|forward' src"));
        assert!(alt("grep -r -e route -e forward src"));
        assert!(
            !alt("grep -r 'route|forward' src"),
            "BRE: a bare | is literal"
        );
        assert!(!alt("grep -rF 'route|forward' src"));
        assert!(!alt("fgrep -r 'route|forward' src"));
        assert!(!alt("rg -F 'route|forward' src"));
        assert!(alt("grep -rE -e route -e forward src"));
        assert!(inp(json!({"pattern":"a|b"})).pipe_alternates);
    }

    #[test]
    fn a_literal_pipe_does_not_fire_as_an_alternation() {
        use crate::concept_search::detect::detect;
        let verdict = |c: &str| {
            let p = cmd(c).unwrap();
            detect(&p.complete(None))
        };
        assert!(verdict("grep -r 'route|forward' src").vetoed);
        assert_eq!(
            verdict("grep -rF 'route|forward' src").reason,
            "literal_pipe"
        );
        assert!(!verdict("rg 'route|forward' src").vetoed);
        assert!(!verdict("grep -rE 'route|forward' src").vetoed);
    }

    #[test]
    fn redirections_are_not_paths() {
        assert_eq!(
            cmd("rg 'retry backoff' 2>/dev/null").unwrap().scope,
            Scope::Project
        );
        assert_eq!(
            cmd("rg 'retry backoff' 2> err.txt src").unwrap().scope,
            Scope::Path("src".into())
        );
        assert_eq!(
            cmd("rg 'retry backoff' src >out.txt 2>&1").unwrap().scope,
            Scope::Path("src".into())
        );
        assert_eq!(
            cmd("grep -rn 'a b' . &>/dev/null").unwrap().scope,
            Scope::Project
        );
    }

    #[test]
    fn a_glued_semicolon_or_a_chain_ends_the_command() {
        assert_eq!(
            cmd("grep -rn 'a b' src; echo").unwrap().scope,
            Scope::Path("src".into())
        );
        assert_eq!(
            cmd("grep -rn 'a b' src && echo hi").unwrap().scope,
            Scope::Path("src".into())
        );
        // A `;` inside quotes belongs to the pattern.
        assert_eq!(cmd("grep -rn 'a; b' src").unwrap().pattern, "a; b");
    }

    #[test]
    fn flags_with_values_do_not_become_paths() {
        let p = cmd("grep -rn --exclude-dir=target --exclude-dir vendor foo src").unwrap();
        assert_eq!(
            (p.pattern.as_str(), p.scope.clone()),
            ("foo", Scope::Path("src".into()))
        );
        let p = cmd("rg --iglob '*.RS' foo").unwrap();
        assert_eq!(p.scope, Scope::Glob);
        let p = cmd("rg --color never --max-depth 3 foo src").unwrap();
        assert_eq!(
            (p.pattern.as_str(), p.scope.clone()),
            ("foo", Scope::Path("src".into()))
        );
        // `-r` takes a value in rg, and means recursive in grep.
        let p = cmd("rg -r X foo src").unwrap();
        assert_eq!(
            (p.pattern.as_str(), p.scope.clone()),
            ("foo", Scope::Path("src".into()))
        );
        assert!(cmd("grep -r foo").is_some());
        // Patterns from a file are not a keyword query.
        assert!(cmd("grep -rf pats.txt src").is_none());
        assert!(cmd("rg --file pats.txt src").is_none());
    }

    #[cfg(unix)]
    #[test]
    fn directories_outside_the_root_are_outside() {
        assert_eq!(
            cmd("cd /elsewhere && grep -rn 'a b' .").unwrap().scope,
            Scope::Outside
        );
        assert_eq!(
            cmd("cd /proj/sub && grep -rn 'a b' .").unwrap().scope,
            Scope::Project
        );
        assert_eq!(
            cmd("grep -rn 'a b' ../other").unwrap().scope,
            Scope::Outside
        );
        assert_eq!(cmd("rg 'a b' ..").unwrap().scope, Scope::Outside);
    }

    #[test]
    fn two_or_more_paths_are_the_project() {
        assert_eq!(cmd("grep -rn 'a b' src lib").unwrap().scope, Scope::Project);
        assert_eq!(
            cmd("grep -rn 'a b' src @cmd_1").unwrap().scope,
            Scope::Buffer
        );
    }
}
