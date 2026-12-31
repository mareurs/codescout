//! Command type detection and smart output summarization.
//!
//! Detects whether a command is a test runner, a build tool, or something else,
//! then produces a structured summary appropriate for that command type.

use regex::Regex;
use serde_json::{json, Value};
use std::sync::OnceLock;

use crate::util::text::{elide_middle_escaped, json_escaped_len};

// ---------------------------------------------------------------------------
// Thresholds
// ---------------------------------------------------------------------------

/// Inline line cap for buffer-only queries (e.g. `grep/sed @cmd_xxx`).
/// Kept separate from the summarization threshold so "when to buffer" and "how much
/// to return from a buffer query" can be tuned independently.
// cap-class: RESULT_CAP command_summary.buffer_query_lines — probed
pub(crate) const BUFFER_QUERY_INLINE_CAP: usize = 100;

/// Number of lines to keep from the top in generic summaries.
const HEAD_LINES: usize = 20;

/// Number of lines to keep from the bottom in generic summaries.
const TAIL_LINES: usize = 10;

/// Lines of `stderr` carried inline in a summarized `test` / `build` envelope.
///
/// Deliberately the same number as `STDERR_BUDGET` in `run_command`'s
/// buffer-query branch (`run_command/output.rs`): that is the same question —
/// "how much stderr is worth inlining beside an elided stdout" — and two
/// independently-chosen answers to it would drift apart silently.
// cap-class: RESULT_CAP command_summary.stderr_tail_lines — probed
const STDERR_SUMMARY_LINE_BUDGET: usize = 20;

/// Byte ceiling on that same field, in JSON-ESCAPED bytes (a control character is 1 raw byte and 6
/// serialized; the bound that counted raw bytes let two 1,000 to 2,000 B fields of `\x01` take a
/// summary to ~24 KB, which `call_content` then buffered a second time). For the field's BODY: the
/// marker line above it is extra, and is accounted for when `fit_summary` shares the response.
///
/// A line budget alone does not bound a field, because a line has no length
/// bound: one 200 KB line satisfies `take(20)` and pushes the envelope past
/// `TOOL_OUTPUT_BUFFER_THRESHOLD`. That re-buffers the whole response and
/// replaces it with `format_run_command`'s one-line summary — which carries no
/// stderr — so an unbounded field hides the verdict one layer up instead of
/// delivering it, defeating the field's only purpose.
///
/// **This is the normal path for a workspace test run, not an edge case.**
/// `needs_summary` is `(stdout.len() + stderr.len()) / 4 > MAX_INLINE_TOKENS` —
/// it sums BOTH streams, and on any real `cargo test --workspace` the first term
/// settles it alone: measured 2026-09-14, one gate run buffered 831,766 B across
/// 10,263 lines, 83× the threshold. So this summarizer is entered on every such
/// run, including every green one, whatever the stderr size. A narrowly filtered
/// run (`--lib <name>`, ~4.5 KB) stays under and is returned inline with its
/// stderr intact — which is why the loss looked intermittent, and why the
/// `type: "test"` classification looked like the discriminator when the real
/// gate is combined output volume.
///
/// Sizing follows from that: the field is the routine rendering path for the
/// repo's most-run command, so it is bounded tightly rather than generously.
/// Raising the threshold instead would not work — the input is unbounded and
/// the threshold is not.
// cap-class: RESULT_CAP command_summary.stderr_tail_bytes — probed
const STDERR_SUMMARY_BYTE_BUDGET: usize = 2000;

/// Byte ceiling on each stream (`stdout`, `stderr`) of a [`summarize_generic`] envelope, in
/// JSON-ESCAPED bytes, marker included ([`elide_middle_escaped`]).
///
/// The same defect `STDERR_SUMMARY_BYTE_BUDGET` was written for, on the shape it did not
/// reach: `summarize_generic` bounded its streams by LINE count only, and a line has no
/// length bound. A command printing one 95 KB JSON document, or twenty-five 1 KB lines,
/// satisfied `HEAD_LINES + TAIL_LINES` and came back verbatim — so the "summary" was the
/// whole output, the response re-buffered under a `@tool_*` handle, and the caller got
/// `format_run_command`'s one-line `✓ exit 0  (query @cmd_…)` plus a `json_path="$.field"`
/// hint that no `read_file` route can honour (the payload is a string, not a field).
///
/// Kept equal to `STDERR_SUMMARY_BYTE_BUDGET` on purpose: both answer "how much of one
/// stream is worth inlining beside an elided remainder". Two streams at this ceiling stay
/// under `TOOL_OUTPUT_BUFFER_THRESHOLD` even when every byte JSON-escapes to two.
/// A literal rather than an alias, because the cap-marker gate reads the declaration.
// cap-class: RESULT_CAP command_summary.generic_field_bytes — probed
const GENERIC_FIELD_BYTE_BUDGET: usize = 2000;

/// Byte ceiling on the `failures` field of a `test` envelope and the `first_error` field of
/// a `build` envelope, in JSON-ESCAPED bytes, marker included.
///
/// The same defect as [`GENERIC_FIELD_BYTE_BUDGET`], on the two fields that one did not
/// reach. `extract_test_failures` returns the WHOLE failure section — no line bound, no byte
/// bound — and `extract_error_block` stops at a blank line, which is a structural bound and
/// not a size bound. A wide failure therefore pushed the envelope over
/// `TOOL_OUTPUT_BUFFER_THRESHOLD`, `call_content` re-buffered it under `@tool_*`, and the
/// failing text — the reason to read a red run — was left behind a handle whose
/// `json_path="$.field"` hint reaches nothing. Measured 2026-10-05: one 60 KB line in a
/// `failures:` block gave a 60,116 B `@tool_*` envelope.
///
/// Larger than the generic budget on purpose. Failure sections of 2–9 KB fit inline today
/// and are the useful middle of the range, so a 2,000 B cap would cut output that never
/// needed cutting. Sizing: this field sits beside at most one `stderr`
/// (`STDERR_SUMMARY_BYTE_BUDGET` 2,000 B plus its marker), so the worst raw envelope is
/// about 7,500 B, and it stays under the 10,000 B threshold unless JSON escaping inflates
/// the text by more than ~30%.
// cap-class: RESULT_CAP command_summary.failure_field_bytes — probed
const FAILURE_FIELD_BYTE_BUDGET: usize = 5000;

/// Leading token of the marker prefixed to a `stderr` field that was cut; defined in `util::text`.
/// The marker is for the reader only: whether a field was cut is told to the backstop by the
/// envelope's cut record (`crate::tools::record_cut`), never by this text, which a program can print.
pub(crate) use crate::util::text::STDERR_TAIL_MARKER;

/// Stands for the envelope's own `output_id` inside a summarized `stderr` field's remedy.
/// `summarize_stderr` cannot know the handle; `rebuild_buffered_summary` — which every
/// buffered envelope passes through, and which holds the id — replaces it. Chosen to read
/// sensibly if a caller ever renders the field without that pass.
pub(crate) const OUTPUT_ID_PLACEHOLDER: &str = "<output_id>";
/// How many bytes longer the real handle is than [`OUTPUT_ID_PLACEHOLDER`]: a `@cmd_` id is the
/// prefix and eight hex digits. A summarized `stderr` field is measured with the placeholder in it
/// and then grows by this much, once, when `rebuild_buffered_summary` swaps the handle in.
// cap-class: NOT_A_CAP — a length difference between two literals, derived, not a bound on output
const OUTPUT_ID_GROWTH: usize = "@cmd_00000000".len() - OUTPUT_ID_PLACEHOLDER.len();

/// Ceilings, in JSON-ESCAPED bytes, on the WHOLE text fields of a summary: `stdout` and `stderr` of a
/// generic summary, `stderr` of a test or build summary, and `detail` for `failures` / `first_error`.
/// `None` is the field's natural ceiling (`GENERIC_FIELD_BYTE_BUDGET`, `STDERR_SUMMARY_BYTE_BUDGET`,
/// `FAILURE_FIELD_BYTE_BUDGET`), which is what a summary of unremarkable text always gets.
///
/// The natural ceilings alone are not enough. Each is an answer to "how much of this stream is worth
/// inlining", and the sum of three of them plus the keys and the diagnostics a response carries can
/// still be over what the response may hold (`INLINE_MAX_RESPONSE_LEN`); and it is the escaped size
/// that counts, where a control character is 6 bytes. [`fit_summary`] measures what is left and
/// hands the fields a share of it, so the summary is cut ONCE, from the raw stream, with a marker
/// whose total is the stream's: never cut again afterwards.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct SummaryBudget {
    pub stdout: Option<usize>,
    pub stderr: Option<usize>,
    pub detail: Option<usize>,
}

/// A field's ceiling: its natural one, or the share it was given when that is smaller.
fn ceiling(natural: usize, share: Option<usize>) -> usize {
    share.map_or(natural, |s| s.min(natural))
}

/// Every summary field that holds free text; each maps to one [`SummaryBudget`] slot.
const SUMMARY_TEXT_FIELDS: [&str; 4] = ["stdout", "stderr", "failures", "first_error"];

/// Build the response for a summarized command so it stays INLINE: at most
/// `INLINE_MAX_RESPONSE_LEN` serialized bytes, the limit `call_content` enforces on the same value.
///
/// `render` returns the FINAL response for a budget (the summary with its handle, plus every key
/// attached after it), so what is measured here is what is returned. It is called once with the
/// natural ceilings; if that fits, that is the answer, byte for byte what it was before. Otherwise
/// the text fields are replaced by empty strings, the skeleton that remains is measured (keys,
/// counts, handle, diagnostics, and the cost of each text key itself), and what is left of the limit
/// is shared out among the fields by [`share_room`]. `render` is then called a second time, FROM THE
/// RAW STREAMS, with those shares: a field is never cut twice, so no marker misreports its total.
///
/// A response whose skeleton alone is over the limit comes back as built; the backstop in
/// `call_content` is for that.
pub(crate) fn fit_summary(render: impl Fn(&SummaryBudget) -> Value) -> Value {
    use crate::tools::{response_fits, response_room};
    // Measured as DELIVERED, without the cut record the summarizers attach: the backstop strips it,
    // so counting it here would cut text to make room for bytes the caller never receives.
    let natural = render(&SummaryBudget::default());
    if response_fits(&natural) {
        return natural;
    }
    let mut skeleton = natural.clone();
    let mut wanted: Vec<(&str, usize)> = Vec::new();
    for key in SUMMARY_TEXT_FIELDS {
        if let Some(Value::String(text)) = natural.get(key) {
            wanted.push((key, json_escaped_len(text)));
            skeleton[key] = json!("");
        }
    }
    let room = response_room(&skeleton);
    let mut budget = SummaryBudget::default();
    for (key, share) in share_room(&wanted, room) {
        match key {
            "stdout" => budget.stdout = Some(share),
            "stderr" => budget.stderr = Some(share),
            _ => budget.detail = Some(share),
        }
    }
    render(&budget)
}

/// Share `room` bytes among fields that want `wanted` each: a field that wants no more than an equal
/// share of what is left keeps all of it, and the rest split what remains equally. Returns a share
/// for the fields that must be cut and for no other, so a field that fits is not handed a number
/// that could cut it. Fields are visited smallest first, which is what lets the room a small field
/// leaves unused go to the large ones.
fn share_room<'a>(wanted: &[(&'a str, usize)], room: usize) -> Vec<(&'a str, usize)> {
    let mut by_size: Vec<(&str, usize)> = wanted.to_vec();
    by_size.sort_by_key(|&(_, want)| want);
    let mut left = room;
    for (i, &(_, want)) in by_size.iter().enumerate() {
        let equal = left / (by_size.len() - i);
        if want > equal {
            return by_size[i..].iter().map(|&(key, _)| (key, equal)).collect();
        }
        left -= want;
    }
    Vec::new()
}

// ---------------------------------------------------------------------------
// CommandType
// ---------------------------------------------------------------------------

/// Broad category of the command being run.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CommandType {
    Test,
    Build,
    Generic,
}

// ---------------------------------------------------------------------------
// Regex patterns (compiled once via OnceLock)
// ---------------------------------------------------------------------------

/// Defines a `fn $name() -> &'static Regex` backed by its own lazily-initialized
/// `OnceLock`. All five regex accessors below repeated this exact
/// static-cell/get_or_init/expect skeleton around a different pattern —
/// this macro is the single place that skeleton lives now.
macro_rules! cached_regex_fn {
    ($name:ident, $pattern:expr, $what:literal) => {
        fn $name() -> &'static Regex {
            static RE: OnceLock<Regex> = OnceLock::new();
            RE.get_or_init(|| Regex::new($pattern).expect($what))
        }
    };
}
cached_regex_fn!(
    test_re,
    r"(?x)
    (?:^|\s|/)
    (?:
        cargo\s+test
      | pytest
      | npm\s+test
      | npx\s+jest
      | jest
      | go\s+test
      | mvn\s+test
      | gradle\s+test
    )
    (?:\s|$)",
    "test regex"
);

cached_regex_fn!(
    build_re,
    r"(?x)
    (?:^|\s|/)
    (?:
        cargo\s+(?:build|clippy|check)
      | npm\s+run\s+build
      | make(?:\s|$)
      | tsc(?:\s|$)
      | gcc(?:\s|$)
      | g\+\+(?:\s|$)
      | clang(?:\s|$)
      | javac(?:\s|$)
      | go\s+build
    )",
    "build regex"
);

cached_regex_fn!(
    cargo_test_result_re,
    r"(\d+)\s+passed;\s+(\d+)\s+failed;\s+(\d+)\s+ignored",
    "cargo test regex"
);

cached_regex_fn!(rust_error_code_re, r"^error\[E\d+\]", "rust error regex");

cached_regex_fn!(warning_re, r"^warning(\[.+\])?:", "warning regex");

// ---------------------------------------------------------------------------
// Public API
// ---------------------------------------------------------------------------

/// Classify a command string into Test, Build, or Generic.
pub fn detect_command_type(command: &str) -> CommandType {
    // Test takes priority over build (e.g. "cargo test" is Test, not Build).
    if test_re().is_match(command) {
        CommandType::Test
    } else if build_re().is_match(command) {
        CommandType::Build
    } else {
        CommandType::Generic
    }
}

/// Byte offsets of every unquoted `|` that joins two pipeline stages, in order, each with its
/// NESTING DEPTH. Quote-aware (single, double, backslash); `||` is not a pipe. Depth counts what
/// the shell nests a pipe inside: parentheses (so `( )`, `$( )`, `$(( ))`, `<( )` and `>( )`), a
/// backtick substitution, and a `{ … }` group. A pipe at depth 0 is a stage of the command's own
/// pipeline; one at depth > 0 belongs to a subshell or substitution, and splicing a `tee` and a
/// `{` group at it breaks the nesting (`(seq 1 5 | tee cap | { grep 2) | head`). Depth saturates at
/// 0 on a stray closer, so an unbalanced `)` cannot hide a later depth-0 pipe by going negative.
/// Shared by [`detect_terminal_filter`] and [`tee_splice_point`] so there is one scanner.
pub(crate) fn unquoted_pipes(cmd: &str) -> Vec<(usize, usize)> {
    let mut pipes = Vec::new();
    let mut in_single = false;
    let mut in_double = false;
    let mut in_backtick = false;
    let mut escape_next = false;
    let mut nesting = 0usize;

    for (i, ch) in cmd.char_indices() {
        if escape_next {
            escape_next = false;
            continue;
        }
        match ch {
            '\\' if !in_single => escape_next = true,
            '\'' if !in_double => in_single = !in_single,
            '"' if !in_single => in_double = !in_double,
            '`' if !in_single && !in_double => in_backtick = !in_backtick,
            '(' | '{' if !in_single && !in_double => nesting += 1,
            ')' | '}' if !in_single && !in_double => nesting = nesting.saturating_sub(1),
            '|' if !in_single && !in_double => {
                // Skip `||` (logical OR) — not a pipeline pipe.
                let next_char = cmd[i + 1..].chars().next();
                let prev_char = if i > 0 { cmd[..i].chars().last() } else { None };
                if next_char != Some('|') && prev_char != Some('|') {
                    pipes.push((i, nesting + usize::from(in_backtick)));
                }
            }
            _ => {}
        }
    }
    pipes
}

/// The commands a pipeline may end in for `run_command` to capture its unfiltered stream
/// ([`detect_terminal_filter`]), and the only commands a filter may be made of for the timeout path
/// to run it again over that capture ([`filter_is_replayable`]).
const TERMINAL_FILTERS: &[&str] = &[
    "grep", "egrep", "fgrep", "rg", "head", "tail", "sed", "awk", "cut", "wc", "sort", "uniq", "tr",
];

/// What one terminal filter may be given for the timeout path to run it again (R23): an ALLOWLIST,
/// because a deny-list cannot be complete. GNU `getopt_long` accepts any unambiguous prefix of a
/// long option, so `sort --out=f` is `--output=f`, and a check for the spelled-out name misses it.
/// Only the exact spellings below are accepted; anything else is "not known to be pure".
struct PureFlags {
    /// The command, by bare name.
    name: &'static str,
    /// Short flags that take no value. A cluster (`-nv`) passes when each letter does.
    short: &'static str,
    /// Short flags that take a value, attached (`-m5`) or as the next word (`-m 5`).
    short_value: &'static str,
    /// Long options, each the WHOLE word as spelled (`--color=never`).
    long: &'static [&'static str],
    /// `-NUM` (all digits) is a count: grep's context, head's and tail's line count.
    numeric: bool,
    /// The value flag that supplies the pattern or script (`-e`): once given, no operand is.
    pattern_flag: Option<char>,
    /// Most non-option words: grep's pattern, sed's script, tr's sets. Any other names a file.
    max_operands: usize,
    /// `-e` values and operands are sed scripts and must pass [`sed_script_is_pure`].
    sed_script: bool,
}

const GREP_LONG: &[&str] = &[
    "--color=never",
    "--color=auto",
    "--color=always",
    "--line-buffered",
    "--ignore-case",
    "--invert-match",
    "--count",
    "--only-matching",
    "--extended-regexp",
    "--fixed-strings",
    "--word-regexp",
    "--line-regexp",
];

const GREP_FLAGS: PureFlags = PureFlags {
    name: "grep",
    short: "ivnocwxEFPahHsq",
    short_value: "mABCe",
    long: GREP_LONG,
    numeric: true,
    pattern_flag: Some('e'),
    max_operands: 1,
    sed_script: false,
};

/// Every terminal filter but `awk` (a programming language, never replayable), with what it may be
/// given. Narrower than each tool's manual on purpose: a missing flag costs a replay, a wrong one
/// writes a file.
const PURE_FILTERS: &[PureFlags] = &[
    GREP_FLAGS,
    PureFlags {
        name: "egrep",
        ..GREP_FLAGS
    },
    PureFlags {
        name: "fgrep",
        ..GREP_FLAGS
    },
    PureFlags {
        name: "rg",
        short: "ivnNocwxFSs",
        short_value: "mABCe",
        long: &[
            "--no-filename",
            "--no-line-number",
            "--color=never",
            "--color=auto",
            "--color=always",
        ],
        numeric: false,
        pattern_flag: Some('e'),
        max_operands: 1,
        sed_script: false,
    },
    PureFlags {
        name: "head",
        short: "q",
        short_value: "nc",
        long: &[],
        numeric: true,
        pattern_flag: None,
        max_operands: 0,
        sed_script: false,
    },
    PureFlags {
        name: "tail",
        short: "q",
        short_value: "nc",
        long: &[],
        numeric: true,
        pattern_flag: None,
        max_operands: 0,
        sed_script: false,
    },
    PureFlags {
        name: "sort",
        short: "nrufbdghVs",
        short_value: "kt",
        long: &[],
        numeric: false,
        pattern_flag: None,
        max_operands: 0,
        sed_script: false,
    },
    PureFlags {
        name: "uniq",
        short: "cdui",
        short_value: "fsw",
        long: &[],
        numeric: false,
        pattern_flag: None,
        max_operands: 0,
        sed_script: false,
    },
    PureFlags {
        name: "cut",
        short: "s",
        short_value: "dfcb",
        long: &["--complement"],
        numeric: false,
        pattern_flag: None,
        max_operands: 0,
        sed_script: false,
    },
    PureFlags {
        name: "wc",
        short: "lwcmL",
        short_value: "",
        long: &[],
        numeric: false,
        pattern_flag: None,
        max_operands: 0,
        sed_script: false,
    },
    PureFlags {
        name: "tr",
        short: "dscC",
        short_value: "",
        long: &[],
        numeric: false,
        pattern_flag: None,
        max_operands: 2,
        sed_script: false,
    },
    PureFlags {
        name: "sed",
        short: "nErs",
        short_value: "e",
        long: &[],
        numeric: false,
        pattern_flag: Some('e'),
        max_operands: 1,
        sed_script: true,
    },
];

