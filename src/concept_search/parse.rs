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
    pub scope: Scope,
}

impl Pending {
    pub fn complete(self, hits: Option<GrepHits>) -> GrepEvent {
        GrepEvent {
            source: self.source,
            pattern: self.pattern,
            ignore_case: self.ignore_case,
            fixed_string: self.fixed_string,
            scope: self.scope,
            hits,
        }
    }
}

/// Scope of one search path: `@` buffer ref, absolute path outside the root,
/// otherwise the path (relative to the root when it lies under it); `.` is the project.
fn scope_of_path(path: &str, root: Option<&Path>) -> Scope {
    if path.starts_with('@') {
        return Scope::Buffer;
    }
    if path.is_empty() || path == "." {
        return Scope::Project;
    }
    let p = Path::new(path);
    if p.is_absolute() {
        if let Some(root) = root {
            return match p.strip_prefix(root) {
                Ok(rel) if rel.as_os_str().is_empty() => Scope::Project,
                Ok(rel) => Scope::Path(rel.to_string_lossy().into_owned()),
                Err(_) => Scope::Outside,
            };
        }
    }
    Scope::Path(path.to_string())
}

fn lenient_bool(v: Option<&Value>) -> bool {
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
        scope,
    })
}

/// Short flags whose value is the rest of the cluster, or the next word.
const SHORT_WITH_VALUE: &[char] = &['A', 'B', 'C', 'm', 'g', 't', 'e'];
/// Long flags that take a value (`--flag value` or `--flag=value`).
const LONG_WITH_VALUE: &[&str] = &[
    "--after-context",
    "--before-context",
    "--context",
    "--max-count",
    "--glob",
    "--include",
    "--exclude",
    "--type",
    "--regexp",
];

/// The pending grep of a shell command: `grep`, `egrep`, `fgrep` or `rg` as the first
/// stage of the pipeline (after one leading `cd <dir> &&`), else `None`.
pub fn pending_from_command(command: &str, root: Option<&Path>) -> Option<Pending> {
    let mut cmd = command.trim();
    if cmd.starts_with("cd ") {
        if let Some(i) = cmd.find("&&") {
            cmd = cmd[i + 2..].trim_start();
        }
    }
    let first_stage = match crate::tools::command_summary::unquoted_pipes(cmd)
        .into_iter()
        .find(|&(_, depth)| depth == 0)
    {
        Some((i, _)) => &cmd[..i],
        None => cmd,
    };
    let mut tokens = crate::platform::posix_tokenize(first_stage).ok()?;
    if let Some(i) = tokens
        .iter()
        .position(|t| matches!(t.as_str(), "&&" | "||" | ";"))
    {
        tokens.truncate(i);
    }
    let mut it = tokens.into_iter();
    let word = it.next()?;
    let name = word.rsplit('/').next().unwrap_or(&word);
    if !matches!(name, "grep" | "egrep" | "fgrep" | "rg") {
        return None;
    }
    let is_rg = name == "rg";

    let mut ignore_case = false;
    let mut fixed_string = name == "fgrep";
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
            match flag.as_str() {
                "--ignore-case" => ignore_case = true,
                "--fixed-strings" => fixed_string = true,
                "--recursive" | "--dereference-recursive" => recursive = true,
                f if LONG_WITH_VALUE.contains(&f) => {
                    let value = inline.or_else(|| it.next());
                    match f {
                        "--regexp" => e_patterns.extend(value),
                        "--glob" | "--include" => glob = true,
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
                match c {
                    'i' => ignore_case = true,
                    'F' => fixed_string = true,
                    'r' | 'R' => recursive = true,
                    c if SHORT_WITH_VALUE.contains(&c) => {
                        let rest: String = cluster[i..].iter().collect();
                        let value = if rest.is_empty() {
                            it.next()
                        } else {
                            Some(rest)
                        };
                        i = cluster.len();
                        match c {
                            'e' => e_patterns.extend(value),
                            'g' => glob = true,
                            _ => {}
                        }
                    }
                    _ => {}
                }
            }
        }
    }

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
    } else {
        paths
            .first()
            .map_or(Scope::Project, |p| scope_of_path(p, root))
    };
    Some(Pending {
        source: Source::RunCommand,
        pattern,
        ignore_case,
        fixed_string,
        scope,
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
/// non-empty line, the file being the text before the first `:`.
pub fn hits_from_stdout(stdout: &str, exit_code: i64) -> GrepHits {
    if exit_code == 1 {
        return GrepHits::default();
    }
    let mut hits = GrepHits::default();
    for line in stdout.lines().filter(|l| !l.is_empty()) {
        hits.lines += 1;
        let file = line.split(':').next().unwrap_or(line);
        if !hits.files.iter().any(|f| f == file) {
            hits.files.push(file.to_string());
        }
    }
    hits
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
}
