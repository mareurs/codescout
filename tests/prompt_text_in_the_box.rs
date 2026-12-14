//! The gate checks that keep the box text files and the segmented prompt sources consistent
//! (`docs/superpowers/specs/2026-12-13-prompt-text-in-the-box-design.md`).
//!
//! Each check is a pure function over `(path, text)` pairs, so it runs on synthetic input in
//! the tests below and on the checkout in `the_checkout_passes_all_three_checks`.
//!
//! 1. `box_text_left_in_source`: a line that moved into a box text file is no longer in a source.
//! 2. `box_pairing`: every `@box` segment has exactly one text file, and every text file has a
//!    `@box` segment.
//! 3. `duplicate_segment_names`: a segment name is used once across all sources.

use codescout::markdown::prompt_assembly::{box_segments, BOX_TEXT_DIR, PROMPT_SOURCES};
use codescout::markdown::prompt_markers::seg_marker_name;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// A line shorter than this many non-space characters is too common to mean "moved".
const MIN_LINE_CHARS: usize = 20;

/// `(path, text)`.
type Files = [(String, String)];

/// `true` when a text line is substantive: long enough, not a heading, not an HTML comment line.
fn counts_for_check_1(trimmed: &str) -> bool {
    let chars = trimmed.chars().filter(|c| !c.is_whitespace()).count();
    chars >= MIN_LINE_CHARS
        && !trimmed.starts_with('#')
        && !(trimmed.starts_with("<!--") && trimmed.ends_with("-->"))
}

/// Check 1: every substantive line of a box text file that a source still holds, as
/// `text:line is also in source:line`. The text moved; the source must not keep a copy.
fn box_text_left_in_source(texts: &Files, sources: &Files) -> Vec<String> {
    let mut out = Vec::new();
    for (text_path, text) in texts {
        for (ti, tline) in text.lines().enumerate() {
            let tline = tline.trim();
            if !counts_for_check_1(tline) {
                continue;
            }
            for (src_path, src) in sources {
                for (si, sline) in src.lines().enumerate() {
                    if sline.trim() == tline {
                        out.push(format!(
                            "{text_path}:{} is also in {src_path}:{}: {tline}",
                            ti + 1,
                            si + 1
                        ));
                    }
                }
            }
        }
    }
    out
}

/// The file stem of a box text path: the segment it fills.
fn text_segment(path: &str) -> &str {
    Path::new(path)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or(path)
}

/// Check 2: each `@box` segment has exactly one text file `<segment>.md`; each text file's stem
/// is a `@box` segment of some source.
fn box_pairing(texts: &Files, sources: &Files) -> Vec<String> {
    let mut out = Vec::new();
    let mut boxed: BTreeMap<String, String> = BTreeMap::new();
    for (src_path, src) in sources {
        for (name, line) in box_segments(src) {
            let place = format!("{src_path}:{line}");
            let found: Vec<&str> = texts
                .iter()
                .filter(|(p, _)| text_segment(p) == name)
                .map(|(p, _)| p.as_str())
                .collect();
            match found.len() {
                0 => out.push(format!(
                    "{place}: segment `{name}` is `@box` but has no text file"
                )),
                1 => {}
                _ => out.push(format!(
                    "{place}: segment `{name}` has {} text files: {}",
                    found.len(),
                    found.join(", ")
                )),
            }
            boxed.insert(name, place);
        }
    }
    for (path, _) in texts {
        if !boxed.contains_key(text_segment(path)) {
            out.push(format!(
                "{path}: no source has a `@box` segment of that name"
            ));
        }
    }
    out
}

/// Check 3: a segment name used more than once across all sources, with every place.
fn duplicate_segment_names(sources: &Files) -> Vec<String> {
    let mut places: BTreeMap<&str, Vec<String>> = BTreeMap::new();
    for (path, text) in sources {
        for (i, line) in text.lines().enumerate() {
            if let Some(name) = seg_marker_name(line) {
                places
                    .entry(name)
                    .or_default()
                    .push(format!("{path}:{}", i + 1));
            }
        }
    }
    places
        .into_iter()
        .filter(|(_, at)| at.len() > 1)
        .map(|(name, at)| {
            format!(
                "segment `{name}` is used {} times: {}",
                at.len(),
                at.join(", ")
            )
        })
        .collect()
}

fn f(path: &str, text: &str) -> (String, String) {
    (path.to_string(), text.to_string())
}

#[test]
fn check_1_finds_a_box_line_still_in_the_source() {
    let texts = [f(
        "files/k/a.md",
        "Intro line that is short.\nNever pipe unbounded run_command output.\n",
    )];
    let sources = [f(
        "src/s.md",
        "<!-- @seg a -->\n  Never pipe unbounded run_command output.  \n",
    )];
    let got = box_text_left_in_source(&texts, &sources);
    assert_eq!(got.len(), 1, "{got:?}");
    assert!(got[0].contains("files/k/a.md:2"), "{got:?}");
    assert!(got[0].contains("src/s.md:2"), "{got:?}");
}

#[test]
fn check_1_skips_headings_and_comment_lines() {
    let both = "## Path-relative annotation\n<!-- serves: doc.update, doc.create -->\n";
    let got = box_text_left_in_source(&[f("files/k/a.md", both)], &[f("src/s.md", both)]);
    assert!(got.is_empty(), "{got:?}");
    // The skip is for those two shapes only: the same words as prose count.
    let prose = "Path-relative annotation serves doc.update\n";
    let got = box_text_left_in_source(&[f("files/k/a.md", prose)], &[f("src/s.md", prose)]);
    assert_eq!(got.len(), 1, "{got:?}");
}