/// The command a pipeline stage runs ([`crate::util::path_security::stage_command`], so the capture
/// and the IL-3 gate see the same filter behind `env` or `LC_ALL=C`), with any path prefix stripped:
/// `/usr/bin/grep` is `grep`.
fn stage_command_name(stage: &str) -> String {
    let words = crate::util::path_security::stage_command(stage);
    let token = words.first().map_or("", String::as_str);
    token.rsplit('/').next().unwrap_or(token).to_string()
}

/// Returns the byte offset of the `|` pipe character that separates a command
/// from a terminal filter stage (one of [`TERMINAL_FILTERS`]).
///
/// Returns `None` if the command has no pipe, or if the last pipe stage is not
/// a known terminal filter. Pipe characters inside quoted strings are ignored.
pub fn detect_terminal_filter(cmd: &str) -> Option<usize> {
    let (pipe_pos, _depth) = *unquoted_pipes(cmd).last()?;
    TERMINAL_FILTERS
        .contains(&stage_command_name(&cmd[pipe_pos + 1..]).as_str())
        .then_some(pipe_pos)
}

/// Where to splice the unfiltered-output `tee` into `cmd`, or `None` when the command cannot be
/// captured and must run UNTOUCHED. [`plan_tee_splice`] is the ONE function that decides it, and this
/// returns its pipe offset: `inject_tee_in` splices from the plan and `run_command`'s foreground
/// refusal asks whether this returns `Some`, so the splice and the refusal cannot disagree. `cmd` is the command text as it will run; heredoc
/// bodies and comment words are masked here for the structural scan only
/// ([`crate::util::path_security::mask_shell_data`] keeps every offset).
///
/// The offset is the `|` that starts the filter group, and the capture is the stream that enters
/// it, so it must be the producer's own stdout. `Some` only when ALL of these hold:
///
/// 1. `cmd` holds no buffer ref: `resolve_refs` may then mark the call `buffer_only`, which turns
///    the capture off, so a command that mentions one is never promised a capture;
/// 2. the last stage of the whole text is a terminal filter ([`detect_terminal_filter`]), and that
///    last pipe is at nesting depth 0;
/// 3. the pipe chosen is the FIRST unquoted `|` at depth 0 (see [`unquoted_pipes`]: parentheses,
///    `$( )`, `<( )`, backticks and `{ }` groups nest), so the splice does not land inside a
///    subshell or substitution;
/// 4. the text after the chosen pipe is one pipeline
///    ([`crate::util::path_security::is_one_pipeline`]): the group holds exactly the rest of that
///    pipeline, and nothing after a `;` / `&&` / newline;
/// 5. the chosen pipe is not `|&` (stderr is piped too, and the command is left untouched);
/// 6. the shell PARSES both `cmd` and the spliced text ([`splice_tee`] with a dummy path: the
///    producer-wrapped shape first, the plain shape when only that one parses). The
///    scan above is not a shell parser (a `|` in a double-quoted string inside a `$( )`, a stray
///    `}` or `)` in a group each fool it), and a splice the shell rejects turns a working command
///    into a syntax error, so this is the backstop for that whole class. The check runs
///    `set -n` + the text through the platform shell, which parses and executes nothing, and only
///    when conditions 1 to 5 hold.
///
/// There is no fallback to another pipe. When a condition fails the command runs as the caller
/// wrote it, with no capture, because a capture of a different segment's stream would leave the
/// trimmed producer's output lost while the response offered a handle to something else.
pub fn tee_splice_point(cmd: &str) -> Option<usize> {
    plan_tee_splice(cmd).map(|plan| plan.pipe_pos)
}

/// How [`tee_splice_point`] decided to capture a command.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct SplicePlan {
    /// The `|` that starts the filter group: what [`tee_splice_point`] returns.
    pub(crate) pipe_pos: usize,
    /// Where the command that writes to that pipe begins, `Some` when it can be wrapped in a group
    /// that records its exit status ([`ProducerStatus`]): it is a plain command
    /// ([`crate::util::path_security::producer_command_start`]) AND the shell parses the wrapped
    /// text. `None` leaves the producer as written, and the response carries no `producer_exit_code`.
    pub(crate) producer_start: Option<usize>,
}

/// The decision behind [`tee_splice_point`]: see there for the conditions that make it `Some`. It adds
/// where the producer command starts, for the status wrapper. A wrapper the shell rejects (a compound
/// command such as `if … fi | head`) is dropped and the plain splice kept: the status is a bonus and
/// must never turn a capturable command into an uncaptured one.
pub(crate) fn plan_tee_splice(cmd: &str) -> Option<SplicePlan> {
    if crate::util::path_security::contains_buffer_ref(cmd) {
        return None;
    }
    let masked = crate::util::path_security::mask_shell_data(cmd);
    let pipes = unquoted_pipes(&masked);
    let &(_, last_depth) = pipes.last()?;
    detect_terminal_filter(&masked)?;
    if last_depth != 0 {
        return None;
    }
    let &(first, _) = pipes.iter().find(|&&(_, depth)| depth == 0)?;
    let rest = masked[first + 1..].trim_end();
    if rest.starts_with('&') || !crate::util::path_security::is_one_pipeline(rest) {
        return None;
    }
    // The structural candidate exists; ask the shell whether it is real. The splice is checked with
    // the same shape the real one has, so a parse failure here is the one the command would hit.
    if !shell_parses(cmd) {
        return None;
    }
    if let Some(start) = crate::util::path_security::producer_command_start(&masked[..first]) {
        let producer = ProducerStatus {
            start,
            path: "/dev/null",
        };
        if shell_parses(&splice_tee(
            cmd,
            first,
            "/dev/null",
            0,
            AfterFilter::Drain(0),
            Some(producer),
        )) {
            return Some(SplicePlan {
                pipe_pos: first,
                producer_start: Some(start),
            });
        }
    }
    shell_parses(&splice_tee(
        cmd,
        first,
        "/dev/null",
        0,
        AfterFilter::Drain(0),
        None,
    ))
    .then_some(SplicePlan {
        pipe_pos: first,
        producer_start: None,
    })
}

/// The first line of an [`AfterFilter::StopTee`] record, which the server writes before the command
/// runs. The file then holds disk space for the short lines after it, so they fit when the temp disk
/// fills up (measured on a tmpfs; a copy-on-write file system can need a new block for them). Where
/// even this line does not fit, no capture is taken.
pub(crate) const TEE_RECORD_HEAD: &str = "tee\n";

/// What the filter side of a [`splice_tee`] does once the filter exits.
#[derive(Clone, Copy, Debug)]
pub(crate) enum AfterFilter<'a> {
    /// Read up to this many bytes the filter left unread, so `tee` copies a finite stream to its
    /// end: an early-exit filter (`head -N`) still leaves the whole stream in the capture. The
    /// foreground passes the store limit; its timeout ends a drain behind a slow endless producer.
    Drain(usize),
    /// Stop `tee` through this file, its record. A background job has no timeout, and a
    /// reader of the producer's pipe keeps a quiet producer that polls its stdout
    /// (`tail -f log | grep -m1 ready`) alive after the filter ends; stopped, `tee` frees it as the
    /// plain pipeline would.
    ///
    /// Both sides append lines to the record after [`TEE_RECORD_HEAD`], so they agree on their order:
    /// the `tee` stage its pid
    /// and, when `tee` exits 0, which is after it copied the whole stream, `end`; the filter side
    /// `stop`. A `stop` before the pid tells the stage not to start `tee`; after it, the filter side
    /// kills the pid. Without `end` nothing shows that the capture is whole
    /// (`output::read_tee_stop`). The success of that `kill` shows nothing either: it also succeeds
    /// on a `tee` that has ended and that its shell has not waited for yet.
    StopTee(&'a str),
}

/// `cmd` with the unfiltered-output capture spliced in at `pipe_pos` (the `|` that
/// [`tee_splice_point`] returned):
/// `A | ( trap '' XFSZ; ulimit -f <N> 2>/dev/null; exec tee '<tee_path>' 2>/dev/null ) | { B` + a
/// newline + `s=$?; <after>; exit $s; }`, with `N` =
/// [`capture_file_blocks`]`(store_limit)`. The ONE place that builds the shape, for the real splice
/// (`inject_tee_in`) and for the parse check in [`tee_splice_point`], so what is checked is what
/// runs. The newline before `s=$?` (not `;`) is load-bearing: a trailing `# comment` in the filter
/// would otherwise swallow the closing brace.
///
/// `after` is what the group does once the filter exits ([`AfterFilter`]). With
/// [`AfterFilter::StopTee`] the `tee` stage is `exec 2>/dev/null; sh -c '<record $$; exec tee unless
/// `stop` came first>' … && echo end >> '<record>'` in place of `exec tee`, with stderr
/// closed because a shell such as dash reports the stopped `tee` there (`Terminated`). The step
/// after the filter is then the group's EXIT trap and not text after `s=$?`: under the caller's
/// `set -e` a filter that fails leaves the group before that text. The trap also runs when the
/// server signals a timed-out command, and must not make the record again once the server removed it.
///
/// With `producer`, `A` is `<head>{ <command>; s=$?; echo $s >| '<path>'; exit $s; }` ([`ProducerStatus`]): the shell
/// then records the producer's exit status, which a pipeline otherwise loses to its last stage.
///
/// The `tee` runs under `ulimit -f`, so the capture FILE stops a little over `store_limit` for
/// EVERY filter, while `tee` keeps copying the whole stream to the filter: past the bound its
/// writes to the file fail with EFBIG, `trap '' XFSZ` (inherited through `exec`) keeps the signal
/// from killing it, and its `2>/dev/null` keeps the complaint out of the command's stderr. Before
/// this a whole-stream filter (`git log --all -p | grep x`, 268 MB measured) filled the capture
/// file, on a tmpfs `/tmp` that is RAM. A shell where `ulimit -f` fails (the `2>/dev/null` hides
/// it) leaves the file unbounded and the command working; `read_capture`'s read bound covers that.
pub(crate) fn splice_tee(
    cmd: &str,
    pipe_pos: usize,
    tee_path: &str,
    store_limit: usize,
    after: AfterFilter<'_>,
    producer: Option<ProducerStatus<'_>>,
) -> String {
    let before = cmd[..pipe_pos].trim_end();
    // The producer wrapped to record its status, when asked and when the offset falls on a character
    // boundary of the text it was computed from; otherwise the producer as written.
    let producer_side = match producer
        .and_then(|p| Some((before.get(..p.start)?, before.get(p.start..)?, p.path)))
    {
        Some((head, command, path)) => {
            format!("{head}{{ {command}; s=$?; echo $s >| '{path}'; exit $s; }}")
        }
        None => before.to_string(),
    };
    let (tee, trap, after) = match after {
        AfterFilter::Drain(limit) => (
            format!("exec tee '{tee_path}' 2>/dev/null"),
            String::new(),
            format!("head -c {limit} >/dev/null; "),
        ),
        AfterFilter::StopTee(record) => (
            format!(
                "exec 2>/dev/null; sh -c 'echo $$ >> \"$0\"; {{ read -r head; read -r first; }} < \"$0\"; \
                 [ \"$first\" = stop ] && exit 1; exec tee \"$1\"' '{record}' '{tee_path}' \
                 && echo end >> '{record}'"
            ),
            // `|| :`: nothing to stop is no failure, also under the caller's `set -e`. KILL: `tee`
            // inherits a caller's `trap '' TERM`, and KILL loses no more of the capture than TERM.
            format!(
                "trap '{{ [ -f \"{record}\" ] && echo stop >> \"{record}\"; grep -q end \"{record}\" || \
                 kill -KILL $(sed -n 2p \"{record}\"); }} >/dev/null 2>&1 || :' EXIT; "
            ),
            String::new(),
        ),
    };
    format!(
        "{} | ( trap '' XFSZ; ulimit -f {} 2>/dev/null; {} ) | {{ {}{}\ns=$?; {}exit $s; }}",
        producer_side,
        capture_file_blocks(store_limit),
        tee,
        trap,
        cmd[pipe_pos + 1..].trim_start(),
        after
    )
}

/// Where the producer's exit status goes: [`splice_tee`] wraps the command that writes to the first
/// pipe, which starts at byte `start` of the text before the pipe, as `{ <command>; s=$?; echo $s >|
/// '<path>'; exit $s; }`. The group is the producer's own stage of the pipeline and leaves with the
/// command's own status, so only the status is recorded: the command runs where and with what it did
/// before, and the pipeline's exit status is still the shell's own (the filter's, or under the
/// caller's `set -o pipefail` the last failure). A bare `echo` last would make the group's status 0
/// and hide the producer's failure from `pipefail`. `>|` writes the file the caller's `set -C` would
/// otherwise refuse to overwrite.
pub(crate) struct ProducerStatus<'a> {
    /// Byte offset in the trimmed text before the pipe where the producer command begins
    /// ([`crate::util::path_security::producer_command_start`]).
    pub(crate) start: usize,
    /// The file the status is written to: a path [`super::run_command`] created and vetted, quoted here.
    pub(crate) path: &'a str,
}

/// The headroom over the store limit the capture file may grow to (see [`capture_file_blocks`]):
/// enough that a capture cut by the file bound is always over the store limit, so the handle is
/// marked `unfiltered_truncated`, and small next to the limit itself.
// cap-class: NOT_A_CAP — slack over CAPTURE_STORE_LIMIT_BYTES: a capture cut at the file bound is always over the store limit, so the caller meets the store cut and its `unfiltered_truncated`
pub(crate) const CAPTURE_FILE_HEADROOM_BYTES: usize = 64 * 1024;

/// The `ulimit -f` value [`splice_tee`] sets for a store limit of `store_limit` bytes:
/// `ceil((store_limit + CAPTURE_FILE_HEADROOM_BYTES) / 512)`. POSIX counts `ulimit -f` in 512-byte
/// blocks (dash, and bash as `sh`), so the file stops at `N * 512` bytes; a bash outside POSIX
/// mode counts 1024-byte units, which doubles the bound (about 8 MiB): still bounded and still over
/// the store limit.
pub(crate) const fn capture_file_blocks(store_limit: usize) -> usize {
    (store_limit + CAPTURE_FILE_HEADROOM_BYTES).div_ceil(512)
}

/// Whether the filter of a timed-out command may be run AGAIN, alone, over its partial capture:
/// `Ok` only when the replay can neither see a different context nor repeat a side effect. `Err`
/// names the rule that failed; the timeout path reports it as `filter_not_run` and runs nothing.
///
/// `prefix` is the command text before the spliced pipe (the producer side) and `filter` the text
/// after it (`TeeInjection::filter`). In the original run the filter group sits in the SAME shell
/// script as the producer side; the replay runs `filter` by itself in the same directory. So:
///
/// 1. `prefix` is one pipeline ([`crate::util::path_security::is_one_pipeline`]): a `cd`, a `;`,
///    `&&` or `||` list, or a `P=…;` assignment there can change what the filter reads or expands
///    (`P=77; seq 1 9 | grep "$P"`), and none of it exists in the replay;
/// 2. `filter` has no `$`, backtick, `>` or `<` (an expansion, substitution or redirection), and
///    does not name `system`, `getline`, `--in-place` or `--output` (defense in depth: rule 4 is
///    what decides);
/// 3. EVERY stage of `filter` ([`pipeline_stages`]) is one of
///    [`TERMINAL_FILTERS`], behind no prefix but one of [`prefix_is_replayable`] and named BARE (`./sort` or `/usr/bin/grep` may be any program): only the
///    last stage had to be one for the capture, and a middle `xargs curl -X POST` would run again;
/// 4. every option of every stage is in that command's ALLOWLIST ([`PURE_FILTERS`]), spelled
///    exactly, with no operand beyond the pattern, script or sets it reads: a deny-list missed
///    `sort --out=f` (getopt_long takes `--out` for `--output`). `awk` has no entry: it is a
///    programming language (`system()`, `getline`, redirection, gawk's `-d`/`-p`/`-o` writers).
///
/// Conservative by design: an `Err` costs the caller the filtered view of the partial capture (the
/// handle is still returned); a wrong `Ok` returns another command's result or repeats its effects.
pub(crate) fn filter_is_replayable(prefix: &str, filter: &str) -> Result<(), String> {
    use crate::util::path_security::is_one_pipeline;
    const PREFIX_IS_A_LIST: &str = "the command before the first pipe is not one pipeline, and a \
         `cd`, `;`, `&&`, `||` or assignment there sets context the filter would not have alone";
    const EXPANDS_OR_REDIRECTS: &str = "the filter contains `$`, a backtick, `>` or `<`: an \
         expansion or redirection that would not run the same way alone";
    const NAMES_AN_EFFECT: &str = "the filter names `system`, `getline`, `--in-place` or \
         `--output`, which can run a command or write a file";
    if !is_one_pipeline(prefix) {
        return Err(PREFIX_IS_A_LIST.into());
    }
    if !is_one_pipeline(filter) {
        return Err("the filter is not one pipeline".into());
    }
    if filter.contains(['$', '`', '>', '<']) {
        return Err(EXPANDS_OR_REDIRECTS.into());
    }
    if ["system", "getline", "--in-place", "--output"]
        .iter()
        .any(|word| filter.contains(word))
    {
        return Err(NAMES_AN_EFFECT.into());
    }
    for stage in pipeline_stages(filter) {
        crate::platform::posix_tokenize(stage)
            .map_err(|_| "a filter stage could not be split into words".to_string())?;
        let (prefix, command) = crate::util::path_security::split_stage(stage);
        let Some((head, args)) = command.split_first() else {
            return Err("the filter has an empty stage".into());
        };
        stage_is_replayable(head, args)?;
        if !prefix_is_replayable(&prefix) {
            return Err(format!(
                "the words before the filter `{head}` (`{}`) are not known to be pure",
                prefix.join(" ")
            ));
        }
    }
    Ok(())
}

/// The stages of one pipeline, split at its depth-0 pipes ([`unquoted_pipes`]).
fn pipeline_stages(pipeline: &str) -> Vec<&str> {
    let mut stages = Vec::new();
    let mut start = 0;
    for (pos, depth) in unquoted_pipes(pipeline) {
        if depth == 0 {
            stages.push(&pipeline[start..pos]);
            start = pos + 1;
        }
    }
    stages.push(&pipeline[start..]);
    stages
}

/// Whether the filter group ends its producer when it ends, as the shell does, see `inject_tee_in`:
/// a stage runs behind `timeout`, so the caller limits its time, or the last one runs behind any
/// prefix. Not every such prefix is replayable, so a drain to the timeout could lose the output.
pub(crate) fn filter_ends_its_producer(filter: &str) -> bool {
    let prefixes: Vec<Vec<String>> = pipeline_stages(filter)
        .into_iter()
        .map(|stage| crate::util::path_security::split_stage(stage).0)
        .collect();
    prefixes.last().is_some_and(|prefix| !prefix.is_empty())
        || prefixes.iter().flatten().any(|word| word == "timeout")
}

