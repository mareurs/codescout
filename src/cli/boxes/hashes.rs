//! The `files/<key>/hidden.sha256` format: `sha256sum` lines, `<hex>  <name>`.

use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::fmt::Write;

// Used by Task 3 (attach_step writes) and Task 4 (reads).
#[allow(dead_code)]
pub(super) const HASH_FILE: &str = "hidden.sha256";

/// Parse `sha256sum` lines into name -> lowercase hex. Accepts the binary
/// marker (`<hex> *<name>`); blank lines are skipped.
#[allow(dead_code)]
pub(super) fn parse(text: &str) -> Result<BTreeMap<String, String>, String> {
    let mut out = BTreeMap::new();
    let mut seen: BTreeMap<String, (usize, ())> = BTreeMap::new();
    for (i, line) in text.lines().enumerate() {
        if line.trim().is_empty() {
            continue;
        }
        let n = i + 1;
        let (hex, rest) = line
            .split_at_checked(64)
            .ok_or_else(|| format!("{HASH_FILE} line {n}: expected `<64 hex digits>  <name>`"))?;
        if !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err(format!(
                "{HASH_FILE} line {n}: the digest is not 64 hex digits"
            ));
        }
        let name = rest
            .strip_prefix("  ")
            .or_else(|| rest.strip_prefix(" *"))
            .filter(|s| !s.is_empty())
            .ok_or_else(|| {
                format!(
                    "{HASH_FILE} line {n}: the digest must be followed by two spaces and a name"
                )
            })?;
        if let Some((first, _)) = seen.insert(name.to_string(), (n, ())) {
            return Err(format!(
                "{HASH_FILE} lines {first} and {n}: the name `{name}` is listed twice"
            ));
        }
        out.insert(name.to_string(), hex.to_ascii_lowercase());
    }
    Ok(out)
}

/// One `<hex>  <name>\n` line per entry, sorted by name.
#[allow(dead_code)]
pub(super) fn render(lines: &BTreeMap<String, String>) -> String {
    let mut out = String::new();
    for (name, hex) in lines {
        let _ = writeln!(out, "{hex}  {name}");
    }
    out
}

#[allow(dead_code)]
pub(super) fn sha256_hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .fold(String::with_capacity(64), |mut s, b| {
            let _ = write!(s, "{b:02x}");
            s
        })
}

/// Replace or append the line for `name`, keeping the others. Refuses
/// existing text that does not parse: rewriting it would drop hashes.
#[allow(dead_code)]
pub(super) fn with_line(text: &str, name: &str, hex: &str) -> Result<String, String> {
    let mut m = parse(text)?;
    m.insert(name.to_string(), hex.to_ascii_lowercase());
    Ok(render(&m))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::process::Command;

    const H: &str = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";

    fn map(pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
        pairs
            .iter()
            .map(|(a, b)| (a.to_string(), b.to_string()))
            .collect()
    }

    #[test]
    fn render_then_parse_round_trips() {
        let m = map(&[("b.json", H), ("a.json", &"0".repeat(64))]);
        assert_eq!(parse(&render(&m)).unwrap(), m);
    }

    #[test]
    fn a_line_is_the_sha256sum_format() {
        assert_eq!(render(&map(&[("a.json", H)])), format!("{H}  a.json\n"));
        assert_eq!(sha256_hex(b"abc"), H);
    }

    #[test]
    fn sha256sum_accepts_the_rendered_file() {
        let dir = tempfile::tempdir().unwrap();
        let mut m = BTreeMap::new();
        for (n, c) in [("a.json", b"one".as_slice()), ("b.json", b"two")] {
            std::fs::write(dir.path().join(n), c).unwrap();
            m.insert(n.to_string(), sha256_hex(c));
        }
        std::fs::write(dir.path().join(HASH_FILE), render(&m)).unwrap();
        let run = || {
            Command::new("sha256sum")
                .args(["-c", HASH_FILE])
                .current_dir(dir.path())
                .output()
                .unwrap()
        };
        assert_eq!(run().status.code(), Some(0));
        std::fs::write(dir.path().join("a.json"), b"onf").unwrap();
        assert_eq!(run().status.code(), Some(1));
    }

    #[test]
    fn parse_refuses_a_line_without_two_spaces_or_with_a_non_hex_digest() {
        let ok = format!("{H}  a.json\n");
        let e = parse(&format!("{ok}{H} a.json\n")).unwrap_err();
        assert!(e.contains("line 2"), "{e}");
        let e = parse(&format!("{}  a.json\n", "z".repeat(64))).unwrap_err();
        assert!(e.contains("line 1"), "{e}");
    }

    #[test]
    fn parse_reads_the_binary_marker() {
        let m = parse(&format!("{H} *a.json\n")).unwrap();
        assert_eq!(m, map(&[("a.json", H)]));
    }

    #[test]
    fn with_line_replaces_an_existing_name_and_keeps_the_others() {
        let z = "0".repeat(64);
        let text = render(&map(&[("a.json", H), ("b.json", &z)]));
        let out = with_line(&text, "a.json", &z).unwrap();
        assert_eq!(parse(&out).unwrap(), map(&[("a.json", &z), ("b.json", &z)]));
        let out = with_line(&text, "c.json", H).unwrap();
        assert_eq!(parse(&out).unwrap().len(), 3);
    }

    #[test]
    fn with_line_refuses_a_malformed_file_naming_the_line() {
        let text = format!("{H}  a.json\nnot a line\n");
        let e = with_line(&text, "b.json", H).unwrap_err();
        assert!(e.contains("line 2"), "{e}");
    }

    #[test]
    fn parse_refuses_a_repeated_name_naming_both_lines() {
        let z = "0".repeat(64);
        let e = parse(&format!("{H}  a.json\n{z}  a.json\n")).unwrap_err();
        assert!(e.contains("lines 1 and 2") && e.contains("a.json"), "{e}");
    }
}