#[test]
fn check_1_skips_short_lines() {
    // 19 non-space characters: skipped. 20: counted (spaces do not count).
    let nineteen = "abcdefghij klmnopqrs";
    let twenty = "abcdefghij klmnopqrst";
    assert_eq!(nineteen.chars().filter(|c| !c.is_whitespace()).count(), 19);
    assert_eq!(twenty.chars().filter(|c| !c.is_whitespace()).count(), 20);
    let got = box_text_left_in_source(&[f("t/a.md", nineteen)], &[f("s.md", nineteen)]);
    assert!(got.is_empty(), "{got:?}");
    let got = box_text_left_in_source(&[f("t/a.md", twenty)], &[f("s.md", twenty)]);
    assert_eq!(got.len(), 1, "{got:?}");
}

#[test]
fn check_2_finds_a_box_without_text() {
    let sources = [f("src/s.md", "<!-- @seg a -->\n<!-- @box -->\n")];
    let got = box_pairing(&[], &sources);
    assert_eq!(got.len(), 1, "{got:?}");
    assert!(
        got[0].contains("`a`") && got[0].contains("src/s.md:1"),
        "{got:?}"
    );
}

#[test]
fn check_2_finds_a_text_without_box() {
    let sources = [f("src/s.md", "<!-- @seg a -->\nA\n")];
    let texts = [f("files/k/a.md", "A\n"), f("files/k/orphan.md", "O\n")];
    let got = box_pairing(&texts, &sources);
    // `a` is not a `@box` segment either, so both texts are unpaired.
    assert_eq!(got.len(), 2, "{got:?}");
    assert!(
        got.iter().any(|l| l.contains("files/k/orphan.md")),
        "{got:?}"
    );
    assert!(got.iter().any(|l| l.contains("files/k/a.md")), "{got:?}");
}

#[test]
fn check_2_finds_two_texts_for_one_box() {
    let sources = [f("src/s.md", "<!-- @seg a -->\n<!-- @box -->\n")];
    let texts = [f("files/k1/a.md", "1\n"), f("files/k2/a.md", "2\n")];
    let got = box_pairing(&texts, &sources);
    assert_eq!(got.len(), 1, "{got:?}");
    assert!(
        got[0].contains("files/k1/a.md") && got[0].contains("files/k2/a.md"),
        "{got:?}"
    );
}

#[test]
fn check_2_passes_a_matched_pair() {
    let sources = [f(
        "src/s.md",
        "<!-- @seg a -->\n<!-- @box -->\n<!-- @seg b -->\nB\n",
    )];
    let got = box_pairing(&[f("files/k/a.md", "A\n")], &sources);
    assert!(got.is_empty(), "{got:?}");
}

#[test]
fn check_3_finds_a_name_used_in_two_files() {
    let sources = [
        f(
            "src/one.md",
            "<!-- @seg a -->\nA\n<!-- @seg only-one -->\nX\n",
        ),
        f("src/two.md", "<!-- @seg a -->\nA2\n"),
    ];
    let got = duplicate_segment_names(&sources);
    assert_eq!(got.len(), 1, "{got:?}");
    assert!(
        got[0].contains("`a`")
            && got[0].contains("src/one.md:1")
            && got[0].contains("src/two.md:1"),
        "{got:?}"
    );
    // The same name twice in one file counts too.
    let got = duplicate_segment_names(&[f("s.md", "<!-- @seg a -->\n<!-- @seg a -->\n")]);
    assert_eq!(got.len(), 1, "{got:?}");
}

/// Every `*.md` in a folder directly under `files_dir`, as `(repo-relative path, text)`.
fn read_texts(root: &Path) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let Ok(keys) = std::fs::read_dir(root.join(BOX_TEXT_DIR)) else {
        return out; // no text file has moved yet
    };
    for key in keys.flatten().filter(|k| k.path().is_dir()) {
        for file in std::fs::read_dir(key.path()).unwrap().flatten() {
            let path: PathBuf = file.path();
            if path.extension().and_then(|e| e.to_str()) == Some("md") {
                let rel = path
                    .strip_prefix(root)
                    .unwrap()
                    .to_string_lossy()
                    .replace('\\', "/");
                let text = std::fs::read_to_string(&path).unwrap();
                out.push((rel, text));
            }
        }
    }
    out.sort();
    out
}

#[test]
fn the_checkout_passes_all_three_checks() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let sources: Vec<(String, String)> = PROMPT_SOURCES
        .iter()
        .map(|p| {
            let text = std::fs::read_to_string(root.join(p))
                .unwrap_or_else(|e| panic!("cannot read source {p}: {e}"));
            (p.to_string(), text)
        })
        .collect();
    let texts = read_texts(&root);

    // The population is not empty: a check over zero sources passes over nothing.
    assert_eq!(
        sources.len(),
        16,
        "PROMPT_SOURCES is the 16 segmented files"
    );
    for (path, text) in &sources {
        assert!(
            text.lines().any(|l| seg_marker_name(l).is_some()),
            "{path} holds no `@seg` segment"
        );
    }

    let left = box_text_left_in_source(&texts, &sources);
    assert!(
        left.is_empty(),
        "box text still in a source:\n  {}",
        left.join("\n  ")
    );
    let pairing = box_pairing(&texts, &sources);
    assert!(
        pairing.is_empty(),
        "@box and text files disagree:\n  {}",
        pairing.join("\n  ")
    );
    let dups = duplicate_segment_names(&sources);
    assert!(
        dups.is_empty(),
        "segment names repeat:\n  {}",
        dups.join("\n  ")
    );
}