/// Whether the words before a filter only set its locale or how it runs. Another assignment can load
/// code or a configuration (`PATH`, `LD_PRELOAD`, `RIPGREP_CONFIG_PATH`), `env -S` runs its value,
/// `time -o` writes a file and `sudo` can ask for a password.
fn prefix_is_replayable(prefix: &[String]) -> bool {
    let mut wrapper = "";
    prefix.iter().all(|word| match word.as_str() {
        "env" | "nice" | "nohup" | "timeout" | "stdbuf" | "ionice" => {
            wrapper = word;
            true
        }
        "sudo" | "doas" | "time" | "command" => false,
        _ if word.starts_with("LC_") || word.starts_with("LANG") => true,
        // The options of a wrapper other than `env`, and the duration of `timeout`.
        _ => !matches!(wrapper, "" | "env") && (word.starts_with('-') || !word.contains('=')),
    })
}

/// Rules 3 and 4 of [`filter_is_replayable`] for one stage: `head` is its command word as written,
/// `args` the words after it.
fn stage_is_replayable(head: &str, args: &[String]) -> Result<(), String> {
    const NOT_A_TERMINAL_FILTER: &str = "a filter stage is not one of the terminal filters \
         (grep, egrep, fgrep, rg, head, tail, sed, awk, cut, wc, sort, uniq, tr), and running it \
         again could repeat what it does";
    if head.contains('/') {
        return Err(format!(
            "the filter stage `{head}` is path-qualified, so it may be a different program than \
             the command it is named for"
        ));
    }
    if head == "awk" {
        return Err("awk is a programming language and cannot be shown to be pure".into());
    }
    let Some(spec) = PURE_FILTERS.iter().find(|entry| entry.name == head) else {
        return Err(NOT_A_TERMINAL_FILTER.into());
    };
    let not_pure = |flag: &str| format!("flag `{flag}` of `{head}` is not known to be pure");
    let script = |text: &str| {
        if !spec.sed_script || sed_script_is_pure(text) {
            Ok(())
        } else {
            Err(format!(
                "the sed script `{text}` has a `w`, `W`, `e`, `r` or `R`, a command that can \
                 write, run or read a file"
            ))
        }
    };
    let (mut operands, mut pattern_given, mut options_done) = (0usize, false, false);
    let mut words = args.iter();
    while let Some(arg) = words.next() {
        if options_done || arg == "-" || !arg.starts_with('-') {
            script(arg)?;
            operands += 1;
            continue;
        }
        if arg == "--" {
            options_done = true;
            continue;
        }
        if arg.starts_with("--") {
            if !spec.long.contains(&arg.as_str()) {
                return Err(not_pure(arg));
            }
            continue;
        }
        let cluster = &arg[1..];
        if spec.numeric && cluster.bytes().all(|b| b.is_ascii_digit()) {
            continue;
        }
        for (at, letter) in cluster.char_indices() {
            if spec.short_value.contains(letter) {
                let attached = &cluster[at + letter.len_utf8()..];
                let value = if attached.is_empty() {
                    words
                        .next()
                        .ok_or_else(|| format!("flag `-{letter}` of `{head}` has no value"))?
                        .as_str()
                } else {
                    attached
                };
                if spec.pattern_flag == Some(letter) {
                    pattern_given = true;
                    script(value)?;
                }
                break;
            }
            if !spec.short.contains(letter) {
                return Err(not_pure(arg));
            }
        }
    }
    let allowed = if pattern_given { 0 } else { spec.max_operands };
    if operands > allowed {
        return Err(format!(
            "`{head}` has an operand beyond the {allowed} it reads from its input, and an operand \
             names a file it would read or write"
        ));
    }
    Ok(())
}

/// A sed script with none of `w`, `W`, `e`, `r` or `R`: the commands (and `s///` flags) that write
/// a file, run a command, or read another file. Refused by LETTER, anywhere in the script, not at
/// command positions: telling a command letter from one inside a regex or replacement needs a sed
/// parser, and a false refusal only costs a replay.
fn sed_script_is_pure(script: &str) -> bool {
    !script.contains(['w', 'W', 'e', 'r', 'R'])
}

/// Whether the shell accepts `text` as a syntactically valid command, WITHOUT running it: the
/// platform shell ([`crate::platform::shell_command_configured`], `sh` on Unix and Git Bash on
/// Windows) is given `set -n` and a newline before `text`, so it reads and parses every line and
/// executes none (`touch f | tee x` creates no `f`). A shell that cannot be started counts as "does
/// not parse": nothing would run the command either, and a capture is never worth a guess.
///
/// The platform builder returns a `tokio` command, which cannot be waited on from this sync
/// function, so its program, arguments and environment are copied into a `std` one. That is the
/// whole of what the builders set on Windows; on Unix the process group and `SIGPIPE` reset they
/// add do not matter to a parse.
fn shell_parses(text: &str) -> bool {
    let configured = crate::platform::shell_command_configured(&format!("set -n\n{text}"));
    let configured = configured.as_std();
    let mut probe = std::process::Command::new(configured.get_program());
    probe.args(configured.get_args());
    for (key, value) in configured.get_envs() {
        match value {
            Some(value) => probe.env(key, value),
            None => probe.env_remove(key),
        };
    }
    probe
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .is_ok_and(|status| status.success())
}

/// Returns `true` when the combined output is large enough to benefit from
/// summarization rather than raw output.
pub fn needs_summary(stdout: &str, stderr: &str) -> bool {
    inline_response_exceeds_limit(0, stdout, stderr, 0)
}

/// Would the INLINE response for these streams be over the limit `call_content` enforces?
///
/// The summary-or-inline choice used to compare the RAW output length with the limit. But
/// `call_content` measures the serialized response, in which every quote and newline costs two
/// bytes and the keys cost another ~30. A 175-record pretty-JSON run (~9.3 KB raw, ~11.4 KB
/// serialized) therefore took the inline arm, was found over the limit one layer up, and was
/// buffered under `@tool_*` with no `@cmd_*` handle at all. Plain text between 9,977 and 10,003
/// raw bytes did the same.
///
/// This builds the object the inline arm returns — `exit_code`, plus `stdout` and `stderr` when
/// non-empty — and applies the SAME predicate (`exceeds_inline_limit_len`) to its serialized
/// length. `extras` is the byte cost of the keys added after the streams (diagnostics,
/// `unfiltered_output*`), measured by the caller who holds them. So the inline arm provably stays
/// within the limit `call_content` applies to the same value, and output that FITS is not
/// summarized: no reserve is subtracted, because a reserve would start buffering output that
/// fits today.
///
/// Escaping never shortens text, so raw bytes alone settle the large case without serializing.
pub(crate) fn inline_response_exceeds_limit(
    exit_code: i32,
    stdout: &str,
    stderr: &str,
    extras: usize,
) -> bool {
    use crate::tools::exceeds_inline_limit_len;
    // inline-gate: raw stream bytes plus the serialized extras, a LOWER bound on the delivered
    // length (escaping never shortens), so only its `true` is read: the response is over.
    if exceeds_inline_limit_len(stdout.len() + stderr.len() + extras) {
        return true;
    }
    let mut response = serde_json::Map::new();
    response.insert("exit_code".into(), json!(exit_code));
    if !stdout.is_empty() {
        response.insert("stdout".into(), json!(stdout));
    }
    if !stderr.is_empty() {
        response.insert("stderr".into(), json!(stderr));
    }
    // inline-gate: compact serialized bytes of the inline response (built here, no cut record)
    // plus `extras`, the serialized cost of the late keys (`extras_len`): the delivered length.
    exceeds_inline_limit_len(Value::Object(response).to_string().len() + extras)
}

/// [`elide_middle_escaped`], and whether it CUT `text`, for the envelope's cut record
/// (`crate::tools::record_cut`).
///
/// Told apart by construction, not by the text: `elide_middle_escaped` returns `text` unchanged
/// exactly when it fits, and a cut serializes to at most `max_escaped` bytes, fewer than `text`'s own,
/// so a cut can never equal its input. Nothing here looks at the marker.
fn elide_noting_cut(
    text: &str,
    original_len: usize,
    max_escaped: usize,
    label: &str,
    remedy: &str,
) -> (String, bool) {
    let out = elide_middle_escaped(text, original_len, max_escaped, label, remedy);
    let cut = out != text;
    (out, cut)
}

/// Render the `stderr` field for a summarized envelope: the LAST lines, bounded
/// in both lines and bytes, behind an explicit marker when anything was cut.
///
/// **Tail, not head, and that choice is the whole point of the field.** A
/// wrapper script writes its verdict *after* the command it wraps has finished,
/// so its verdict is the last thing on stderr; a compiler writes its diagnostics
/// first. The head is already mined by the type-specific extractors
/// (`first_error`, `failures`), both of which read stderr as part of `combined`
/// — so taking the head here would re-report what is already covered and drop
/// the only thing that is not.
///
/// **Cargo's progress lines are removed before the tail is taken.** A workspace
/// test run ends in one `Running …` line per target, and twenty of them fill the
/// line budget by themselves, so the warning above them was exactly the line cut.
/// A stderr of nothing but progress is omitted like an empty one; the raw stream
/// stays in the buffer either way.
///
/// The marker's remedy names `<output_id>.err` through [`OUTPUT_ID_PLACEHOLDER`],
/// which `rebuild_buffered_summary` replaces with the real handle. Until 2026-09-24
/// it said the full stderr was NOT in the buffer — true when written, and made false
/// by the `.err` suffix, so it sent readers away from the stream it described.
///
/// Returns `None` for empty stderr so the key is omitted rather than rendered
/// empty, matching [`summarize_generic`]. The flag says whether the field was CUT (it carries the
/// tail header), for the caller to put in the envelope's cut record.
fn summarize_stderr(stderr: &str, share: Option<usize>) -> Option<(String, bool)> {
    if stderr.is_empty() {
        return None;
    }
    let all: Vec<&str> = stderr.lines().collect();
    let lines: Vec<&str> = all
        .iter()
        .copied()
        .filter(|l| !crate::tools::libtest_compact::is_cargo_progress_line(l))
        .collect();
    let progress = all.len() - lines.len();
    if lines.iter().all(|l| l.trim().is_empty()) {
        return None;
    }
    let total = lines.len();

    // The body's room, in JSON-ESCAPED bytes: a control character is 1 raw byte and 6 serialized, so
    // a raw budget let two such fields overflow the response they were sized for. With a `share`
    // (the whole field's room in the response, measured by `fit_summary`) the body gets what is
    // left after the header at its WIDEST: every count at `total`, the largest any of them can be,
    // plus the two bytes the placeholder grows by when it becomes the real handle.
    let body_budget = match share {
        None => STDERR_SUMMARY_BYTE_BUDGET,
        Some(whole) => {
            let widest = stderr_header(&stderr_notes(progress, total, true, true), total, total);
            let header = json_escaped_len(&widest) + OUTPUT_ID_GROWTH;
            STDERR_SUMMARY_BYTE_BUDGET.min(whole.saturating_sub(header))
        }
    };

    // Walk backwards, so when the byte ceiling binds it drops the OLDEST line
    // kept rather than the newest. Forwards, a long compile log would spend the
    // whole budget on its first lines and cut off exactly the verdict.
    let mut kept: Vec<std::borrow::Cow<str>> = Vec::new();
    let mut bytes = 0usize;
    let mut clipped = false;
    for line in lines.iter().rev().take(STDERR_SUMMARY_LINE_BUDGET) {
        let needed = json_escaped_len(line) + 2; // +2 for the '\n' rejoining it, serialized
        if bytes + needed > body_budget {
            // A single line wider than the entire budget is still carried, clipped:
            // an elided verdict beats an absent one. This is the only branch that can
            // reach an empty-ish field on non-empty input, and it is why `clipped` is
            // tracked separately from the dropped-line count — with `total == 1` the
            // count is zero and the marker would otherwise claim nothing was lost.
            //
            // Elided in the MIDDLE, in escaped bytes, like every other field: the END of the
            // last line is where a verdict sits (`... error: aborting`), and a head-only clip
            // dropped exactly that. The inline marker sends nowhere new: the header above
            // names the whole stream.
            if kept.is_empty() {
                kept.push(std::borrow::Cow::Owned(elide_middle_escaped(
                    line,
                    line.len(),
                    body_budget,
                    "stderr line",
                    "middle elided, the whole line is in the full stderr named above",
                )));
                clipped = true;
            }
            break;
        }
        bytes += needed;
        kept.push(std::borrow::Cow::Borrowed(line));
    }
    kept.reverse();

    let dropped = total - kept.len();
    // Nothing lost, and the stream itself fits: hand it back verbatim, trailing newline and all, so
    // a complete small stderr renders byte-identically to `summarize_generic`'s. The size check is
    // the stream's OWN escaped length: the walk above counted each line's terminator as `\n`, which
    // a `\r\n` stream undercounts.
    let nothing_cut = dropped == 0 && !clipped && progress == 0;
    if nothing_cut && json_escaped_len(stderr) <= body_budget {
        return Some((stderr.to_string(), false));
    }

    let notes = stderr_notes(progress, dropped, clipped, nothing_cut);
    Some((
        format!(
            "{}{}",
            stderr_header(&notes, kept.len(), total),
            kept.join("\n"),
        ),
        true,
    ))
}
/// The cuts a summarized stderr announces, in the order the header lists them.
fn stderr_notes(progress: usize, dropped: usize, clipped: bool, normalized: bool) -> Vec<String> {
    let mut notes: Vec<String> = Vec::new();
    if progress > 0 {
        notes.push(format!("{progress} cargo progress line(s) omitted"));
    }
    if dropped > 0 {
        notes.push(format!("{dropped} earlier line(s) dropped"));
    }
    if clipped {
        notes.push("last line clipped to the byte ceiling, its middle elided".to_string());
    }
    if normalized {
        notes.push("line terminators normalized to fit".to_string());
    }
    notes
}

/// The marker line that opens a summarized `stderr` field, newline included. A function of its
/// notes and counts only, so the room it needs can be computed before the body is chosen.
fn stderr_header(notes: &[String], shown: usize, total: usize) -> String {
    format!(
        "{STDERR_TAIL_MARKER} {notes}; {shown} of {total} line(s) shown. \
         Full stderr: read_file(\"{OUTPUT_ID_PLACEHOLDER}.err\") ---\n",
        notes = notes.join("; "),
    )
}

/// Produce a structured summary of test-runner output.
///
/// Parses cargo-test-style result lines, sums across multiple test binaries,
/// and extracts failure details.
pub fn summarize_test_output(stdout: &str, stderr: &str, exit_code: i32) -> Value {
    summarize_test_output_within(stdout, stderr, exit_code, &SummaryBudget::default())
}

/// [`summarize_test_output`] with the text fields held to `budget`: see [`SummaryBudget`].
pub(crate) fn summarize_test_output_within(
    stdout: &str,
    stderr: &str,
    exit_code: i32,
    budget: &SummaryBudget,
) -> Value {
    let mut passed: u64 = 0;
    let mut failed: u64 = 0;
    let mut ignored: u64 = 0;

    let combined = if stderr.is_empty() {
        stdout.to_string()
    } else {
        format!("{stdout}\n{stderr}")
    };

    let re = cargo_test_result_re();
    for line in combined.lines() {
        if let Some(caps) = re.captures(line) {
            passed += caps[1].parse::<u64>().unwrap_or(0);
            failed += caps[2].parse::<u64>().unwrap_or(0);
            ignored += caps[3].parse::<u64>().unwrap_or(0);
        }
    }

    let failures = extract_test_failures(&combined);

    let mut result = json!({
        "type": "test",
        "exit_code": exit_code,
        "passed": passed,
    });

    if failed > 0 {
        result["failed"] = json!(failed);
    }
    if ignored > 0 {
        result["ignored"] = json!(ignored);
    }
    if let Some(f) = failures {
        // The section can come from either stream (`combined`), so the marker names both
        // handles rather than claiming one.
        let len = f.len();
        let (failures, cut) = elide_noting_cut(
            &f,
            len,
            ceiling(FAILURE_FIELD_BYTE_BUDGET, budget.detail),
            "failures",
            "all of it: output_id (stdout) or output_id.err (stderr)",
        );
        result["failures"] = Value::String(failures);
        if cut {
            crate::tools::record_cut(&mut result, "failures");
        }
    }
    // A test harness writes its RESULTS to stdout, so a test run's stderr is the
    // compiler's diagnostics and any wrapper script's commentary — exactly what a
    // reader wants when the news is bad, and until 2026-09-14 the only shape that
    // never carried it. BUG docs/issues/archive/2026-09-14-run-commands-test-envelope-drops-the-stderr-a-wrapper-puts-its-verdict-on.md
    if let Some((err, cut)) = summarize_stderr(stderr, budget.stderr) {
        result["stderr"] = Value::String(err);
        if cut {
            crate::tools::record_cut(&mut result, "stderr");
        }
    }

    result
}
/// Whether a test summary (from [`summarize_test_output_within`]) states a verdict: a counted pass,
/// a counted failure, or a failures section. A summary without one says `passed: 0` about text
/// that held no libtest result at all, which is not the same as a run of no tests.
pub(crate) fn states_a_test_verdict(summary: &Value) -> bool {
    summary["passed"].as_u64().is_some_and(|n| n > 0)
        || summary.get("failed").is_some()
        || summary.get("failures").is_some()
}

/// Produce a structured summary of compiler / build-tool output.
///
/// Counts errors (with error codes) and warnings, and extracts the first
/// error block for quick diagnosis.
pub fn summarize_build_output(stdout: &str, stderr: &str, exit_code: i32) -> Value {
    summarize_build_output_within(stdout, stderr, exit_code, &SummaryBudget::default())
}

/// [`summarize_build_output`] with the text fields held to `budget`: see [`SummaryBudget`].
pub(crate) fn summarize_build_output_within(
    stdout: &str,
    stderr: &str,
    exit_code: i32,
    budget: &SummaryBudget,
) -> Value {
    let combined = if stderr.is_empty() {
        stdout.to_string()
    } else if stdout.is_empty() {
        stderr.to_string()
    } else {
        format!("{stdout}\n{stderr}")
    };

    let mut errors: u64 = 0;
    let mut warnings: u64 = 0;
    let mut first_error: Option<String> = None;

    let err_re = rust_error_code_re();
    let warn_re = warning_re();
    let lines: Vec<&str> = combined.lines().collect();
    for (i, line) in lines.iter().enumerate() {
        if err_re.is_match(line) {
            errors += 1;
            if first_error.is_none() {
                first_error = Some(extract_error_block(&lines, i));
            }
        } else if warn_re.is_match(line) {
            warnings += 1;
        }
    }

    let mut result = json!({
        "type": "build",
        "exit_code": exit_code,
    });

    if errors > 0 {
        result["errors"] = json!(errors);
    }
    if warnings > 0 {
        result["warnings"] = json!(warnings);
    }
    if let Some(err) = first_error {
        let len = err.len();
        let (first_error, cut) = elide_noting_cut(
            &err,
            len,
            ceiling(FAILURE_FIELD_BYTE_BUDGET, budget.detail),
            "first_error",
            "all of it: output_id (stdout) or output_id.err (stderr)",
        );
        result["first_error"] = Value::String(first_error);
        if cut {
            crate::tools::record_cut(&mut result, "first_error");
        }
    }
    // Same omission, same fix. `first_error` mines the HEAD of the combined stream;
    // this carries the TAIL, which is where a wrapper's verdict and the final
    // `error: could not compile` line both live.
    if let Some((err, cut)) = summarize_stderr(stderr, budget.stderr) {
        result["stderr"] = Value::String(err);
        if cut {
            crate::tools::record_cut(&mut result, "stderr");
        }
    }

    result
}

/// Produce a head+tail summary for generic command output.
///
/// If stdout fits within HEAD_LINES + TAIL_LINES, it is returned verbatim.
/// Otherwise the middle is replaced with an "N lines omitted" marker.
///
/// **Lines are not the only bound.** A line has no length, so each stream is then held to
/// [`GENERIC_FIELD_BYTE_BUDGET`] escaped bytes by [`elide_middle_escaped`]. Without that, one 95 KB
/// line of JSON is "1 line", comes back verbatim, and re-buffers the response under a
/// `@tool_*` handle that carries none of it. Streams within both bounds are unchanged.
pub fn summarize_generic(stdout: &str, stderr: &str, exit_code: i32) -> Value {
    summarize_generic_within(stdout, stderr, exit_code, &SummaryBudget::default())
}

/// [`summarize_generic`] with each stream held to `budget`: see [`SummaryBudget`].
pub(crate) fn summarize_generic_within(
    stdout: &str,
    stderr: &str,
    exit_code: i32,
    budget: &SummaryBudget,
) -> Value {
    let stdout_lines: Vec<&str> = stdout.lines().collect();
    let total_stdout_lines = stdout_lines.len();

    let line_cut = total_stdout_lines > HEAD_LINES + TAIL_LINES;
    let summarized_stdout = if line_cut {
        let head: Vec<&str> = stdout_lines[..HEAD_LINES].to_vec();
        let tail: Vec<&str> = stdout_lines[total_stdout_lines - TAIL_LINES..].to_vec();
        let omitted = total_stdout_lines - HEAD_LINES - TAIL_LINES;
        format!(
            "{}\n{}\n{}",
            head.join("\n"),
            crate::util::text::lines_omitted_marker(omitted),
            tail.join("\n")
        )
    } else {
        stdout.to_string()
    };
    let (summarized_stdout, byte_cut) = elide_noting_cut(
        &summarized_stdout,
        stdout.len(),
        ceiling(GENERIC_FIELD_BYTE_BUDGET, budget.stdout),
        "stdout",
        "all of it: output_id",
    );

    let mut result = json!({
        "type": "generic",
        "exit_code": exit_code,
    });

    if !summarized_stdout.is_empty() {
        result["stdout"] = Value::String(summarized_stdout);
        // Either cut writes its marker: the line elision's `--- N lines omitted ---`, the byte
        // elision's `bytes shown` line. The flag, not the text: a program can print either.
        if line_cut || byte_cut {
            crate::tools::record_cut(&mut result, "stdout");
        }
    }
    if !stderr.is_empty() {
        let (err, cut) = elide_noting_cut(
            stderr,
            stderr.len(),
            ceiling(GENERIC_FIELD_BYTE_BUDGET, budget.stderr),
            "stderr",
            "all of it: output_id.err",
        );
        result["stderr"] = Value::String(err);
        if cut {
            crate::tools::record_cut(&mut result, "stderr");
        }
    }

    result
}

/// The summary of a shell READ of source (`sed -n 1,400p src/a.rs`): its first page, as `read_file`
/// gives it, in place of the head and tail of [`summarize_generic`].
///
/// The end of a log is what its reader needs, and thirty lines of a build are enough. A read asked
/// for the lines themselves: an agent that got 30 of 400 asked for the same lines again in 48% of
/// the cuts (friction `2026-12-30-run-command-cuts-a-sed-read-of-source-to-30-lines-and-the`).
///
/// The page has no ceiling of its own: it takes the room that [`fit_summary`] finds in the response.
/// `stdout_shown` and `stdout_total` say what it holds, and `rebuild_buffered_summary` turns them
/// into the call for the rest.
pub(crate) fn summarize_read_within(
    stdout: &str,
    stderr: &str,
    exit_code: i32,
    budget: &SummaryBudget,
) -> Value {
    let mut result = summarize_generic_within("", stderr, exit_code, budget);
    let page = truncate_lines_and_bytes(
        stdout,
        usize::MAX,
        ceiling(crate::tools::INLINE_MAX_RESPONSE_LEN, budget.stdout),
        "all of it: output_id",
    );
    if page.shown < page.total {
        result["stdout_shown"] = json!(page.shown);
        result["stdout_total"] = json!(page.total);
    }
    if !page.text.is_empty() {
        result["stdout"] = Value::String(page.text);
        if page.shown < page.total || page.clipped_wide {
            crate::tools::record_cut(&mut result, "stdout");
        }
    }
    result
}

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

pub fn count_lines(s: &str) -> usize {
    if s.is_empty() {
        0
    } else {
        s.lines().count()
    }
}

/// Truncate `text` to at most `max_lines` lines.
///
/// Returns `(truncated_text, lines_shown, lines_total)`.
/// When `lines_total <= max_lines`, `text` is returned unchanged and
/// `lines_shown == lines_total`.
#[allow(dead_code)]
pub(crate) fn truncate_lines(text: &str, max_lines: usize) -> (String, usize, usize) {
    let total = count_lines(text);
    if total <= max_lines {
        return (text.to_string(), total, total);
    }
    let truncated = text.lines().take(max_lines).collect::<Vec<_>>().join("\n");
    (truncated, max_lines, total)
}

/// What [`truncate_lines_and_bytes`] kept of a text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct LineCut {
    /// The kept text. Never empty when the input was not: see the function's doc.
    pub text: String,
    /// Lines of the input that `text` carries, counting a clipped line as shown.
    pub shown: usize,
    /// Lines in the input.
    pub total: usize,
    /// The first line that carries text was wider than the whole budget and is shown clipped,
    /// behind a marker. Needed beside `shown`/`total` because a single wide line reads `1/1` and is
    /// still cut.
    pub clipped_wide: bool,
    /// The cut stopped at the BYTE budget (a line did not fit), not at the line cap. A hint that
    /// says "capped at 100 lines" after a cut at line 24 names a cause that did not happen.
    pub by_bytes: bool,
}

/// Clip ONE over-wide line to at most `max_escaped` JSON-escaped bytes, head and tail behind a
/// marker: `elide_middle_escaped` does the clip in escaped bytes, in one pass. With no room for a
/// marker the head alone is returned, so a non-empty line is never reduced to nothing.
fn clip_wide_line(line: &str, max_escaped: usize, remedy: &str) -> String {
    crate::util::text::elide_middle_escaped(line, line.len(), max_escaped, "stdout", remedy)
}

/// Truncate `text` to at most `max_lines` lines **and** at most `max_bytes` JSON-ESCAPED bytes.
///
/// Both limits are applied; whichever is more restrictive wins. The unit is escaped bytes
/// (a quote or a newline costs two) because the cut text is what the caller serializes into a
/// response measured in exactly that unit; a raw-byte budget let ~100 lines of JSON-ish text
/// serialize 3% past the limit, enough to re-buffer the whole response.
///
/// Truncation occurs on a line boundary, with ONE exception, and it is the point of the
/// function's contract: **a non-empty input never yields an empty result.** When the first line
/// that carries text is wider than the room left, it is shown clipped (head and tail, behind a
/// marker naming `wide_line_remedy`) and reported through `clipped_wide`. Before this, such a line
/// produced nothing, so a reader got `stdout_shown: 0, stdout_total: 1` and a hint to page forward
/// with `sed -n '1,100p'`, which returned the identical response — a loop.
///
/// "First that carries text", not "first": blank lines ahead of a wide line are kept (they are real
/// lines, and counted as shown) but do not make the wide line "not first". With `"\n"` in front of
/// a 60 KB line the old rule kept the blank line, found the wide line not first and left it alone,
/// which returned `""` for a non-empty buffer. A WIDE LINE BEHIND TEXT IS STILL LEFT ALONE: the
/// lines before it already answered, and the next page starts at it.
pub(crate) fn truncate_lines_and_bytes(
    text: &str,
    max_lines: usize,
    max_bytes: usize,
    wide_line_remedy: &str,
) -> LineCut {
    let total = count_lines(text);
    let mut result = String::new();
    let mut escaped = 0usize;
    let mut shown = 0;
    let mut clipped_wide = false;
    let mut by_bytes = false;
    // A non-whitespace character has been kept: the reader already has something to read.
    let mut has_text = false;

    for line in text.lines().take(max_lines) {
        // Each line adds the line itself plus a '\n' separator (except the first), and that
        // separator escapes to two bytes.
        let separator = if shown == 0 { 0 } else { 2 };
        let needed = json_escaped_len(line) + separator;
        if escaped + needed > max_bytes {
            by_bytes = true;
            if !has_text
                && (shown == 0 || !line.trim().is_empty())
                && escaped + separator < max_bytes
            {
                // Only blank lines so far: clip this one into what they left, beside them.
                let room = max_bytes - (escaped + separator);
                let clipped = clip_wide_line(line, room, wide_line_remedy);
                if !clipped.is_empty() {
                    if shown > 0 {
                        result.push('\n');
                    }
                    result.push_str(&clipped);
                    shown += 1;
                    clipped_wide = true;
                }
            }
            break;
        }
        if shown > 0 {
            result.push('\n');
        }
        result.push_str(line);
        escaped += needed;
        shown += 1;
        has_text |= !line.trim().is_empty();
    }

    LineCut {
        text: result,
        shown,
        total,
        clipped_wide,
        by_bytes,
    }
}

/// Extract text between the first `failures:` section markers in cargo test output.
fn extract_test_failures(output: &str) -> Option<String> {
    // Cargo test outputs failures between two "failures:" markers.
    // The first "failures:" is followed by stdout of failing tests.
    // The second "failures:" is followed by test names.
    let lines: Vec<&str> = output.lines().collect();
    let mut start = None;
    let mut end = None;

    for (i, line) in lines.iter().enumerate() {
        if line.trim() == "failures:" {
            if start.is_none() {
                start = Some(i);
            } else {
                end = Some(i);
                break;
            }
        }
    }

    // If we found at least one "failures:" marker, collect everything after it
    // up to the second marker (or end of output).
    if let Some(s) = start {
        let e = end.unwrap_or(lines.len());
        // Include from start through the second failures block
        let section: Vec<&str> = if let Some(end_idx) = end {
            // Find the end of the second failures block (next "test result:" line or EOF)
            let block_end = lines[end_idx..]
                .iter()
                .position(|l| l.starts_with("test result:"))
                .map(|p| end_idx + p)
                .unwrap_or(lines.len());
            lines[s..block_end].to_vec()
        } else {
            lines[s..e].to_vec()
        };

        let text = section.join("\n").trim().to_string();
        if text.is_empty() {
            None
        } else {
            Some(text)
        }
    } else {
        None
    }
}

/// Extract an error block: the error line plus continuation lines until
/// the next blank line or next error/warning.
fn extract_error_block(lines: &[&str], start: usize) -> String {
    let err_re = rust_error_code_re();
    let warn_re = warning_re();
    let mut block = vec![lines[start]];
    for line in &lines[start + 1..] {
        // Stop at blank lines or next top-level diagnostic
        if line.is_empty()
            || err_re.is_match(line)
            || warn_re.is_match(line)
            || line.starts_with("error:")
        {
            break;
        }
        block.push(line);
    }
    block.join("\n")
}

/// Strip ANSI CSI escape sequences from `s` (e.g. `\x1b[32m`, `\x1b[0m`).
///
/// Call this on buffered command output before byte-budget calculations. ANSI
/// codes are opaque to LLMs and inflate byte lengths — on ANSI-colored log
/// files a single grep match line can be several KB of escape codes around a
/// few dozen bytes of visible text, silently exhausting the byte budget and
/// causing `stdout_shown=0`.
///
/// Only CSI sequences (`ESC '['` … final ASCII letter) are removed. Other
/// escape types (rare in log files) pass through unchanged.
pub(crate) fn strip_ansi_codes(s: &str) -> String {
    let mut result = String::with_capacity(s.len());
    let mut chars = s.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch == '\x1b' {
            match chars.peek().copied() {
                Some('[') => {
                    chars.next(); // consume '['
                    for c in chars.by_ref() {
                        if c.is_ascii_alphabetic() {
                            break; // final byte consumed
                        }
                    }
                }
                _ => {
                    // Non-CSI escape — preserve; rare in structured log output.
                    result.push(ch);
                }
            }
        } else {
            result.push(ch);
        }
    }
    result
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    // -- detect_command_type --

    #[test]
    fn strip_ansi_codes_removes_color_sequences() {
        let input = "\x1b[32mINFO\x1b[0m some message";
        assert_eq!(strip_ansi_codes(input), "INFO some message");
    }

    #[test]
    fn strip_ansi_codes_removes_256_color_sequences() {
        // 256-color and bold sequences have multiple parameters separated by ';'
        let input = "\x1b[1;38;5;220mWARN\x1b[0m something";
        assert_eq!(strip_ansi_codes(input), "WARN something");
    }

    #[test]
    fn strip_ansi_codes_plain_text_unchanged() {
        let input = "no escape codes here\nline two";
        assert_eq!(strip_ansi_codes(input), input);
    }

    #[test]
    fn strip_ansi_codes_preserves_newlines() {
        let input = "\x1b[32mline1\x1b[0m\nline2\n\x1b[31mline3\x1b[0m";
        assert_eq!(strip_ansi_codes(input), "line1\nline2\nline3");
    }

    #[test]
    fn strip_ansi_codes_non_csi_escape_preserved() {
        // ESC followed by non-'[' is not a CSI sequence — preserved as-is
        let input = "\x1b=hello";
        assert_eq!(strip_ansi_codes(input), "\x1b=hello");
    }

    #[test]
    fn strip_ansi_codes_empty_string() {
        assert_eq!(strip_ansi_codes(""), "");
    }

    #[test]
    fn detect_test_command() {
        assert_eq!(detect_command_type("cargo test"), CommandType::Test);
        assert_eq!(
            detect_command_type("cargo test --release"),
            CommandType::Test
        );
        assert_eq!(detect_command_type("pytest tests/"), CommandType::Test);
        assert_eq!(detect_command_type("npm test"), CommandType::Test);
        assert_eq!(detect_command_type("npx jest"), CommandType::Test);
        assert_eq!(detect_command_type("go test ./..."), CommandType::Test);
    }

    #[test]
    fn detect_build_command() {
        assert_eq!(detect_command_type("cargo build"), CommandType::Build);
        assert_eq!(
            detect_command_type("cargo clippy -- -D warnings"),
            CommandType::Build
        );
        assert_eq!(detect_command_type("npm run build"), CommandType::Build);
        assert_eq!(detect_command_type("make"), CommandType::Build);
        assert_eq!(detect_command_type("tsc"), CommandType::Build);
        assert_eq!(detect_command_type("gcc main.c"), CommandType::Build);
    }

    #[test]
    fn detect_generic_command() {
        assert_eq!(detect_command_type("echo hello"), CommandType::Generic);
        assert_eq!(detect_command_type("ls -la"), CommandType::Generic);
        assert_eq!(detect_command_type("cat file.txt"), CommandType::Generic);
    }

    // -- needs_summary --

    #[test]
    fn short_output_not_summarized() {
        assert!(!needs_summary("hello\nworld\n", ""));
    }

    #[test]
    fn long_output_needs_summary() {
        // Generate output exceeding MAX_INLINE_TOKENS * 4 bytes (~10KB)
        let stdout: String = (1..=3000).map(|i| format!("line {}\n", i)).collect();
        assert!(needs_summary(&stdout, ""));
    }
    // -- inline_response_exceeds_limit: the gate measures the SERIALIZED response --
    //
    // The limit is on the compact JSON: `len / 4 > 2500`, so 10,003 B passes and 10,004 B does not.
    // `{"exit_code":0,"stdout":""}` is 27 B. Each case sits ON the edge so a drifted constant,
    // a forgotten key, or an unescaped byte moves a result across it.

    #[test]
    fn inline_gate_is_exact_at_the_edge_for_plain_stdout() {
        assert!(!inline_response_exceeds_limit(0, &"a".repeat(9_976), "", 0));
        assert!(inline_response_exceeds_limit(0, &"a".repeat(9_977), "", 0));
    }

    #[test]
    fn inline_gate_counts_the_escaped_size_not_the_raw_size() {
        // 4,988 quotes are 4,988 raw bytes and 9,976 serialized: 27 + 9,976 = 10,003, at the edge.
        assert!(!inline_response_exceeds_limit(
            0,
            &"\"".repeat(4_988),
            "",
            0
        ));
        assert!(inline_response_exceeds_limit(0, &"\"".repeat(4_989), "", 0));
        // Raw, 4,989 B is nowhere near the limit: the old gate called it small.
        assert!(!needs_summary_raw_for_comparison(&"\"".repeat(4_989), ""));
    }

    /// The comparison the gate REPLACED, kept so the test above states what changed.
    fn needs_summary_raw_for_comparison(stdout: &str, stderr: &str) -> bool {
        (stdout.len() + stderr.len()) / 4 > crate::tools::MAX_INLINE_TOKENS
    }

    #[test]
    fn inline_gate_counts_stderr_and_its_key() {
        // With stderr present the keys cost 39 B (`,"stderr":""` adds 12). 5,000 B of stderr
        // leaves 10,003 - 39 - 5,000 = 4,964 B for stdout.
        let stderr = "e".repeat(5_000);
        assert!(!inline_response_exceeds_limit(
            0,
            &"a".repeat(4_964),
            &stderr,
            0
        ));
        assert!(inline_response_exceeds_limit(
            0,
            &"a".repeat(4_965),
            &stderr,
            0
        ));
    }

    #[test]
    fn inline_gate_serializes_the_exit_code() {
        // 9,975 B of text is a 10,002 B response at exit 0, 10,003 at -1, 10,004 at 101: the
        // exit code's digits are part of the response and part of the gate.
        let stdout = "a".repeat(9_975);
        assert!(!inline_response_exceeds_limit(0, &stdout, "", 0));
        assert!(!inline_response_exceeds_limit(-1, &stdout, "", 0));
        assert!(inline_response_exceeds_limit(101, &stdout, "", 0));
    }

    #[test]
    fn inline_gate_adds_the_extras_the_caller_measured() {
        let stdout = "a".repeat(9_876);
        assert!(!inline_response_exceeds_limit(0, &stdout, "", 100));
        assert!(inline_response_exceeds_limit(
            0,
            &"a".repeat(9_877),
            "",
            100
        ));
        // And extras alone can tip an otherwise small response over.
        assert!(inline_response_exceeds_limit(0, "ok", "", 10_000));
    }

    #[test]
    fn inline_gate_leaves_output_that_fits_alone() {
        // No reserve is subtracted: a response that fits must not start being summarized.
        assert!(!inline_response_exceeds_limit(0, "hello\nworld\n", "", 0));
        assert!(!inline_response_exceeds_limit(0, "", "", 0));
    }

    // -- summarize_test_output --

    #[test]
    fn summarize_cargo_test_all_pass() {
        let stdout = "running 5 tests\ntest a ... ok\ntest b ... ok\ntest c ... ok\ntest d ... ok\ntest e ... ok\n\ntest result: ok. 5 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.02s\n";
        let summary = summarize_test_output(stdout, "", 0);
        assert_eq!(summary["passed"], 5);
        assert!(
            summary.get("failed").is_none(),
            "failed:0 should be omitted"
        );
        assert!(
            summary.get("ignored").is_none(),
            "ignored:0 should be omitted"
        );
        assert!(summary.get("failures").is_none() || summary["failures"].is_null());
    }

    #[test]
    fn summarize_cargo_test_with_failures() {
        let stdout = "running 3 tests\ntest ok_test ... ok\ntest failing_test ... FAILED\ntest another ... ok\n\nfailures:\n\n---- failing_test stdout ----\nthread 'failing_test' panicked at 'assertion failed'\n\nfailures:\n    failing_test\n\ntest result: FAILED. 2 passed; 1 failed; 0 ignored; 0 measured; 0 filtered out\n";
        let summary = summarize_test_output(stdout, "", 1);
        assert_eq!(summary["passed"], 2);
        assert_eq!(summary["failed"], 1);
        let failures = summary["failures"].as_str().unwrap();
        assert!(failures.contains("failing_test"));
    }

    #[test]
    fn summarize_cargo_test_multiple_binaries() {
        let stdout = "\
running 3 tests
test a ... ok
test b ... ok
test c ... ok

test result: ok. 3 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out

running 2 tests
test d ... ok
test e ... FAILED

failures:

---- e stdout ----
assertion failed

failures:
    e

test result: FAILED. 1 passed; 1 failed; 0 ignored; 0 measured; 0 filtered out
";
        let summary = summarize_test_output(stdout, "", 1);
        // Sums across both binaries
        assert_eq!(summary["passed"], 4);
        assert_eq!(summary["failed"], 1);
    }

    // -- summarize_build_output --

    #[test]
    fn summarize_build_errors() {
        let stderr = "error[E0308]: mismatched types\n --> src/main.rs:5:20\n  |\n5 |     let x: String = 42;\n  |                     ^^ expected `String`, found integer\n\nwarning: unused variable: `y`\n --> src/main.rs:3:9\n  |\n3 |     let y = 1;\n  |         ^ help: consider prefixing with an underscore: `_y`\n\nerror: aborting due to 1 previous error; 1 warning emitted\n";
        let summary = summarize_build_output("", stderr, 1);
        assert_eq!(summary["errors"], 1); // only error[E...], not "error: aborting"
        assert_eq!(summary["warnings"], 1);
        assert!(summary["first_error"].as_str().unwrap().contains("E0308"));
    }

    #[test]
    fn summarize_build_no_errors() {
        let stderr = "warning: unused variable: `x`\n --> src/main.rs:2:9\n";
        let summary = summarize_build_output("", stderr, 0);
        assert!(
            summary.get("errors").is_none(),
            "errors:0 should be omitted"
        );
        assert_eq!(summary["warnings"], 1);
        assert!(summary.get("first_error").is_none() || summary["first_error"].is_null());
    }

    // -- summarize_generic --

    #[test]
    fn summarize_generic_head_tail() {
        let lines: String = (1..=100).map(|i| format!("line {}\n", i)).collect();
        let summary = summarize_generic(&lines, "", 0);
        let output = summary["stdout"].as_str().unwrap();
        assert!(output.contains("line 1"));
        assert!(output.contains("line 20"));
        assert!(output.contains("lines omitted"));
        assert!(output.contains("line 100"));
    }

    #[test]
    fn summarize_generic_short_output_verbatim() {
        let stdout = "line 1\nline 2\nline 3\n";
        let summary = summarize_generic(stdout, "", 0);
        let output = summary["stdout"].as_str().unwrap();
        assert_eq!(output, stdout);
        assert!(!output.contains("omitted"));
    }

    #[test]
    fn summarize_generic_includes_stderr() {
        let summary = summarize_generic("out\n", "err\n", 1);
        assert!(summary.get("stderr").is_some());
        assert_eq!(summary["stderr"].as_str().unwrap(), "err\n");
    }

    #[test]
    fn summarize_generic_omits_empty_stderr() {
        let summary = summarize_generic("out\n", "", 0);
        assert!(summary.get("stderr").is_none() || summary["stderr"].is_null());
    }

    #[test]
    fn summarize_generic_omits_empty_stdout() {
        let summary = summarize_generic("", "err\n", 1);
        assert!(summary.get("stdout").is_none() || summary["stdout"].is_null());
        assert_eq!(summary["stderr"].as_str().unwrap(), "err\n");
    }
    // -- summarize_generic: byte bound --
    //
    // BUG docs/issues/archive/2026-10-05-run-command-json-stdout-overflow-has-no-working-json-path-recovery.md
    //
    // A LINE budget does not bound a field: one 95 KB line is "1 line". These tests pin the
    // byte bound from BOTH ends of the kept text, because a bound that kept only the head
    // would satisfy every "is short" and "starts with" assertion and still drop the tail —
    // where a wrapper's verdict, or the end of a document, lives.

    /// Split a byte-elided field into `(head, shown, total, tail)`, asserting the marker's
    /// shape on the way. Panics (so the test reds with the field's real content) when the
    /// field was not elided.
    fn split_elided<'a>(field: &'a str, stream: &str) -> (&'a str, usize, usize, &'a str) {
        let open = format!("\n--- {stream}: ");
        let (head, rest) = field.split_once(&open).unwrap_or_else(|| {
            panic!(
                "no `{stream}` byte-elision marker in a field of {} bytes; starts {:?}",
                field.len(),
                field.chars().take(80).collect::<String>()
            )
        });
        let (marker, tail) = rest
            .split_once(" ---\n")
            .expect("marker is not terminated by ` ---` and a newline");
        let mut words = marker.split_whitespace();
        let shown: usize = words.next().and_then(|w| w.parse().ok()).expect("shown");
        assert_eq!(
            words.next(),
            Some("of"),
            "marker is `<shown> of <total> bytes`"
        );
        let total: usize = words.next().and_then(|w| w.parse().ok()).expect("total");
        (head, shown, total, tail)
    }

    /// One compact JSON array on one line — what `glab api`, `gh api` and `kubectl -o json`
    /// print.
    fn one_line_json_array(records: usize) -> String {
        let body: Vec<String> = (0..records)
            .map(|i| format!(r#"{{"name":"n{i}","status":"created"}}"#))
            .collect();
        format!("[{}]\n", body.join(","))
    }

    #[test]
    fn summarize_generic_bounds_one_enormous_stdout_line_by_bytes() {
        let stdout = one_line_json_array(2000);
        assert!(
            stdout.len() > 20 * GENERIC_FIELD_BYTE_BUDGET,
            "fixture must dwarf the budget"
        );
        assert_eq!(
            stdout.lines().count(),
            1,
            "one line satisfies any line budget"
        );

        let summary = summarize_generic(&stdout, "", 0);
        let field = summary["stdout"].as_str().unwrap();
        let (head, shown, total, tail) = split_elided(field, "stdout");

        assert_eq!(
            total,
            stdout.len(),
            "total is the ORIGINAL stream, not the summary"
        );
        assert_eq!(
            shown,
            head.len() + tail.len(),
            "`shown` must be what is actually shown"
        );
        assert!(shown <= GENERIC_FIELD_BYTE_BUDGET);
        // Both ends, taken from the right ends of the original.
        assert!(!head.is_empty() && stdout.starts_with(head));
        assert!(!tail.is_empty() && stdout.ends_with(tail));
        // The point of the bound: the whole envelope stays inline, so `call_content`
        // never re-buffers it under a `@tool_*` handle.
        let rendered = serde_json::to_string_pretty(&summary).unwrap();
        assert!(
            !crate::tools::exceeds_inline_limit(&rendered),
            "the envelope is {} bytes and would re-buffer",
            rendered.len()
        );
    }

    #[test]
    fn summarize_generic_bounds_a_few_wide_lines_by_bytes() {
        // Five lines: far under HEAD_LINES + TAIL_LINES, so only the byte bound can bind.
        let stdout: String = ('a'..='e')
            .map(|c| format!("{}\n", c.to_string().repeat(20_000)))
            .collect();
        let summary = summarize_generic(&stdout, "", 0);
        let (head, shown, total, tail) =
            split_elided(summary["stdout"].as_str().unwrap(), "stdout");

        assert_eq!(total, stdout.len());
        assert!(shown <= GENERIC_FIELD_BYTE_BUDGET);
        assert!(
            head.starts_with("aaaa"),
            "the head is the FIRST line's start"
        );
        assert!(
            tail.trim_end().ends_with("eeee"),
            "the tail is the LAST line's end"
        );
    }

    #[test]
    fn summarize_generic_reports_the_original_size_after_line_elision_too() {
        // 100 lines of ~500 B: the LINE summary applies (100 > 30) and its 30 kept lines
        // are still ~15 KB, so the byte bound applies on top. `total` must name the
        // original stream, not the already line-elided text it was cut from — otherwise
        // "N of M bytes shown" under-reports what is behind the handle.
        let stdout: String = (1..=100)
            .map(|i| format!("line {i:03} {}\n", "y".repeat(490)))
            .collect();
        let summary = summarize_generic(&stdout, "", 0);
        let (head, shown, total, tail) =
            split_elided(summary["stdout"].as_str().unwrap(), "stdout");

        assert_eq!(total, stdout.len());
        assert!(shown <= GENERIC_FIELD_BYTE_BUDGET);
        assert!(head.starts_with("line 001"));
        // The LINE summary joins its kept lines with `\n` and so drops the stream's trailing
        // newline; compare against the trimmed original, which is the same bytes up to it.
        assert!(
            stdout.trim_end().ends_with(tail),
            "the tail is the end of the original stream"
        );
    }

    #[test]
    fn summarize_generic_bounds_a_huge_stderr_and_leaves_a_short_stdout_alone() {
        // Stdout is tiny, so the STDERR bound is the only one that can refuse this input.
        let stderr = format!("{}\n", "e".repeat(60_000));
        let summary = summarize_generic("ok\n", &stderr, 1);

        assert_eq!(
            summary["stdout"].as_str().unwrap(),
            "ok\n",
            "a short stream is verbatim"
        );
        let field = summary["stderr"].as_str().unwrap();
        let (head, shown, total, tail) = split_elided(field, "stderr");
        assert_eq!(total, stderr.len());
        assert!(shown <= GENERIC_FIELD_BYTE_BUDGET);
        assert!(stderr.starts_with(head) && stderr.ends_with(tail));
        assert!(
            field.contains("output_id.err"),
            "stderr is read through the `.err` handle, and the marker must say so"
        );
        assert!(!crate::tools::exceeds_inline_limit(
            &serde_json::to_string_pretty(&summary).unwrap()
        ));
    }

    #[test]
    fn summarize_generic_cuts_on_char_boundaries() {
        // `€` is 3 bytes and each half-budget (1000) is not a multiple of 3, so a cut at a raw
        // byte offset lands inside a character — a slice there PANICS. The TAIL cut needs the
        // trailing `\n\n`: the text is then 3N+2 bytes and the tail starts at 3N+2-1000, which
        // is NOT a multiple of 3. With one `\n` it is 3N+1-1000 — always on a boundary — and
        // removing the boundary search survived a mutation run (M8, 2026-10-05).
        let stdout = format!("{}\n\n", "€".repeat(40_000));
        let summary = summarize_generic(&stdout, "", 0);
        let (head, shown, _total, tail) =
            split_elided(summary["stdout"].as_str().unwrap(), "stdout");

        assert!(shown <= GENERIC_FIELD_BYTE_BUDGET);
        assert!(head.chars().all(|c| c == '€'));
        assert!(tail.trim_end().chars().all(|c| c == '€'));
        assert!(!head.is_empty() && !tail.trim_end().is_empty());
    }

    #[test]
    fn summarize_generic_byte_bound_is_inclusive_at_the_budget() {
        // Exactly at the budget is verbatim; one byte over is elided. Pins `<=` against `<`.
        let at = "z".repeat(GENERIC_FIELD_BYTE_BUDGET);
        let summary = summarize_generic(&at, "", 0);
        assert_eq!(summary["stdout"].as_str().unwrap(), at);

        let over = "z".repeat(GENERIC_FIELD_BYTE_BUDGET + 1);
        let summary = summarize_generic(&over, "", 0);
        let (_head, _shown, total, _tail) =
            split_elided(summary["stdout"].as_str().unwrap(), "stdout");
        assert_eq!(total, over.len());
    }

    // -- summarized stderr on the test / build shapes --
    //
    // BUG docs/issues/archive/2026-09-14-run-commands-test-envelope-drops-the-stderr-a-wrapper-puts-its-verdict-on.md
    //
    // What these guard is a DIRECTION, not a presence. A wrapper's verdict is the
    // LAST thing on stderr, so a fix that carried the head would satisfy every
    // "stderr is present" assertion and still drop the only line the bug is about.
    // Each test below therefore asserts a presence AND an absence.

    #[test]
    fn summarize_test_output_carries_the_wrapper_verdict_on_stderr() {
        let stdout = "running 0 tests\n\ntest result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out\n";
        let stderr = "mutation-probe: INCONCLUSIVE — the runner selected 0 tests\n";
        let summary = summarize_test_output(stdout, stderr, 0);
        // The regression: `passed: 0` + `exit_code: 0` is the byte-identical rendering of
        // a SURVIVED mutant, so without this field the envelope supplies a plausible
        // WRONG verdict rather than an obviously missing one.
        assert_eq!(summary["passed"], 0);
        assert_eq!(summary["exit_code"], 0);
        assert!(
            summary["stderr"].as_str().unwrap().contains("INCONCLUSIVE"),
            "the verdict must survive the test envelope; got {:?}",
            summary.get("stderr")
        );
    }

    #[test]
    fn summarize_test_output_omits_empty_stderr() {
        let summary = summarize_test_output("running 0 tests\n", "", 0);
        assert!(summary.get("stderr").is_none() || summary["stderr"].is_null());
    }
    /// A summary states a verdict when it counted a pass or a failure, or carries a failures
    /// section. Text with no libtest result line does not, and neither does a result line of zeros.
    #[test]
    fn a_test_summary_states_a_verdict_only_when_it_counted_something() {
        let budget = SummaryBudget::default();
        let summarize = |text: &str| summarize_test_output_within(text, "", 0, &budget);
        assert!(!states_a_test_verdict(&summarize("")));
        assert!(!states_a_test_verdict(&summarize(
            "error: could not compile `repro` (lib test) due to 1 previous error\n"
        )));
        assert!(!states_a_test_verdict(&summarize(
            "test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured\n"
        )));
        assert!(states_a_test_verdict(&summarize(
            "test result: ok. 3 passed; 0 failed; 0 ignored; 0 measured\n"
        )));
        assert!(states_a_test_verdict(&summarize(
            "test result: FAILED. 0 passed; 2 failed; 0 ignored; 0 measured\n"
        )));
    }

    #[test]
    fn summarize_build_output_carries_stderr_beside_first_error() {
        let stderr = "error[E0308]: mismatched types\n --> src/main.rs:5:20\nerror: could not compile `x` (lib) due to 1 previous error\n";
        let summary = summarize_build_output("", stderr, 1);
        // `first_error` mines the HEAD; the new field carries the TAIL. Both, not either:
        // the closing `could not compile` line is absent from `first_error`'s block.
        assert!(summary["first_error"].as_str().unwrap().contains("E0308"));
        assert!(summary["stderr"]
            .as_str()
            .unwrap()
            .contains("could not compile"));
    }

    /// The load-bearing one: `summarize_stderr` keeps the END of the stream.
    ///
    /// The absence half is what discriminates — a head-biased implementation passes
    /// every other test in this block.
    #[test]
    fn summarized_stderr_keeps_the_tail_and_drops_the_head() {
        let mut stderr = String::from("HEAD_COMPILING_NOISE\n");
        // LOAD-BEARING: these lines are SHORT on purpose, ~6 bytes each, so 200 of them
        // total ~1.2 KB — comfortably under STDERR_SUMMARY_BYTE_BUDGET. Lengthen them and
        // the byte ceiling starts binding too, at which point raising the LINE budget to
        // infinity leaves this test green: the sibling cap would silently do the dropping
        // instead, and the head would still be absent. Two caps rescuing each other reads
        // exactly like coverage (CLAUDE.md § Testing Discipline — "two aggregates can be
        // worse than one"). Keeping them short is what makes the line cap the only
        // mechanism that can produce this result.
        for i in 1..=200 {
            stderr.push_str(&format!("c-{i}\n"));
        }
        stderr.push_str("WRAPPER_VERDICT: INCONCLUSIVE\n");
        assert!(
            stderr.len() < 2000,
            "fixture must stay under the BYTE budget or it stops isolating the LINE budget; \
             got {} bytes",
            stderr.len()
        );

        let summary = summarize_test_output("running 0 tests\n", &stderr, 0);
        let rendered = summary["stderr"].as_str().unwrap();

        assert!(
            rendered.contains("WRAPPER_VERDICT: INCONCLUSIVE"),
            "the last line must survive"
        );
        assert!(
            !rendered.contains("HEAD_COMPILING_NOISE"),
            "the head must be dropped, not the tail — this is the whole direction claim"
        );
        // The cut is announced rather than silent: an unmarked tail is the same
        // `cluster/capped-result-presented-as-complete` shape the bug itself is.
        assert!(rendered.contains("--- stderr TAIL:"));
        assert!(rendered.contains("earlier line(s) dropped"));
    }

    /// A workspace run's stderr tail is cargo's `Running …` line per target, and 20 of them
    /// fill the LINE budget alone — so the warning above them, the thing the tail exists to
    /// carry, is the line that gets cut. Load-bearing: 25 progress lines (over the 20-line
    /// budget) at ~60 B each (~1.5 KB, UNDER the 2 KB byte budget), so it is the line cap
    /// that would drop the warning, and removing progress first is the only thing that
    /// keeps it.
    #[test]
    fn cargo_progress_does_not_spend_the_stderr_tail_budget() {
        let mut stderr = String::from("warning: unused variable: `x`\n --> src/a.rs:1:5\n");
        for i in 1..=25 {
            stderr.push_str(&format!(
                "     Running tests/t{i:02}.rs (target/debug/deps/t{i:02}-00000000)\n"
            ));
        }
        assert!(
            stderr.len() < 2000,
            "fixture must stay under the BYTE budget"
        );

        let summary = summarize_test_output("running 0 tests\n", &stderr, 0);
        let rendered = summary["stderr"].as_str().unwrap();
        assert!(
            rendered.contains("warning: unused variable: `x`"),
            "the warning must survive; got {rendered:?}"
        );
        assert!(
            !rendered.contains("Running tests/"),
            "progress must not be shown"
        );
        assert!(
            rendered.contains("25 cargo progress line(s) omitted"),
            "the omission must be announced; got {rendered:?}"
        );
    }

    /// A green run's stderr is often nothing BUT progress; showing it is pure noise, and the
    /// raw stream stays in the buffer behind `.err`.
    #[test]
    fn a_stderr_of_only_cargo_progress_is_omitted() {
        let stderr =
            "    Finished `test` profile [unoptimized + debuginfo] target(s) in 0.31s\n     \
                      Running unittests src/lib.rs (target/debug/deps/a-0000000000000001)\n     \
                      Running tests/b.rs (target/debug/deps/b-0000000000000002)\n";
        let summary = summarize_test_output("running 0 tests\n", stderr, 0);
        assert!(
            summary.get("stderr").is_none(),
            "progress-only stderr must not be rendered; got {:?}",
            summary.get("stderr")
        );
    }

    #[test]
    fn summarized_stderr_returns_a_short_stream_verbatim_with_no_marker() {
        let summary = summarize_test_output("running 0 tests\n", "a\nb\nc\n", 0);
        let rendered = summary["stderr"].as_str().unwrap();
        assert_eq!(rendered, "a\nb\nc\n");
        assert!(!rendered.contains("--- stderr TAIL:"));
    }

    /// One enormous line satisfies a LINE budget and defeats it.
    ///
    /// The envelope re-buffers once `(stdout + stderr) / 4 > MAX_INLINE_TOKENS` —
    /// **~10 KB combined**, bracketed 2026-09-14 at 9,024 B inline / 14,304 B buffered.
    /// Past it the response is `format_run_command`'s one-line summary, which carries no
    /// stderr, so an unbounded field hides the verdict one layer up. A line-only budget
    /// reproduces that here, and `summarize_test_output` is reached by every `cargo test`
    /// this repo's gate runs — a few crates' worth of diagnostics clears 10 KB, so the
    /// common case is the one at risk, not a pathological one.
    #[test]
    fn summarized_stderr_bounds_a_single_enormous_line_by_bytes() {
        let huge = format!("{}\n", "x".repeat(200_000));
        let summary = summarize_test_output("running 0 tests\n", &huge, 0);
        let rendered = summary["stderr"].as_str().unwrap();
        assert!(
            rendered.len() < 4_000,
            "one 200 KB line must not reach the envelope; got {} bytes",
            rendered.len()
        );
        assert!(rendered.contains("--- stderr TAIL:"));
        assert!(rendered.contains("clipped to the byte ceiling"));
    }
    // -- fit_summary / share_room: the summary is budgeted in the unit the limit counts --

    /// The serialized length `call_content` measures: after the backstop has stripped the cut record,
    /// which is never delivered.
    fn wire_len(v: &Value) -> usize {
        crate::tools::delivered_len(v)
    }

    #[test]
    fn share_room_leaves_fields_that_fit_alone_and_splits_the_rest_equally() {
        // Nothing to cut: no share is handed out, so nothing is cut.
        assert!(share_room(&[("a", 100), ("b", 200)], 300).is_empty());
        // `a` wants less than an equal share (333) and keeps it; `b` and `c` split what is left, which
        // is MORE than the 333 an equal split of the whole would give them.
        let shares = share_room(&[("c", 5_000), ("a", 100), ("b", 4_000)], 1_000);
        assert_eq!(shares, vec![("b", 450), ("c", 450)]);
        // Equal wants split equally, and a lone field gets all the room.
        assert_eq!(
            share_room(&[("x", 900), ("y", 900)], 1_000),
            vec![("x", 500), ("y", 500)]
        );
        assert_eq!(share_room(&[("x", 900)], 400), vec![("x", 400)]);
    }

    #[test]
    fn share_room_is_exact_at_the_edge() {
        // 600 + 400 == 1,000: both fit. One byte less room and the larger must be cut, to what is
        // left after the smaller keeps its 400.
        assert!(share_room(&[("a", 600), ("b", 400)], 1_000).is_empty());
        assert_eq!(share_room(&[("a", 600), ("b", 400)], 999), vec![("a", 599)]);
    }

    #[test]
    fn fit_summary_returns_a_summary_that_already_fits_untouched() {
        let summary = summarize_generic("ok\n", "warn\n", 0);
        let fitted = fit_summary(|b| summarize_generic_within("ok\n", "warn\n", 0, b));
        assert_eq!(fitted, summary);
    }
    /// The cut record is stripped by the backstop before delivery, so `fit_summary` measures without it: a
    /// summary that fits AS DELIVERED is returned as built, from the ONE render with the natural ceilings,
    /// even when the record would push the measured bytes over the limit. Counting it sent a fitting
    /// summary through a second render it did not need (and, with the room measured the same way, cut
    /// text to make room for bytes the caller never receives).
    #[test]
    fn fit_summary_does_not_count_the_cut_record_it_never_delivers() {
        use crate::tools::{delivered_len, record_cut, CUT_FIELDS_KEY, INLINE_MAX_RESPONSE_LEN};
        let renders = std::cell::Cell::new(0);
        let render = |b: &SummaryBudget| {
            renders.set(renders.get() + 1);
            let mut v = json!({"type": "generic", "exit_code": 0, "stdout": ""});
            let room = INLINE_MAX_RESPONSE_LEN - v.to_string().len();
            v["stdout"] = json!(if b.stdout.is_none() {
                "s".repeat(room)
            } else {
                "refit".to_string()
            });
            record_cut(&mut v, "stdout");
            v
        };
        let fitted = fit_summary(render);
        assert!(
            fitted.get(CUT_FIELDS_KEY).is_some(),
            "the record rides to the backstop"
        );
        assert_eq!(delivered_len(&fitted), INLINE_MAX_RESPONSE_LEN);
        assert!(
            fitted.to_string().len() > INLINE_MAX_RESPONSE_LEN,
            "fixture: the record must push the undelivered bytes over"
        );
        assert_ne!(
            fitted["stdout"], "refit",
            "a response that fits as delivered was cut"
        );
        assert_eq!(
            renders.get(),
            1,
            "a summary that fits as delivered is the answer from its first render"
        );
    }

    /// When a summary must be cut, the room handed to its fields is measured on the skeleton AS DELIVERED,
    /// without the cut record: a lone field gets all of it and the response lands ON the limit, to the
    /// byte. Measuring the record too left the field that many bytes short of what fits.
    #[test]
    fn fit_summary_shares_out_the_room_the_cut_record_does_not_take() {
        use crate::tools::{delivered_len, record_cut, CUT_FIELDS_KEY, INLINE_MAX_RESPONSE_LEN};
        let render = |b: &SummaryBudget| {
            let mut v = json!({"type": "generic", "exit_code": 0, "stdout": ""});
            let text = match b.stdout {
                None => "s".repeat(INLINE_MAX_RESPONSE_LEN + 500),
                Some(share) => "s".repeat(share),
            };
            v["stdout"] = json!(text);
            record_cut(&mut v, "stdout");
            v
        };
        let fitted = fit_summary(render);
        assert!(fitted.get(CUT_FIELDS_KEY).is_some());
        assert_eq!(
            delivered_len(&fitted),
            INLINE_MAX_RESPONSE_LEN,
            "the lone field must fill the room exactly"
        );
    }

    #[test]
    fn fit_summary_keeps_two_control_character_streams_inline_with_true_totals() {
        // 1,500 x \x01 on each stream: 9,000 serialized each, which a raw-unit ceiling of 2,000 B let
        // through whole (18,000 B). In escaped bytes the natural ceiling binds, and the pair fits by
        // itself, so `fit_summary` returns it as built.
        let stream = "\u{1}".repeat(1_500);
        let fitted = fit_summary(|b| summarize_generic_within(&stream, &stream, 0, b));

        assert_eq!(fitted, summarize_generic(&stream, &stream, 0));
        assert!(
            wire_len(&fitted) <= crate::tools::INLINE_MAX_RESPONSE_LEN,
            "{} B",
            wire_len(&fitted)
        );
        for key in ["stdout", "stderr"] {
            let (head, shown, total, tail) = split_elided(fitted[key].as_str().unwrap(), key);
            assert_eq!(total, 1_500, "{key}: the total is the stream's");
            assert_eq!(shown, head.len() + tail.len(), "{key}");
            assert!(!head.is_empty() && !tail.is_empty(), "{key}: both ends");
            assert!(json_escaped_len(fitted[key].as_str().unwrap()) <= GENERIC_FIELD_BYTE_BUDGET);
        }
    }

    #[test]
    fn fit_summary_budgets_around_keys_attached_after_the_summary() {
        // The render adds a 7,000 B key the summarizers know nothing about, as `run_command` adds its
        // diagnostics: the shares must be measured WITH it. At the natural ceilings the two streams are
        // ~4 KB, so without the key nothing is cut; with it the pair overflows and must be shared out.
        let stream = "\u{1}".repeat(1_500);
        let render = |b: &SummaryBudget| {
            let mut v = summarize_generic_within(&stream, &stream, 0, b);
            v["diagnostic"] = json!("d".repeat(7_000));
            v
        };
        assert!(
            wire_len(&render(&SummaryBudget::default())) > crate::tools::INLINE_MAX_RESPONSE_LEN,
            "fixture must overflow at the natural ceilings"
        );

        let fitted = fit_summary(render);

        assert!(
            wire_len(&fitted) <= crate::tools::INLINE_MAX_RESPONSE_LEN,
            "{} B",
            wire_len(&fitted)
        );
        assert_eq!(fitted["diagnostic"].as_str().unwrap().len(), 7_000);
        for key in ["stdout", "stderr"] {
            assert!(
                fitted[key]
                    .as_str()
                    .unwrap()
                    .contains("of 1500 bytes shown"),
                "{key}"
            );
        }
        // The room is used, not left on the table: within a marker's slack of the limit.
        assert!(
            wire_len(&fitted) + 100 > crate::tools::INLINE_MAX_RESPONSE_LEN,
            "{} B: the cut kept far less than fits",
            wire_len(&fitted)
        );
    }

    #[test]
    fn a_summarized_stderr_tail_fits_the_whole_share_it_was_given() {
        // 30 lines of 100 control characters, a share of 1,500 for the WHOLE field, header included.
        let stderr: String = (0..30)
            .map(|_| format!("{}\n", "\u{1}".repeat(100)))
            .collect();
        for share in [400usize, 700, 1_500, 5_000] {
            let field = summarize_stderr(&stderr, Some(share)).unwrap().0;
            // The handle replaces the placeholder in `rebuild_buffered_summary`.
            let live = field.replace(OUTPUT_ID_PLACEHOLDER, "@cmd_00000000");
            assert!(
                json_escaped_len(&live) <= share,
                "share {share}: {} B escaped",
                json_escaped_len(&live)
            );
            assert!(live.contains("--- stderr TAIL:"), "share {share}");
        }
        // And a share bigger than the natural ceiling does not raise the ceiling.
        let field = summarize_stderr(&stderr, Some(1_000_000)).unwrap().0;
        assert!(json_escaped_len(&field) <= STDERR_SUMMARY_BYTE_BUDGET + 400);
    }
    #[test]
    fn a_stderr_share_reserves_the_bytes_the_real_handle_adds() {
        // The field is measured with `<output_id>` (11 B) in it and carries the real 13 B handle once
        // `rebuild_buffered_summary` swaps it in. Lines of 10 B cost 12 escaped each; a share of the
        // widest header + 2 + 71 leaves a body budget of 71, which holds five whole lines and 11 B of a
        // sixth. Without the two reserved bytes the budget is 73 and a sixth line fits.
        let stderr: String = (0..40).map(|_| format!("{}\n", "e".repeat(10))).collect();
        let widest = stderr_header(&stderr_notes(0, 40, true, true), 40, 40);
        let share = json_escaped_len(&widest) + OUTPUT_ID_GROWTH + 71;

        let field = summarize_stderr(&stderr, Some(share)).unwrap().0;

        assert!(field.contains("5 of 40 line(s) shown"), "{field:.160}");
        let live = field.replace(OUTPUT_ID_PLACEHOLDER, "@cmd_00000000");
        assert!(
            json_escaped_len(&live) <= share,
            "{} B",
            json_escaped_len(&live)
        );
    }

    #[test]
    fn fit_summary_shares_the_failure_field_of_a_test_and_a_build_summary() {
        // `failures` / `first_error` over their 5,000 B ceiling, a stderr over its 2,000 B one, and a
        // 4,000 B key attached after the summary: ~11 KB at the natural ceilings. The stderr fits an
        // equal share and keeps all of it; the failure field gets what is left. Nothing here is a
        // control character: the budget slot for these two fields is what is under test.
        let filler = "x".repeat(6_000);
        let stderr = format!("{}\n", "e".repeat(3_000));
        let cases = [
            (
                "failures",
                format!("failures:\n{filler}\nfailures:\n"),
                true,
            ),
            ("first_error", format!("error[E0308]: x\n{filler}\n"), false),
        ];
        for (key, stdout, is_test) in cases {
            let render = |b: &SummaryBudget| {
                let mut v = if is_test {
                    summarize_test_output_within(&stdout, &stderr, 101, b)
                } else {
                    summarize_build_output_within(&stdout, &stderr, 101, b)
                };
                v["diagnostic"] = json!("d".repeat(4_000));
                v
            };
            let natural = render(&SummaryBudget::default());
            assert!(
                wire_len(&natural) > crate::tools::INLINE_MAX_RESPONSE_LEN,
                "{key}: fixture must overflow at the natural ceilings: {} B",
                wire_len(&natural)
            );

            let fitted = fit_summary(render);

            assert!(
                wire_len(&fitted) <= crate::tools::INLINE_MAX_RESPONSE_LEN,
                "{key}: {} B",
                wire_len(&fitted)
            );
            assert_eq!(
                fitted["stderr"], natural["stderr"],
                "{key}: a field within its share is left untouched"
            );
            let field = fitted[key].as_str().unwrap();
            let (head, shown, total, tail) = split_elided(field, key);
            assert_eq!(shown, head.len() + tail.len(), "{key}");
            assert!(
                total > 5_000,
                "{key}: the total is the section's own length"
            );
            assert!(
                json_escaped_len(field) < json_escaped_len(natural[key].as_str().unwrap()),
                "{key}: the field was not cut below its natural ceiling"
            );
            assert!(!head.is_empty() && !tail.is_empty(), "{key}: both ends");
        }
    }

    #[test]
    fn a_crlf_stderr_that_only_fits_without_its_carriage_returns_is_not_returned_verbatim() {
        // 20 lines of 98 B ending in `\r\n`: the walk counts a terminator as `\n` (20 x 100 = exactly the
        // 2,000 B body budget, so nothing is cut), but the stream's own serialized length counts each
        // `\r` too (20 x 102 = 2,040), and that tips it over.
        let stderr: String = (0..20).map(|_| format!("{}\r\n", "e".repeat(98))).collect();
        assert!(
            json_escaped_len(&stderr) > STDERR_SUMMARY_BYTE_BUDGET,
            "fixture: the stream must overflow the budget escaped"
        );
        let field = summarize_stderr(&stderr, None).unwrap().0;
        assert!(
            field.contains("line terminators normalized"),
            "{field:.200}"
        );
        assert!(
            json_escaped_len(&field) <= STDERR_SUMMARY_BYTE_BUDGET + 400,
            "{} B",
            json_escaped_len(&field)
        );
    }

    // -- summarized `failures` / `first_error`: byte bound --
    //
    // BUG docs/issues/archive/2026-10-05-run-command-test-envelope-failures-field-has-no-byte-bound.md
    //
    // `extract_test_failures` returns the WHOLE failure section and `extract_error_block`
    // stops only at a blank line, so neither field had a size bound. The inputs below are
    // each over the budget in a way no other bound could refuse: a few wide lines, many
    // short ones, and the exact budget.

    /// A `cargo test` stdout with `n` failing tests, each carrying `detail` as its panic text.
    /// Shaped like libtest's own: the first `failures:` block holds each test's output, the
    /// second lists the failing names, and a `test result:` line closes it.
    fn failing_cargo_run(n: usize, detail: &str) -> String {
        let mut s = format!("running {n} tests\n");
        for i in 0..n {
            s.push_str(&format!("test t{i} ... FAILED\n"));
        }
        s.push_str("\nfailures:\n\n");
        for i in 0..n {
            s.push_str(&format!("---- t{i} stdout ----\n{detail}\n\n"));
        }
        s.push_str("failures:\n");
        for i in 0..n {
            s.push_str(&format!("    t{i}\n"));
        }
        s.push_str(&format!(
            "\ntest result: FAILED. 0 passed; {n} failed; 0 ignored; 0 measured; 0 filtered out\n"
        ));
        s
    }

    #[test]
    fn summarize_test_output_bounds_one_enormous_failure_line_by_bytes() {
        let stdout = failing_cargo_run(1, &"x".repeat(60_000));
        let summary = summarize_test_output(&stdout, "", 101);
        let (head, shown, total, tail) =
            split_elided(summary["failures"].as_str().unwrap(), "failures");

        assert_eq!(
            total,
            extract_test_failures(&stdout).unwrap().len(),
            "total is the extracted section as it was, not the cut text"
        );
        assert_eq!(shown, head.len() + tail.len());
        assert!(shown <= FAILURE_FIELD_BYTE_BUDGET);
        assert!(
            head.starts_with("failures:"),
            "the head is the section's start"
        );
        assert!(
            tail.ends_with("    t0"),
            "the tail must reach the list of failing names; got {:?}",
            tail.chars()
                .rev()
                .take(40)
                .collect::<String>()
                .chars()
                .rev()
                .collect::<String>()
        );
        assert!(!crate::tools::exceeds_inline_limit(
            &serde_json::to_string_pretty(&summary).unwrap()
        ));
    }

    #[test]
    fn summarize_test_output_bounds_many_short_failures_by_bytes() {
        // 300 failures of ~30 B each: no line is wide, so only the byte bound can bind.
        let stdout = failing_cargo_run(300, "assertion failed: left == right");
        let summary = summarize_test_output(&stdout, "", 101);
        let (head, shown, total, tail) =
            split_elided(summary["failures"].as_str().unwrap(), "failures");

        assert_eq!(total, extract_test_failures(&stdout).unwrap().len());
        assert!(
            total > 3 * FAILURE_FIELD_BYTE_BUDGET,
            "fixture must dwarf the budget"
        );
        assert!(shown <= FAILURE_FIELD_BYTE_BUDGET);
        assert!(
            head.contains("---- t0 stdout ----"),
            "the FIRST failure's text survives"
        );
        assert!(tail.ends_with("    t299"), "the LAST failing name survives");
    }

    #[test]
    fn summarize_test_output_failures_bound_is_inclusive_at_the_budget() {
        // One `failures:` marker, so the section is the whole text: 9 B of marker, a newline (2
        // ESCAPED bytes: the budget counts what the response carries), then filler. Exactly the
        // budget, escaped, is verbatim; one byte over is elided.
        let at = format!("failures:\n{}", "z".repeat(FAILURE_FIELD_BYTE_BUDGET - 11));
        let summary = summarize_test_output(&at, "", 101);
        assert_eq!(summary["failures"].as_str().unwrap(), at);

        let over = format!("failures:\n{}", "z".repeat(FAILURE_FIELD_BYTE_BUDGET - 10));
        let summary = summarize_test_output(&over, "", 101);
        let (_h, _s, total, _t) = split_elided(summary["failures"].as_str().unwrap(), "failures");
        assert_eq!(total, over.len());
    }

    #[test]
    fn summarize_test_output_keeps_the_envelope_inline_with_failures_and_stderr_both_at_ceiling() {
        // The two budgets must SUM to something that fits: `failures` beside a stderr that is
        // itself at its ceiling. Quotes and newlines are what JSON escaping inflates.
        let stdout = failing_cargo_run(1, &"x".repeat(60_000));
        let stderr: String = (0..3000)
            .map(|i| format!("error: could not compile \"pkg{i}\" (lib) due to 1 previous error\n"))
            .collect();
        let summary = summarize_test_output(&stdout, &stderr, 101);

        assert!(summary["failures"]
            .as_str()
            .unwrap()
            .contains("bytes shown"));
        assert!(summary["stderr"]
            .as_str()
            .unwrap()
            .contains("--- stderr TAIL:"));
        let rendered = serde_json::to_string_pretty(&summary).unwrap();
        assert!(
            !crate::tools::exceeds_inline_limit(&rendered),
            "both fields at ceiling make a {} B envelope, over the re-buffer threshold",
            rendered.len()
        );
    }

    #[test]
    fn summarize_build_output_bounds_one_enormous_error_block_by_bytes() {
        let head_line = "error[E0308]: mismatched types";
        let stdout = format!("{head_line}\n{}\n", "x".repeat(60_000));
        let summary = summarize_build_output(&stdout, "", 101);
        let (head, shown, total, tail) =
            split_elided(summary["first_error"].as_str().unwrap(), "first_error");

        assert_eq!(
            total,
            head_line.len() + 1 + 60_000,
            "total is the block as extracted"
        );
        assert!(shown <= FAILURE_FIELD_BYTE_BUDGET);
        assert!(
            head.starts_with(head_line),
            "the head is the error line itself"
        );
        assert!(tail.ends_with("xxxx"), "the tail is the block's last bytes");
        assert!(!crate::tools::exceeds_inline_limit(
            &serde_json::to_string_pretty(&summary).unwrap()
        ));
    }
    #[test]
    fn summarize_build_output_first_error_bound_is_inclusive_at_the_budget() {
        // The block is the error line, a newline (2 ESCAPED bytes), then filler: exactly the
        // budget, escaped, is verbatim, one byte over is elided. A boundary test per field, because a field wired to the
        // WRONG budget (the 2,000 B generic one) passes every "is under the budget" assertion
        // and is caught only by an input that sits between the two budgets (M14, 2026-10-05).
        let head_line = "error[E0308]: x";
        let at = format!(
            "{head_line}\n{}",
            "z".repeat(FAILURE_FIELD_BYTE_BUDGET - head_line.len() - 2)
        );
        let summary = summarize_build_output(&at, "", 101);
        assert_eq!(summary["first_error"].as_str().unwrap(), at);

        let over = format!("{at}z");
        let summary = summarize_build_output(&over, "", 101);
        let (_h, _s, total, _t) =
            split_elided(summary["first_error"].as_str().unwrap(), "first_error");
        assert_eq!(total, over.len());
    }

    #[test]
    fn summarized_stderr_clips_on_a_char_boundary() {
        // A multi-byte char straddling the ceiling must not panic or emit invalid UTF-8.
        let huge = format!("{}\n", "é".repeat(200_000));
        let summary = summarize_test_output("running 0 tests\n", &huge, 0);
        assert!(summary["stderr"].as_str().unwrap().contains("é"));
    }

    // -- helpers --

    #[test]
    fn count_lines_empty() {
        assert_eq!(count_lines(""), 0);
    }

    #[test]
    fn count_lines_normal() {
        assert_eq!(count_lines("a\nb\nc"), 3);
    }

    #[test]
    fn truncate_lines_short_returns_unchanged() {
        let text = "a\nb\nc";
        let (out, shown, total) = truncate_lines(text, 10);
        assert_eq!(out, text);
        assert_eq!(shown, 3);
        assert_eq!(total, 3);
    }

    #[test]
    fn truncate_lines_exact_limit_not_truncated() {
        let text: String = (1..=5)
            .map(|i| format!("line {i}"))
            .collect::<Vec<_>>()
            .join("\n");
        let (out, shown, total) = truncate_lines(&text, 5);
        assert_eq!(shown, 5);
        assert_eq!(total, 5);
        assert_eq!(out, text);
    }

    #[test]
    fn truncate_lines_long_truncates_correctly() {
        let text: String = (1..=10)
            .map(|i| format!("line {i}"))
            .collect::<Vec<_>>()
            .join("\n");
        let (out, shown, total) = truncate_lines(&text, 3);
        assert_eq!(shown, 3);
        assert_eq!(total, 10);
        let lines: Vec<&str> = out.lines().collect();
        assert_eq!(lines.len(), 3);
        assert_eq!(lines[0], "line 1");
        assert_eq!(lines[2], "line 3");
    }

    #[test]
    fn truncate_lines_empty_string() {
        let (out, shown, total) = truncate_lines("", 10);
        assert_eq!(out, "");
        assert_eq!(shown, 0);
        assert_eq!(total, 0);
    }

    #[test]
    fn truncate_lines_and_bytes_line_limit_wins() {
        // 3 lines, byte budget is generous — line limit (2) wins.
        let text = "aaa\nbbb\nccc";
        let cut = truncate_lines_and_bytes(text, 2, 1000, "R");
        assert_eq!(cut.text, "aaa\nbbb");
        assert_eq!(cut.shown, 2);
        assert_eq!(cut.total, 3);
    }

    #[test]
    fn truncate_lines_and_bytes_byte_limit_wins() {
        // 5 short lines, byte budget forces truncation after the 2nd line.
        // "aaa\nbbb" = 7 bytes; adding "\nccc" = 11 bytes — over the 8-byte budget.
        let text = "aaa\nbbb\nccc\nddd\neee";
        let cut = truncate_lines_and_bytes(text, 10, 8, "R");
        assert_eq!(cut.text, "aaa\nbbb");
        assert_eq!(cut.shown, 2);
        assert_eq!(cut.total, 5);
    }

    #[test]
    fn truncate_lines_and_bytes_both_fit() {
        let text = "a\nb\nc";
        let cut = truncate_lines_and_bytes(text, 10, 1000, "R");
        assert_eq!(cut.text, text);
        assert_eq!(cut.shown, 3);
        assert_eq!(cut.total, 3);
    }

    #[test]
    fn truncate_lines_and_bytes_long_lines_stay_under_byte_budget() {
        // Simulate log output: 200-char lines, budget = 10_000 bytes (TOOL_OUTPUT_BUFFER_THRESHOLD).
        let long_line = "x".repeat(200);
        let text: String = (0..100).map(|_| format!("{long_line}\n")).collect();
        let cut = truncate_lines_and_bytes(&text, 100, 10_000, "R");
        let (out, shown) = (cut.text, cut.shown);
        // Must fit within budget.
        assert!(
            out.len() <= 10_000,
            "output {} bytes exceeds budget",
            out.len()
        );
        // Should have shown fewer than 100 lines (200-char lines can't all fit in 10KB).
        assert!(shown < 100, "expected byte truncation, shown={shown}");
    }
    // -- truncate_lines_and_bytes: a non-empty input never yields an empty result --
    //
    // Found by the 2026-10-05 sibling sweep: a first line wider than the whole budget produced
    // NOTHING, so a buffer query read `stdout_shown: 0, stdout_total: 1` and was told to page with
    // `sed -n '1,100p'`, which returned the same thing. Each case below is an input every OTHER
    // rule admits, so only the rule it names can decide the outcome.

    fn wide(width: usize) -> String {
        format!("HEAD{}TAIL", "m".repeat(width))
    }

    #[test]
    fn truncate_lines_and_bytes_clips_a_first_line_wider_than_the_budget() {
        let cut = truncate_lines_and_bytes(&wide(5_000), 100, 1_000, "REMEDY-TEXT");
        assert!(cut.clipped_wide);
        assert_eq!(
            (cut.shown, cut.total),
            (1, 1),
            "a clipped line counts as shown"
        );
        assert!(cut.text.starts_with("HEAD") && cut.text.ends_with("TAIL"));
        assert!(cut.text.contains("bytes shown"), "a cut must say so");
        assert!(
            cut.text.contains("REMEDY-TEXT"),
            "the marker carries the caller's remedy"
        );
        assert!(crate::util::text::json_escaped_len(&cut.text) <= 1_000);
    }
    #[test]
    fn truncate_lines_and_bytes_clips_the_first_line_with_text_behind_blank_ones() {
        // `"\n"` + a 60 KB line used to keep the blank line, call the wide one "not first" and return
        // an empty string for a non-empty input. Whitespace-only lines do not count as an answer.
        for prefix in ["\n", " \n", "\n\n\n", "\t\n \n"] {
            let text = format!("{prefix}{}", "w".repeat(60_000));
            let cut = truncate_lines_and_bytes(&text, 100, 2_000, "R");
            assert!(cut.clipped_wide, "{prefix:?}");
            assert!(cut.by_bytes, "{prefix:?}");
            assert!(
                cut.text.matches('w').count() >= 500,
                "{prefix:?}: only whitespace came back: {:?}",
                cut.text.chars().take(30).collect::<String>()
            );
            assert!(
                crate::util::text::json_escaped_len(&cut.text) <= 2_000,
                "{prefix:?}: {} B escaped",
                crate::util::text::json_escaped_len(&cut.text)
            );
            // The blank lines are real lines, counted with the clipped one, and each keeps its own
            // newline: the clipped line starts on a line of its own, not glued to the last blank.
            assert_eq!(cut.shown, prefix.lines().count() + 1, "{prefix:?}");
            assert_eq!(cut.total, prefix.lines().count() + 1, "{prefix:?}");
            let blanks: Vec<&str> = prefix.lines().collect();
            assert!(
                cut.text.starts_with(&format!("{}\n", blanks.join("\n"))),
                "{prefix:?}: {:?}",
                cut.text.chars().take(12).collect::<String>()
            );
        }
    }

    #[test]
    fn truncate_lines_and_bytes_still_leaves_a_wide_line_behind_text_alone() {
        // Text, then a blank, then a wide line: the text already answered.
        let text = format!("answer\n\n{}", "w".repeat(60_000));
        let cut = truncate_lines_and_bytes(&text, 100, 2_000, "R");
        assert_eq!(cut.text, "answer\n");
        assert!(!cut.clipped_wide);
        assert!(cut.by_bytes);
    }

    #[test]
    fn truncate_lines_and_bytes_says_which_limit_cut() {
        let lines: String = (0..50).map(|i| format!("line{i:02}\n")).collect();
        let by_lines = truncate_lines_and_bytes(&lines, 10, 10_000, "R");
        assert_eq!((by_lines.shown, by_lines.by_bytes), (10, false));
        let by_bytes = truncate_lines_and_bytes(&lines, 100, 30, "R");
        assert!(by_bytes.shown < 50 && by_bytes.by_bytes);
        let whole = truncate_lines_and_bytes(&lines, 100, 10_000, "R");
        assert_eq!((whole.shown, whole.by_bytes), (50, false));
    }

    #[test]
    fn truncate_lines_and_bytes_leaves_a_wide_line_that_is_not_first_alone() {
        // The lines before it already answered, and the next page starts AT the wide line, where
        // it will be the first line and get clipped. Clipping it here would hide the boundary.
        let text = format!("short\n{}\nlast", wide(5_000));
        let cut = truncate_lines_and_bytes(&text, 100, 1_000, "R");
        assert_eq!(cut.text, "short");
        assert_eq!((cut.shown, cut.total, cut.clipped_wide), (1, 3, false));
    }

    #[test]
    fn truncate_lines_and_bytes_budget_is_inclusive_in_raw_bytes() {
        let line = "z".repeat(1_000);
        let at = truncate_lines_and_bytes(&line, 100, 1_000, "R");
        assert!(!at.clipped_wide, "exactly the budget fits");
        assert_eq!(at.text, line);
        let under = truncate_lines_and_bytes(&line, 100, 999, "R");
        assert!(under.clipped_wide, "one byte over is clipped");
    }

    #[test]
    fn truncate_lines_and_bytes_measures_escaped_bytes_not_raw() {
        // 400 double quotes are 400 raw bytes and 800 escaped. Raw measurement would fit this
        // under 700; escaped measurement must not.
        let line = "\"".repeat(400);
        assert!(truncate_lines_and_bytes(&line, 100, 700, "R").clipped_wide);
        let fits = truncate_lines_and_bytes(&line, 100, 800, "R");
        assert!(
            !fits.clipped_wide && fits.text == line,
            "exactly 800 escaped bytes fits"
        );
    }

    #[test]
    fn truncate_lines_and_bytes_recuts_a_clipped_line_that_escapes_past_the_budget() {
        // The clip is made in raw bytes and measured escaped: a line of quotes doubles, so the
        // first cut is still too big and must be shrunk again.
        let line = format!("<{}>", "\"".repeat(10_000));
        let cut = truncate_lines_and_bytes(&line, 100, 2_000, "R");
        assert!(cut.clipped_wide);
        assert!(
            crate::util::text::json_escaped_len(&cut.text) <= 2_000,
            "escaped {} bytes",
            crate::util::text::json_escaped_len(&cut.text)
        );
    }

    #[test]
    fn truncate_lines_and_bytes_with_no_room_for_a_marker_returns_the_head_not_nothing() {
        // 20 B is under the ~45 B marker for remedy "R": no room, so the bare head.
        let cut = truncate_lines_and_bytes(&wide(5_000), 100, 20, "R");
        assert!(cut.clipped_wide);
        assert_eq!(cut.text.len(), 20);
        assert!(cut.text.starts_with("HEAD"));
        assert!(!cut.text.contains("bytes shown"));
    }

    #[test]
    fn truncate_lines_and_bytes_clips_on_char_boundaries() {
        // `€` is three bytes: a cut at a raw offset inside one would panic.
        let line = format!("{}\n", "€".repeat(5_000));
        let cut = truncate_lines_and_bytes(&line, 100, 1_000, "R");
        assert!(cut.clipped_wide && !cut.text.is_empty());
        assert!(cut.text.starts_with('€') && cut.text.ends_with('€'));
    }
    #[test]
    fn truncate_lines_and_bytes_charges_two_escaped_bytes_for_the_newline_between_lines() {
        // Three 3-byte lines: 3 + (2+3) + (2+3) = 13 escaped bytes. A separator charged as one
        // byte would total 11 and fit a budget of 12; charged as two it must not.
        let text = "aaa\nbbb\nccc";
        let at = truncate_lines_and_bytes(text, 100, 13, "R");
        assert_eq!((at.shown, at.text.as_str()), (3, text), "13 fits exactly");
        let under = truncate_lines_and_bytes(text, 100, 12, "R");
        assert_eq!(
            under.shown, 2,
            "12 does not: the separator escapes to two bytes"
        );
    }

    #[test]
    fn truncate_lines_and_bytes_budget_at_the_marker_reserve_boundary_still_marks_the_cut() {
        // For EVERY budget from 1 upward a clipped line fits it and is never empty; it carries a
        // marker exactly when the budget leaves room for one beside a character on each side, and
        // is the bare head otherwise. The boundary is the marker's own escaped length, computed
        // here from the format and not from a constant.
        let line = wide(5_000);
        let n = line.len();
        let marker_len = crate::util::text::json_escaped_len(&format!(
            "\n--- stdout: {n} of {n} bytes shown; R ---\n"
        ));
        for budget in 1..=(marker_len + 50) {
            let cut = truncate_lines_and_bytes(&line, 100, budget, "R");
            assert!(cut.clipped_wide, "budget {budget}");
            assert!(
                !cut.text.is_empty(),
                "budget {budget}: zero bytes of a non-empty line"
            );
            let escaped = crate::util::text::json_escaped_len(&cut.text);
            assert!(escaped <= budget, "budget {budget}: {escaped} B escaped");
            assert_eq!(
                cut.text.contains("bytes shown"),
                budget > marker_len + 1,
                "budget {budget} (marker is {marker_len} B)"
            );
        }
    }
    #[test]
    fn truncate_lines_and_bytes_uses_nearly_all_of_the_budget_for_a_clipped_line() {
        // A clip must show about as much as fits, for ASCII and for the units that serialize to
        // 2, 3 and 6 bytes alike. The slack allowed is one character per side (up to 5 B each) and
        // the marker's digit width: about 12 B. A guessed reserve left up to a QUARTER unused.
        let budget = 10_000;
        for text in [
            wide(30_000),
            "\"".repeat(30_000),
            "\u{1}".repeat(30_000),
            "€".repeat(10_000),
        ] {
            let cut = truncate_lines_and_bytes(&text, 100, budget, "R");
            let kept = crate::util::text::json_escaped_len(&cut.text);
            assert!(kept <= budget, "{kept} B escaped");
            assert!(kept + 20 >= budget, "kept {kept} of {budget}: under-filled");
        }
    }

    // -- detect_terminal_filter --

    #[test]
    fn terminal_filter_grep() {
        let pos = detect_terminal_filter("cargo build 2>&1 | grep error");
        assert!(pos.is_some());
    }

    #[test]
    fn terminal_filter_head() {
        let pos = detect_terminal_filter("cat big_file.log | head -20");
        assert!(pos.is_some());
    }

    #[test]
    fn terminal_filter_tail() {
        let pos = detect_terminal_filter("journalctl | tail -100");
        assert!(pos.is_some());
    }

    #[test]
    fn terminal_filter_no_pipe() {
        assert!(detect_terminal_filter("cargo build").is_none());
    }

    #[test]
    fn terminal_filter_non_filter_pipe() {
        // Second stage is not a known filter
        assert!(detect_terminal_filter("cat file | cargo install").is_none());
    }

    #[test]
    fn terminal_filter_quoted_pipe_ignored() {
        // Pipe inside quotes is not a real pipe
        assert!(detect_terminal_filter("echo 'foo | bar'").is_none());
    }

    #[test]
    fn terminal_filter_nested_filters_last_wins() {
        // cmd | sed | grep  →  finds the grep (last) pipe
        let cmd = "cat file | sed 's/x/y/' | grep foo";
        let pos = detect_terminal_filter(cmd);
        assert!(pos.is_some());
        // The position should be the second pipe (before grep), not the first
        let pipe_pos = pos.unwrap();
        assert!(cmd[pipe_pos + 1..].trim_start().starts_with("grep"));
    }

    #[test]
    fn terminal_filter_returns_pipe_position() {
        let cmd = "cargo build | grep error";
        let pos = detect_terminal_filter(cmd).unwrap();
        // Character at pipe_pos should be '|'
        assert_eq!(&cmd[pos..pos + 1], "|");
    }

    #[test]
    fn terminal_filter_logical_or_not_a_pipe() {
        // || is logical OR, not a pipeline — should not trigger tee injection
        assert!(detect_terminal_filter("ls || grep foo").is_none());
    }

    #[test]
    fn terminal_filter_path_prefixed_filter() {
        // /usr/bin/grep should be recognized as grep
        let pos = detect_terminal_filter("ls | /usr/bin/grep foo");
        assert!(pos.is_some());
    }

    #[test]
    fn bash_stderr_pipe_not_treated_as_filter() {
        // |& is bash's stderr pipe — the & becomes part of the filter name
        // ("&grep"), which doesn't match any known filter, so correctly returns None
        assert!(detect_terminal_filter("cmd |& grep foo").is_none());
    }
    #[test]
    fn first_pipe_is_the_producers_pipe_in_a_chain() {
        let cmd = "seq 1 3 | grep 2 | head -1";
        assert_eq!(tee_splice_point(cmd), Some(8));
        // A single pipe: first and last coincide.
        let single = "seq 1 3 | head -1";
        assert_eq!(tee_splice_point(single), detect_terminal_filter(single));
        // Quote-aware: the quoted `|` is data, the first real pipe is the splice point.
        let quoted = "echo 'a|b' | grep a | head -1";
        assert_eq!(tee_splice_point(quoted), quoted.find("| grep"));
        // `||` is not a pipe.
        let or = "a || b | grep x | head -1";
        assert_eq!(tee_splice_point(or), or.find("| grep"));
    }

    #[test]
    fn first_pipe_does_not_qualify_a_command_whose_last_stage_is_not_a_filter() {
        assert_eq!(tee_splice_point("a | grep x | cargo run"), None);
        assert_eq!(tee_splice_point("cargo build"), None);
    }

    #[test]
    fn first_pipe_leaves_a_stderr_pipe_chain_untouched() {
        // `|&` as the FIRST pipe: stderr is piped too, so the command is left alone.
        assert_eq!(tee_splice_point("a |& grep x | head -1"), None);
    }

    #[test]
    fn a_list_after_the_first_pipe_means_no_splice_and_no_fallback() {
        // The text after the first pipe holds a second command list: grouping it behind the tee would
        // feed `c` the producer's stream. There is no fallback to the last pipe either (that captured
        // a different segment's stream while the first command's trimmed output was lost): the command
        // runs untouched.
        assert_eq!(tee_splice_point("a | b; c | head -1"), None);
        assert_eq!(tee_splice_point("a | b && c | head -1"), None);
        assert_eq!(tee_splice_point("a | grep x | head -1; echo done"), None);
        assert_eq!(tee_splice_point("a | grep x | cat; echo | head -1"), None);
    }
    /// R18: the structural scan is not a shell parser, so `tee_splice_point` asks the shell. A
    /// candidate whose ORIGINAL does not parse, or whose SPLICE does not, is not spliced; a normal
    /// one is.
    #[cfg(unix)]
    #[test]
    fn the_parse_guard_declines_what_the_shell_would_reject() {
        // Passes every structural condition (one pipeline after the first pipe, a filter last,
        // balanced quotes) but the original has a stray `)`: it does not parse, so it is not spliced.
        let unparsable = "seq 3 | head -1 )";
        assert!(
            !shell_parses(unparsable),
            "the premise: the shell rejects it"
        );
        assert_eq!(tee_splice_point(unparsable), None);
        // The original parses, the splice does not (the scan reads the `|` inside the nested string
        // as top-level): not spliced.
        let fooled = r#"echo "$(printf '%s' "a|b")" | head -1"#;
        assert!(shell_parses(fooled), "the premise: the original parses");
        let at = fooled.find("a|b").unwrap() + 1;
        assert!(
            !shell_parses(&splice_tee(
                fooled,
                at,
                "/dev/null",
                0,
                AfterFilter::Drain(0),
                None
            )),
            "the premise: splicing there does not parse"
        );
        assert_eq!(tee_splice_point(fooled), None);
        // A normal candidate: spliced, and its splice parses.
        let normal = "seq 3 | grep 2 | head -1";
        assert_eq!(tee_splice_point(normal), normal.find("| grep"));
        assert!(shell_parses(&splice_tee(
            normal,
            normal.find("| grep").unwrap(),
            "/dev/null",
            0,
            AfterFilter::Drain(0),
            None
        )));
    }

    /// The parse check must not RUN anything: `set -n` reads and parses and executes nothing. A
    /// command that would create a file creates none while `tee_splice_point` decides, and does when
    /// run for real (so the sentinel is evidence).
    #[cfg(unix)]
    #[test]
    fn the_parse_guard_never_runs_the_command() {
        let dir = tempfile::tempdir().unwrap();
        let sentinel = dir.path().join("SENTINEL");
        let cmd = format!("touch '{}' | grep x | head -1", sentinel.display());
        assert!(
            tee_splice_point(&cmd).is_some(),
            "the premise: a real candidate"
        );
        assert!(
            !sentinel.exists(),
            "the parse check must not execute the command"
        );
        // Control: run for real, the sentinel appears.
        std::process::Command::new("sh")
            .args(["-c", &cmd])
            .status()
            .unwrap();
        assert!(
            sentinel.exists(),
            "the control: the command does create it when run"
        );
    }

    #[test]
    fn tee_splice_point_decides_from_the_depth_zero_pipes() {
        // (command, the text the splice `|` starts, or None when the command runs untouched)
        for (cmd, want) in [
            ("seq 1 3 | head -1", Some("| head")),
            ("seq 1 3 | grep 2 | head -1", Some("| grep")),
            ("echo 'a|b' | grep a | head -1", Some("| grep")),
            ("a || b | grep x | head -1", Some("| grep")),
            ("a |& grep x | head -1", None),
            ("a | grep x | cargo run", None),
            ("cargo build", None),
            // A group or substitution that holds a pipe nests it: splice at a pipe outside it only.
            ("(seq 1 5 | grep 2) | head -1", Some("| head")),
            ("(seq 1 5 | head -1)", None),
            ("echo $(seq 3 | head -1)", None),
            ("echo $(seq 1 5 | wc -l) | grep 5 | head -1", Some("| grep")),
            ("echo $((1|2)) | grep 3 | head -1", Some("| grep")),
            ("echo `seq 3 | head -1`", None),
            ("echo `seq 3 | wc -l` | grep 3 | head -1", Some("| grep")),
            ("{ seq 1 5 | grep 4; } | head -1", Some("| head")),
            ("{ seq 1 5 | head -1; }", None),
            // A prefix list is fine: the first pipe is at depth 0 and the rest is one pipeline.
            ("cd /tmp && seq 1 1000 | grep 7 | head -2", Some("| grep")),
            // A `;` / `&&` after the first pipe is a list, not one pipeline.
            ("a | grep x | head -1; echo done", None),
            ("a | b && c | head -1", None),
            // A buffer ref: `resolve_refs` may turn the capture off, so none is promised.
            ("seq 3 | grep 1 | head -1; grep y @cmd_abc", None),
            ("cat @cmd_abc | grep 1 | head -1", None),
            // The words of a comment hold no quote and no pipe; one after the pipe still ends it.
            ("# run it's\nseq 3 | head -1", Some("| head")),
            ("true # a | b\nseq 3 | head -1", Some("| head")),
            ("seq 3 | head -1 # it's", None),
            // The scan reads a pipe here as top-level, and the shell rejects the splice (R18): none.
            (r#"echo "$(printf '%s' "a|b")" | head -1"#, None),
            ("(echo }; seq 3 | grep 1) | head -1", None),
        ] {
            let want = want.map(|marker| cmd.find(marker).expect(marker));
            assert_eq!(tee_splice_point(cmd), want, "{cmd}");
        }
        // `<( )` is not POSIX. Rule 6: a `sh` that rejects it (dash, the Ubuntu `sh`) leaves the command
        // untouched, and one that parses it (bash) splices at the `|` outside both substitutions.
        let cmd = "diff <(seq 3 | sort) <(seq 3) | head -1";
        let want = shell_parses("true <(true)").then(|| cmd.find("| head").expect("| head"));
        assert_eq!(tee_splice_point(cmd), want, "{cmd}");
    }

    /// The plan names where the producer begins only when its status can be recorded around it. A
    /// compound command passes the structural check (its last segment is a bare `fi` or `done`), the
    /// shell rejects the wrapped text, and the plan keeps the plain splice: the capture is not lost.
    #[cfg(unix)]
    #[test]
    fn plan_tee_splice_finds_the_producer_the_status_wrapper_goes_around() {
        // (command, the text the producer starts at, or None when it runs as written)
        for (cmd, want) in [
            ("seq 1 3 | head -1", Some("seq 1 3")),
            (
                "cd /tmp && seq 1 1000 | grep 7 | head -2",
                Some("seq 1 1000"),
            ),
            ("FOO=1 seq 3 | head -1", Some("FOO=1 seq 3")),
            ("(seq 3; seq 2) | head -1", Some("(seq 3; seq 2)")),
            ("{ seq 3; seq 2; } | head -1", None),
            ("! seq 3 | head -1", None),
            ("if true; then seq 3; fi | head -1", None),
            ("for i in 1 2; do seq $i; done | head -1", None),
        ] {
            let plan = plan_tee_splice(cmd).unwrap_or_else(|| panic!("no capture: {cmd}"));
            assert_eq!(Some(plan.pipe_pos), tee_splice_point(cmd), "{cmd}");
            let want = want.map(|text| cmd.find(text).expect(text));
            assert_eq!(plan.producer_start, want, "{cmd}");
        }
    }

    #[test]
    fn subshell_producer_has_a_status_wrapper() {
        for (command, producer) in [
            ("(printf x; exit 7) | grep x", "(printf x; exit 7)"),
            (
                "printf before; (printf x; exit 7) | grep x",
                "(printf x; exit 7)",
            ),
            (
                "true && (printf '('; (exit 7)) | grep x",
                "(printf '('; (exit 7))",
            ),
        ] {
            let plan = plan_tee_splice(command).expect(command);
            assert_eq!(plan.producer_start, command.find(producer), "{command}");
        }
    }

    /// With a status file the splice wraps the producer command alone, behind the head of the list it
    /// belongs to; without one, or at an offset that is not a character boundary, it is the plain shape.
    #[test]
    fn splice_tee_wraps_only_the_producer_when_given_a_status_file() {
        let cmd = "cd /tmp && seq 1 3 | grep 2 | head -1";
        let pipe = cmd.find("| grep").unwrap();
        let start = cmd.find("seq").unwrap();
        let status = ProducerStatus { start, path: "/st" };
        let wrapped = splice_tee(cmd, pipe, "/cap", 0, AfterFilter::Drain(0), Some(status));
        assert!(
            wrapped.starts_with(
                "cd /tmp && { seq 1 3; s=$?; echo $s >| '/st'; exit $s; } | ( trap '' XFSZ;"
            ),
            "{wrapped}"
        );
        assert!(wrapped.contains("| { grep 2 | head -1\ns=$?;"), "{wrapped}");
        let plain = splice_tee(cmd, pipe, "/cap", 0, AfterFilter::Drain(0), None);
        assert!(
            plain.starts_with("cd /tmp && seq 1 3 | ( trap '' XFSZ;"),
            "{plain}"
        );
        assert!(!plain.contains("echo $?"), "{plain}");
        // Byte 1 of `é | head` is inside the `é`: no wrapper rather than a panic.
        let off_boundary = splice_tee(
            "é | head",
            3,
            "/cap",
            0,
            AfterFilter::Drain(0),
            Some(ProducerStatus {
                start: 1,
                path: "/st",
            }),
        );
        assert!(!off_boundary.contains("echo $?"), "{off_boundary}");
    }

    /// The background shape (`AfterFilter::StopTee`) parses wherever the drain shape does: the two
    /// differ only in fixed text around `tee` and around the filter, and `tee_splice_point` parse-checks
    /// the drain shape alone. The `tee` stage alone records `end`, and the group's EXIT trap stops `tee`.
    #[test]
    fn splice_tee_stop_tee_shape_parses_and_names_the_record() {
        let cmd = "cd /tmp && tail -f log | grep -m1 ready # done";
        let pipe = cmd.find("| grep").unwrap();
        let start = cmd.find("tail").unwrap();
        let stop = splice_tee(
            cmd,
            pipe,
            "/cap",
            0,
            AfterFilter::StopTee("/rec"),
            Some(ProducerStatus { start, path: "/st" }),
        );
        assert!(shell_parses(&stop), "{stop}");
        assert!(
            stop.contains(
                "; exec 2>/dev/null; sh -c 'echo $$ >> \"$0\"; { read -r head; read -r first; } < \"$0\"; \
                 [ \"$first\" = stop ] && exit 1; exec tee \"$1\"' '/rec' '/cap' \
                 && echo end >> '/rec' ) | { trap '{ [ -f \"/rec\" ] && echo stop >> \"/rec\"; "
            ),
            "{stop}"
        );
        assert!(
            stop.ends_with(
                "; } >/dev/null 2>&1 || :' EXIT; grep -m1 ready # done\ns=$?; exit $s; }"
            ),
            "{stop}"
        );
        assert!(!stop.contains("head -c"), "{stop}");
    }

    /// R19 + R23: the timeout path replays a filter only when the replay is provably pure. Every rule
    /// has rows, each refused row names the reason of the rule that must fire, the reviewers' shapes
    /// are all refused, and the plain filters stay replayable.
    #[test]
    fn filter_is_replayable_refuses_every_shape_whose_replay_could_differ_or_repeat_an_effect() {
        let ok = |prefix: &str, filter: &str| filter_is_replayable(prefix, filter).is_ok();
        // Plain filters, with a plain producer.
        for filter in [
            "grep 77",
            "grep -o 'a.b' | head -3",
            "sort -n | uniq -c | head -5",
            "sed -n 1,5p",
            "cut -d, -f2 | sort -u",
            "wc -l",
            "tr a-z A-Z | head",
            "sort | uniq -c | head",
            "grep -v x | sort -u | head -n 5",
            "sed -n '1,5p'",
            "cut -d, -f2 | tr a-z A-Z",
            "uniq -c -f 2",
            "rg -n foo",
            "grep -o x | sort",
            "grep -e x -e y",
            "head -5",
            "tail -n +3",
            "grep -C2 -m 5 foo",
            "grep --color=never foo",
            "sort -k2,2n -t,",
            // A prefix that only sets the locale or how the filter runs.
            "LC_ALL=C sort",
            "env LANG=C head -2",
            "timeout -k 1 2 grep --line-buffered x",
            "stdbuf -oL grep x | nice -n 5 head",
        ] {
            assert!(
                ok("seq 1 10", filter),
                "{filter:?} must be replayable: {:?}",
                filter_is_replayable("seq 1 10", filter)
            );
        }
        assert!(
            ok("sh -c 'seq 1 9; sleep 30'", "grep 7"),
            "a quoted list is one word"
        );
        assert!(
            ok("cargo test 2>&1", "grep FAILED"),
            "a producer redirect is not a list"
        );

        // The reason each rule gives, as a substring of its text.
        const PREFIX: &str = "before the first pipe";
        const NOT_ONE: &str = "the filter is not one pipeline";
        const EXPAND: &str = "expansion or redirection";
        const NAMES: &str = "names `system`";
        const NOT_TERMINAL: &str = "terminal filters";
        const FLAG: &str = "is not known to be pure";
        const AWK: &str = "programming language";
        const PATH: &str = "path-qualified";
        const OPERAND: &str = "operand";
        const SED: &str = "sed script";
        const PREFIX_WORD: &str = "before the filter";
        for (prefix, filter, reason) in [
            // Rule 1: the producer side sets context the replay would not have.
            ("P=77; (seq 1 1000; sleep 30)", "grep \"$P\"", PREFIX),
            ("P=77; seq 1 9", "grep 7", PREFIX),
            ("cd sub && cat f", "grep -f pats", PREFIX),
            ("export LC_ALL=C; seq 1 9", "sort", PREFIX),
            ("false || seq 1 9", "grep 7", PREFIX),
            ("(seq 1 1000; sleep 30)", "grep 77", PREFIX),
            // The filter itself must be one pipeline (`is_one_pipeline` refuses every backtick).
            ("seq 1 9", "grep x; rm y", NOT_ONE),
            ("seq 1 9", "grep `cat pat`", NOT_ONE),
            // Rule 2: expansion, redirection, named effects.
            ("seq 1 9", "grep \"$P\"", EXPAND),
            ("seq 1 9", "grep x > out", EXPAND),
            ("seq 1 9", "grep -f - <pats", EXPAND),
            ("seq 1 9", "awk '{print $1}' | head", EXPAND),
            ("seq 1 9", "awk '{system(\"rm x\")}'", NAMES),
            ("seq 1 9", "awk '{getline l}'", NAMES),
            ("seq 1 9", "sed --in-place s/a/b/", NAMES),
            ("seq 1 9", "sort --output=f", NAMES),
            // Rule 3: every stage is a terminal filter.
            ("cat urls", "xargs -n1 curl -X POST | grep ok", NOT_TERMINAL),
            (
                "seq 1 9",
                "xargs -I{} touch touched{} | grep x",
                NOT_TERMINAL,
            ),
            ("seq 1 9", "tee copy | grep x", NOT_TERMINAL),
            ("seq 1 9", "grep x | (head -1)", NOT_TERMINAL),
            // A prefix that can load other code, write a file, take rights or run another program.
            ("seq 1 9", "PATH=. sort", PREFIX_WORD),
            ("seq 1 9", "env LD_PRELOAD=./x.so sort", PREFIX_WORD),
            ("seq 1 9", "RIPGREP_CONFIG_PATH=c rg x", PREFIX_WORD),
            ("seq 1 9", "grep x | env -Stouch head", PREFIX_WORD),
            ("seq 1 9", "time -o f sort", PREFIX_WORD),
            ("seq 1 9", "sudo head -1", PREFIX_WORD),
            ("seq 1 9", "nice sudo head -1", PREFIX_WORD),
            ("seq 1 9", "! grep x", PREFIX_WORD),
            ("seq 1 9", "grep x |& head", NOT_TERMINAL),
            // R23: a bare name is required; `/usr/bin/grep` was replayable before R23, on purpose
            // no longer: a path names some program, not necessarily the coreutil.
            ("seq 1 9", "./sort", PATH),
            ("seq 1 9", "/usr/bin/grep x", PATH),
            ("seq 1 9", "tools/grep x | bin/head", PATH),
            // R23: awk is never replayable.
            ("seq 1 9", "awk '{print}'", AWK),
            ("seq 1 9", "awk -d 'NR==1'", AWK),
            ("seq 1 9", "awk --profile 1", AWK),
            ("seq 1 9", "awk -F: -v n=2 'NR==n'", AWK),
            ("seq 1 9", "awk -f prog.awk", AWK),
            ("seq 1 9", "awk '{print | \"sh\"}'", AWK),
            // R23: the allowlist. Abbreviated long options (getopt_long accepts any unambiguous
            // prefix) and every flag not listed for its command are refused.
            ("seq 1 9", "sort --out=f", FLAG),
            ("seq 1 9", "sort --comp=gzip", FLAG),
            ("seq 1 9", "sort --compress-program=gzip", FLAG),
            ("seq 1 9", "sort -o f", FLAG),
            ("seq 1 9", "sort -uo out", FLAG),
            ("seq 1 9", "sort -T /tmp", FLAG),
            ("seq 1 9", "sed --in s/x/xx/ f", FLAG),
            ("seq 1 9", "sed --fi=script", FLAG),
            ("seq 1 9", "sed -i s/a/b/ f", FLAG),
            ("seq 1 9", "sed -i.bak s/a/b/ f", FLAG),
            ("seq 1 9", "sed -ni p", FLAG),
            ("seq 1 9", "sed -f script", FLAG),
            ("seq 1 9", "tail -f", FLAG),
            ("seq 1 9", "tail --follow", FLAG),
            ("seq 1 9", "rg --pre ./x foo", FLAG),
            ("seq 1 9", "grep --colo=never foo", FLAG),
            // R23: operands beyond what the command reads from its input name files.
            ("seq 1 9", "uniq in out", OPERAND),
            ("seq 1 9", "uniq - out", OPERAND),
            ("seq 1 9", "uniq -c -f 2 -", OPERAND),
            ("seq 1 9", "sort file", OPERAND),
            ("seq 1 9", "grep x file", OPERAND),
            ("seq 1 9", "grep -e x file", OPERAND),
            // A sed script holding a letter of a command that writes, runs or reads a file.
            ("seq 1 9", "sed 's/a/b/w out'", SED),
            ("seq 1 9", "sed '1e touch x'", SED),
            ("seq 1 9", "sed -e 'W out'", SED),
            ("seq 1 9", "sed '1r other'", SED),
        ] {
            let got = filter_is_replayable(prefix, filter);
            assert!(
                got.as_ref().is_err_and(|why| why.contains(reason)),
                "{prefix:?} | {filter:?} must be refused for {reason:?}, got {got:?}"
            );
        }
        // A refused flag is named, with its command.
        assert_eq!(
            filter_is_replayable("seq 1 9", "sort --out=f").unwrap_err(),
            "flag `--out=f` of `sort` is not known to be pure"
        );
        // Every terminal filter but awk has an allowlist entry, so no capturable filter falls through
        // to a default.
        for name in TERMINAL_FILTERS {
            assert_eq!(
                PURE_FILTERS.iter().any(|entry| entry.name == *name),
                *name != "awk",
                "{name}"
            );
        }
    }

    /// A page that is cut says so in the record, or the backstop may cut it a second time: when
    /// lines are left out, and when the only line is clipped.
    #[test]
    fn a_page_of_a_read_records_that_it_was_cut() {
        let record = |stdout: &str| {
            let page = summarize_read_within(stdout, "", 0, &SummaryBudget::default());
            page[crate::tools::core::types::CUT_FIELDS_KEY].clone()
        };
        assert_eq!(record(&"let x = 1;\n".repeat(5_000)), json!(["stdout"]));
        assert_eq!(record(&"x".repeat(60_000)), json!(["stdout"]));
        assert_eq!(record("let x = 1;\n"), Value::Null);
    }

    #[test]
    fn truncate_lines_and_bytes_never_exceeds_budget_after_thousands_of_blank_lines() {
        let blanks_and_wide = format!("{}{}\n", "\n".repeat(5_000), "w".repeat(60_000));
        let blanks_and_short = format!("{}let x = 1;\n", "\n".repeat(5_000));
        for text in [&blanks_and_wide, &blanks_and_short] {
            for budget in 9_800..=9_805 {
                let cut = truncate_lines_and_bytes(text, usize::MAX, budget, "R");
                let escaped = crate::util::text::json_escaped_len(&cut.text);
                assert!(
                    escaped <= budget,
                    "escaped {escaped} > budget {budget} (shown={}, clipped_wide={})",
                    cut.shown,
                    cut.clipped_wide
                );
                assert!(!cut.text.is_empty());
            }
        }
    }
}
