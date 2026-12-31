//! Incremental sync of Claude Code sessions into segment files.

use super::claude_code::{discover, parse_record, SourceFile, SourceFilter};
use super::layout::{meta_path, render_turn, segment_path, SessionMeta, TURNS_PER_SEGMENT};
use super::HARNESS;
use anyhow::Context;
use fs4::fs_std::FileExt;
use std::collections::HashSet;
use std::io::Write;
use std::path::{Path, PathBuf};

/// What one sync run did.
#[derive(Debug, Default, Clone, PartialEq, Eq, serde::Serialize)]
pub struct SyncReport {
    pub sources: usize,
    pub turns_written: usize,
    /// Lines that are not valid JSON.
    pub skipped_lines: usize,
    pub skipped_sources: usize,
    pub rebuilt: usize,
    /// Automated runs left out by the noise rule.
    pub excluded_sources: usize,
}

impl SyncReport {
    fn add(&mut self, o: &SyncReport) {
        self.sources += o.sources;
        self.turns_written += o.turns_written;
        self.skipped_lines += o.skipped_lines;
        self.skipped_sources += o.skipped_sources;
        self.rebuilt += o.rebuilt;
        self.excluded_sources += o.excluded_sources;
    }
}

fn create_dirs(dir: &Path) -> std::io::Result<()> {
    let mut b = std::fs::DirBuilder::new();
    b.recursive(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        b.mode(0o700);
    }
    b.create(dir)
}

fn open_append(path: &Path) -> std::io::Result<std::fs::File> {
    if let Some(dir) = path.parent() {
        create_dirs(dir)?;
    }
    let mut o = std::fs::OpenOptions::new();
    o.create(true).append(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        o.mode(0o600);
    }
    o.open(path)
}

/// Write `bytes` to a temporary file next to `path`, then rename it over `path`.
fn write_atomic(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let dir = path.parent().unwrap_or_else(|| Path::new("."));
    create_dirs(dir)?;
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    let tmp = dir.join(format!(".{name}.tmp"));
    let _ = std::fs::remove_file(&tmp);
    let mut o = std::fs::OpenOptions::new();
    o.create_new(true).write(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        o.mode(0o600);
    }
    let mut f = o.open(&tmp)?;
    f.write_all(bytes)?;
    f.sync_all()?;
    drop(f);
    std::fs::rename(&tmp, path)
}

fn bad_name(s: &str) -> bool {
    s.is_empty() || s.contains('/') || s.contains('\\') || s == ".."
}

/// Delete the `<session_id>.NNNN.md` files of one session in a project
/// directory whose number is above `above` (`0` deletes all of them).
fn delete_segments(dir: &Path, session_id: &str, above: usize) -> anyhow::Result<()> {
    let rd = match std::fs::read_dir(dir) {
        Ok(rd) => rd,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(e).with_context(|| format!("read {}", dir.display())),
    };
    let prefix = format!("{session_id}.");
    for e in rd {
        let e = e.with_context(|| format!("read {}", dir.display()))?;
        let name = e.file_name().to_string_lossy().into_owned();
        let number = name
            .strip_prefix(&prefix)
            .and_then(|r| r.strip_suffix(".md"))
            .filter(|n| !n.is_empty() && n.bytes().all(|c| c.is_ascii_digit()))
            .and_then(|n| n.parse::<usize>().ok());
        if number.is_some_and(|n| n > above) {
            std::fs::remove_file(e.path())
                .with_context(|| format!("remove {}", e.path().display()))?;
        }
    }
    Ok(())
}

/// Bring the segments and the sidecar of one session up to date with its source.
pub fn sync_source(
    out: &Path,
    src: &SourceFile,
    global_seen: &mut HashSet<String>,
) -> anyhow::Result<SyncReport> {
    let mut report = SyncReport::default();
    if bad_name(&src.profile) || bad_name(&src.project) || bad_name(&src.session_id) {
        report.skipped_sources = 1;
        return Ok(report);
    }
    let mpath = meta_path(out, &src.profile, &src.project, &src.session_id);
    let mut meta = match std::fs::read_to_string(&mpath) {
        Ok(s) => match serde_json::from_str::<SessionMeta>(&s) {
            Ok(m) => m,
            Err(_) => {
                report.skipped_sources = 1;
                return Ok(report);
            }
        },
        Err(_) => SessionMeta::default(),
    };

    let bytes = match read_from(&src.path, meta.source_offset) {
        Some(b) => b,
        None => {
            report.skipped_sources = 1;
            return Ok(report);
        }
    };
    let (size, tail) = bytes;
    let seg_dir = segment_path(out, &src.profile, &src.project, &src.session_id, 1)
        .parent()
        .map(Path::to_path_buf)
        .unwrap_or_else(|| PathBuf::from("."));
    let mut changed = false;
    if size < meta.source_offset {
        delete_segments(&seg_dir, &src.session_id, 0)?;
        for u in &meta.seen_uuids {
            global_seen.remove(u);
        }
        meta = SessionMeta::default();
        report.rebuilt = 1;
        changed = true;
    } else {
        // A run interrupted after appending segments but before the sidecar
        // rename left bytes the sidecar does not know: cut them off.
        delete_segments(&seg_dir, &src.session_id, meta.segments)?;
        if meta.segments > 0 {
            let p = segment_path(
                out,
                &src.profile,
                &src.project,
                &src.session_id,
                meta.segments,
            );
            if let Ok(md) = std::fs::metadata(&p) {
                if md.len() > meta.last_segment_len {
                    let f = std::fs::OpenOptions::new()
                        .write(true)
                        .open(&p)
                        .with_context(|| format!("open {}", p.display()))?;
                    f.set_len(meta.last_segment_len)
                        .with_context(|| format!("truncate {}", p.display()))?;
                }
            }
        }
    }

    let mut consumed = 0usize;
    let mut open: Option<(usize, std::fs::File)> = None;
    while let Some(nl) = tail[consumed..].iter().position(|&b| b == b'\n') {
        let raw = &tail[consumed..consumed + nl];
        consumed += nl + 1;
        let line = String::from_utf8_lossy(raw);
        if serde_json::from_str::<serde::de::IgnoredAny>(&line).is_err() {
            report.skipped_lines += 1;
            continue;
        }
        let Some(turn) = parse_record(&line) else {
            continue;
        };
        if global_seen.contains(&turn.uuid) {
            continue;
        }
        let in_last = if meta.segments > 0 {
            meta.turns
                .saturating_sub(TURNS_PER_SEGMENT * (meta.segments - 1))
        } else {
            TURNS_PER_SEGMENT
        };
        if in_last >= TURNS_PER_SEGMENT {
            meta.segments += 1;
        }
        let n = meta.segments;
        if open.as_ref().map(|(k, _)| *k) != Some(n) {
            let p = segment_path(out, &src.profile, &src.project, &src.session_id, n);
            let f = open_append(&p).with_context(|| format!("open {}", p.display()))?;
            open = Some((n, f));
        }
        if let Some((_, f)) = open.as_mut() {
            f.write_all(render_turn(&turn).as_bytes())
                .context("write segment")?;
        }
        meta.turns += 1;
        if meta.first_ts.is_empty() {
            meta.first_ts = turn.timestamp.clone();
        }
        meta.last_ts = turn.timestamp.clone();
        if !turn.cwd.is_empty() {
            meta.cwd = turn.cwd.clone();
        }
        if !turn.git_branch.is_empty() {
            meta.git_branch = turn.git_branch.clone();
        }
        global_seen.insert(turn.uuid.clone());
        meta.seen_uuids.push(turn.uuid);
        report.turns_written += 1;
    }
    drop(open);
    if report.turns_written > 0 {
        let p = segment_path(
            out,
            &src.profile,
            &src.project,
            &src.session_id,
            meta.segments,
        );
        meta.last_segment_len = std::fs::metadata(&p)
            .with_context(|| format!("stat {}", p.display()))?
            .len();
    }

    if consumed > 0 {
        changed = true;
    }
    if changed {
        meta.harness = HARNESS.into();
        meta.profile = src.profile.clone();
        meta.project = src.project.clone();
        meta.session_id = src.session_id.clone();
        meta.source_path = src.path.display().to_string();
        meta.source_offset += consumed as u64;
        let json = serde_json::to_vec_pretty(&meta)?;
        write_atomic(&mpath, &json).with_context(|| format!("write {}", mpath.display()))?;
    }
    Ok(report)
}

/// The file's length, and its bytes from `offset` (the whole file when the
/// file is shorter). `None` when it cannot be read.
fn read_from(path: &Path, offset: u64) -> Option<(u64, Vec<u8>)> {
    use std::io::{Read, Seek, SeekFrom};
    let mut f = std::fs::File::open(path).ok()?;
    let size = f.metadata().ok()?.len();
    let mut buf = Vec::new();
    if size >= offset {
        f.seek(SeekFrom::Start(offset)).ok()?;
    }
    f.read_to_end(&mut buf).ok()?;
    Some((size, buf))
}

fn collect_sidecars(dir: &Path, seen: &mut HashSet<String>) {
    let Ok(rd) = std::fs::read_dir(dir) else {
        return;
    };
    for e in rd.flatten() {
        let p = e.path();
        if p.is_dir() {
            collect_sidecars(&p, seen);
        } else if p.extension().is_some_and(|x| x == "json") {
            let Ok(s) = std::fs::read_to_string(&p) else {
                continue;
            };
            if let Ok(m) = serde_json::from_str::<SessionMeta>(&s) {
                seen.extend(m.seen_uuids);
            }
        }
    }
}

/// Hold `<out>/.meta/sync.lock` exclusively without waiting; released when the file drops.
fn lock_sync(out: &Path) -> anyhow::Result<std::fs::File> {
    let dir = out.join(".meta");
    create_dirs(&dir).with_context(|| format!("create {}", dir.display()))?;
    let path = dir.join("sync.lock");
    let f = open_append(&path).with_context(|| format!("open {}", path.display()))?;
    // A concurrent fork in a multi-threaded process (a test run) can hold a copy of the
    // descriptor for a few milliseconds, so contention is retried briefly; a running sync
    // outlasts this and is refused.
    let started = std::time::Instant::now();
    loop {
        match f.try_lock_exclusive() {
            Ok(()) => return Ok(f),
            Err(e) if e.raw_os_error() == fs4::lock_contended_error().raw_os_error() => {
                if started.elapsed() >= std::time::Duration::from_millis(250) {
                    anyhow::bail!("another sync is running (lock: {})", path.display());
                }
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
            Err(e) => return Err(e).with_context(|| format!("lock {}", path.display())),
        }
    }
}

/// Sync every session found under the given `.../projects` roots.
pub fn sync_all(
    out: &Path,
    roots: &[PathBuf],
    filter: &SourceFilter,
) -> anyhow::Result<SyncReport> {
    let _lock = lock_sync(out)?;
    let mut seen = HashSet::new();
    collect_sidecars(&out.join(".meta"), &mut seen);
    let mut total = SyncReport::default();
    for src in discover(roots) {
        if !filter.selects(&src) {
            continue;
        }
        if filter.excludes_noise(&src) {
            total.excluded_sources += 1;
            continue;
        }
        let r = sync_source(out, &src, &mut seen)?;
        total.add(&r);
        total.sources += 1;
    }
    Ok(total)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::transcripts::claude_code::{discover, SourceFile};
    use crate::transcripts::layout::{meta_path, segment_path, SessionMeta};
    use std::collections::HashSet;
    #[cfg(unix)]
    use std::path::Path;
    use std::path::PathBuf;

    fn rec(uuid: &str, kind: &str, n: usize) -> String {
        let origin = if kind == "user" {
            r#""origin":{"kind":"human"},"#
        } else {
            ""
        };
        format!(
            r#"{{"type":"{kind}","uuid":"{uuid}","timestamp":"2026-12-01T21:03:{:02}.000Z","cwd":"/w","gitBranch":"main",{origin}"message":{{"content":"typed text number {n} is long enough"}}}}"#,
            n % 60
        )
    }

    fn lines(range: std::ops::Range<usize>) -> String {
        let mut s = String::new();
        for i in range {
            let kind = if i % 2 == 0 { "user" } else { "assistant" };
            s.push_str(&rec(
                &format!("{i:08x}-0000-0000-0000-000000000000"),
                kind,
                i,
            ));
            s.push('\n');
        }
        s
    }

    struct Env {
        _tmp: tempfile::TempDir,
        out: PathBuf,
        root: PathBuf,
    }

    fn env() -> Env {
        let tmp = tempfile::tempdir().unwrap();
        let out = tmp.path().join("out");
        let root = tmp.path().join(".claude").join("projects");
        std::fs::create_dir_all(root.join("proj")).unwrap();
        Env {
            _tmp: tmp,
            out,
            root,
        }
    }

    impl Env {
        fn src(&self, name: &str) -> PathBuf {
            self.root.join("proj").join(format!("{name}.jsonl"))
        }
        fn seg(&self, name: &str, n: usize) -> PathBuf {
            segment_path(&self.out, ".claude", "proj", name, n)
        }
        fn meta(&self, name: &str) -> SessionMeta {
            let p = meta_path(&self.out, ".claude", "proj", name);
            serde_json::from_str(&std::fs::read_to_string(p).unwrap()).unwrap()
        }
        fn sync(&self) -> SyncReport {
            sync_all(
                &self.out,
                std::slice::from_ref(&self.root),
                &SourceFilter::default(),
            )
            .unwrap()
        }
    }

    #[test]
    fn a_first_sync_writes_segments_and_a_sidecar() {
        let e = env();
        let text = lines(0..4);
        std::fs::write(e.src("s1"), &text).unwrap();
        let r = e.sync();
        assert_eq!(
            r,
            SyncReport {
                sources: 1,
                turns_written: 4,
                ..Default::default()
            }
        );
        let seg = std::fs::read_to_string(e.seg("s1", 1)).unwrap();
        assert_eq!(seg.matches("\n## 2026-12-01T21:03:").count() + 1, 4);
        assert!(seg.starts_with("## 2026-12-01T21:03:00 operator 00000000\n\n"));
        assert!(seg.contains("## 2026-12-01T21:03:01 agent 00000001\n"));
        let m = e.meta("s1");
        assert_eq!(m.harness, "claude-code");
        assert_eq!(
            (m.profile.as_str(), m.project.as_str()),
            (".claude", "proj")
        );
        assert_eq!(m.session_id, "s1");
        assert_eq!(m.turns, 4);
        assert_eq!(m.segments, 1);
        assert_eq!(m.source_offset, text.len() as u64);
        assert_eq!(m.seen_uuids.len(), 4);
        assert_eq!(m.cwd, "/w");
        assert_eq!(m.git_branch, "main");
        assert_eq!(m.first_ts, "2026-12-01T21:03:00.000Z");
        assert_eq!(m.last_ts, "2026-12-01T21:03:03.000Z");
        assert_eq!(m.source_path, e.src("s1").display().to_string());
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = |p: &Path| std::fs::metadata(p).unwrap().permissions().mode() & 0o777;
            assert_eq!(mode(&e.seg("s1", 1)), 0o600);
            assert_eq!(mode(&meta_path(&e.out, ".claude", "proj", "s1")), 0o600);
            assert_eq!(mode(e.seg("s1", 1).parent().unwrap()), 0o700);
            assert_eq!(mode(&e.out.join("claude-code").join(".claude")), 0o700);
            assert_eq!(mode(&e.out.join(".meta")), 0o700);
        }
    }

    #[test]
    fn a_second_sync_on_unchanged_sources_writes_nothing() {
        let e = env();
        std::fs::write(e.src("s1"), lines(0..4)).unwrap();
        e.sync();
        let seg_before = std::fs::read(e.seg("s1", 1)).unwrap();
        let meta_file = meta_path(&e.out, ".claude", "proj", "s1");
        let meta_before = std::fs::read(&meta_file).unwrap();
        let mtime = std::fs::metadata(&meta_file).unwrap().modified().unwrap();
        let r = e.sync();
        assert_eq!(
            r,
            SyncReport {
                sources: 1,
                ..Default::default()
            }
        );
        assert_eq!(std::fs::read(e.seg("s1", 1)).unwrap(), seg_before);
        assert_eq!(std::fs::read(&meta_file).unwrap(), meta_before);
        assert_eq!(
            std::fs::metadata(&meta_file).unwrap().modified().unwrap(),
            mtime
        );
    }

    #[test]
    fn an_appended_source_adds_only_the_new_turns() {
        let e = env();
        std::fs::write(e.src("s1"), lines(0..3)).unwrap();
        e.sync();
        let first = std::fs::read_to_string(e.seg("s1", 1)).unwrap();
        let mut all = lines(0..3);
        all.push_str(&lines(3..5));
        std::fs::write(e.src("s1"), &all).unwrap();
        let r = e.sync();
        assert_eq!(r.turns_written, 2);
        let now = std::fs::read_to_string(e.seg("s1", 1)).unwrap();
        assert!(now.starts_with(&first));
        assert!(now.len() > first.len());
        assert!(now.contains(" 00000004\n"));
        let m = e.meta("s1");
        assert_eq!(m.turns, 5);
        assert_eq!(m.source_offset, all.len() as u64);
    }

    #[test]
    fn the_201st_turn_opens_segment_0002() {
        let e = env();
        std::fs::write(e.src("s1"), lines(0..201)).unwrap();
        let r = e.sync();
        assert_eq!(r.turns_written, 201);
        let one = std::fs::read_to_string(e.seg("s1", 1)).unwrap();
        let two = std::fs::read_to_string(e.seg("s1", 2)).unwrap();
        assert_eq!(one.matches("\n\n## ").count() + 1, 200);
        assert!(two.starts_with("## "));
        assert!(two.contains(" 000000c8\n"));
        assert_eq!(two.matches("## ").count(), 1);
        assert!(!e.seg("s1", 3).exists());
        let m = e.meta("s1");
        assert_eq!((m.turns, m.segments), (201, 2));
        // Appending more continues in segment 2.
        let mut all = lines(0..201);
        all.push_str(&lines(201..203));
        std::fs::write(e.src("s1"), &all).unwrap();
        e.sync();
        let two = std::fs::read_to_string(e.seg("s1", 2)).unwrap();
        assert_eq!(two.matches("## ").count(), 3);
        assert!(!e.seg("s1", 3).exists());
    }

    #[test]
    fn a_half_written_last_line_is_not_consumed() {
        let e = env();
        let complete = lines(0..2);
        let third = rec("00000002-0000-0000-0000-000000000000", "user", 2);
        let (head, tail) = third.split_at(30);
        std::fs::write(e.src("s1"), format!("{complete}{head}")).unwrap();
        let r = e.sync();
        assert_eq!(r.turns_written, 2);
        assert_eq!(r.skipped_lines, 0);
        assert_eq!(e.meta("s1").source_offset, complete.len() as u64);
        std::fs::write(e.src("s1"), format!("{complete}{head}{tail}\n")).unwrap();
        let r = e.sync();
        assert_eq!(r.turns_written, 1);
        let seg = std::fs::read_to_string(e.seg("s1", 1)).unwrap();
        assert_eq!(seg.matches(" 00000002\n").count(), 1);
        assert_eq!(e.meta("s1").turns, 3);
        assert_eq!(
            e.meta("s1").source_offset,
            (complete.len() + third.len() + 1) as u64
        );
    }

    #[test]
    fn a_source_shorter_than_its_offset_is_rebuilt() {
        let e = env();
        std::fs::write(e.src("s1"), lines(0..250)).unwrap();
        e.sync();
        assert!(e.seg("s1", 2).exists());
        // The replacement is shorter and reuses the first turns' uuids.
        let replacement = lines(0..3);
        std::fs::write(e.src("s1"), &replacement).unwrap();
        let r = e.sync();
        assert_eq!(r.rebuilt, 1);
        assert_eq!(r.turns_written, 3);
        assert!(!e.seg("s1", 2).exists());
        let seg = std::fs::read_to_string(e.seg("s1", 1)).unwrap();
        assert_eq!(seg.matches("## ").count(), 3);
        assert!(seg.contains(" 00000000\n") && seg.contains(" 00000002\n"));
        assert!(!seg.contains(" 00000003\n"));
        let m = e.meta("s1");
        assert_eq!((m.turns, m.segments), (3, 1));
        assert_eq!(m.seen_uuids.len(), 3);
        assert_eq!(m.source_offset, replacement.len() as u64);
        assert_eq!(m.last_segment_len, seg.len() as u64);
    }

    #[test]
    fn a_fork_copy_in_a_later_run_is_skipped_through_the_sidecar_seed() {
        let e = env();
        std::fs::write(e.src("a"), lines(0..3)).unwrap();
        e.sync();
        std::fs::write(e.src("b"), lines(1..5)).unwrap();
        let r = e.sync();
        assert_eq!(r.sources, 2);
        assert_eq!(r.turns_written, 2);
        let b = std::fs::read_to_string(e.seg("b", 1)).unwrap();
        assert_eq!(b.matches("## ").count(), 2);
        assert!(b.contains(" 00000003\n") && b.contains(" 00000004\n"));
        assert!(!b.contains(" 00000001\n"));
        // A leftover temporary sidecar is not read.
        let tmp = meta_path(&e.out, ".claude", "proj", "a").with_file_name(".zz.json.tmp");
        std::fs::write(&tmp, r#"{"seen_uuids":["x"]}"#).unwrap();
        let mut seen = HashSet::new();
        collect_sidecars(&e.out.join(".meta"), &mut seen);
        assert_eq!(seen.len(), 5);
    }

    #[test]
    fn an_interrupted_run_leaves_no_duplicates() {
        let e = env();
        let first = lines(0..3);
        std::fs::write(e.src("s1"), &first).unwrap();
        e.sync();
        // Crash: bytes appended to the last segment and a next segment
        // created, but the sidecar never renamed.
        use std::io::Write;
        let mut f = std::fs::OpenOptions::new()
            .append(true)
            .open(e.seg("s1", 1))
            .unwrap();
        f.write_all(render_stray().as_bytes()).unwrap();
        std::fs::write(e.seg("s1", 2), render_stray()).unwrap();
        let mut all = first.clone();
        all.push_str(&lines(3..5));
        std::fs::write(e.src("s1"), &all).unwrap();
        let r = e.sync();
        assert_eq!(r.turns_written, 2);
        let one = std::fs::read_to_string(e.seg("s1", 1)).unwrap();
        assert!(!e.seg("s1", 2).exists());
        assert!(!one.contains("deadbeef"));
        for i in 0..5 {
            assert_eq!(one.matches(&format!(" {i:08x}\n")).count(), 1, "{i}");
        }
        let m = e.meta("s1");
        assert_eq!((m.turns, m.segments), (5, 1));
        assert_eq!(m.last_segment_len, one.len() as u64);
    }

    fn render_stray() -> String {
        "## 2026-12-01T21:03:59 agent deadbeef\n\nstray bytes of an interrupted run\n\n".into()
    }

    #[test]
    fn the_same_session_id_in_two_projects_keeps_two_sidecars() {
        let e = env();
        let other = e.root.join("proj2");
        std::fs::create_dir_all(&other).unwrap();
        let (p1, p2) = (e.src("session"), other.join("session.jsonl"));
        std::fs::write(&p1, lines(0..3)).unwrap();
        std::fs::write(&p2, lines(10..15)).unwrap();
        let r = e.sync();
        assert_eq!((r.sources, r.turns_written, r.rebuilt), (2, 8, 0));
        let m1 = meta_path(&e.out, ".claude", "proj", "session");
        let m2 = meta_path(&e.out, ".claude", "proj2", "session");
        assert!(m1.exists() && m2.exists());
        let seg1 = segment_path(&e.out, ".claude", "proj", "session", 1);
        let seg2 = segment_path(&e.out, ".claude", "proj2", "session", 1);
        let (t1, t2) = (
            std::fs::read_to_string(&seg1).unwrap(),
            std::fs::read_to_string(&seg2).unwrap(),
        );
        assert_eq!(
            (t1.matches("## ").count(), t2.matches("## ").count()),
            (3, 5)
        );
        let r = e.sync();
        assert_eq!(
            r,
            SyncReport {
                sources: 2,
                ..Default::default()
            }
        );
        let side2 = std::fs::read(&m2).unwrap();
        // Appending to one source leaves the other project untouched.
        let mut all = lines(0..3);
        all.push_str(&lines(3..5));
        std::fs::write(&p1, all).unwrap();
        let r = e.sync();
        assert_eq!((r.turns_written, r.rebuilt), (2, 0));
        assert_eq!(
            std::fs::read_to_string(&seg1)
                .unwrap()
                .matches("## ")
                .count(),
            5
        );
        assert_eq!(std::fs::read_to_string(&seg2).unwrap(), t2);
        assert_eq!(std::fs::read(&m2).unwrap(), side2);
    }

    #[test]
    fn a_uuid_in_two_sources_is_written_once() {
        let e = env();
        std::fs::write(e.src("a"), lines(0..3)).unwrap();
        std::fs::write(e.src("b"), lines(1..4)).unwrap();
        let r = e.sync();
        assert_eq!(r.sources, 2);
        assert_eq!(r.turns_written, 4);
        let a = std::fs::read_to_string(e.seg("a", 1)).unwrap();
        let b = std::fs::read_to_string(e.seg("b", 1)).unwrap();
        assert_eq!(a.matches("## ").count(), 3);
        assert_eq!(b.matches("## ").count(), 1);
        assert!(b.contains(" 00000003\n"));
        // A second run writes nothing twice.
        let r = e.sync();
        assert_eq!(r.turns_written, 0);
    }

    #[test]
    fn a_malformed_line_and_an_unreadable_source_are_counted_not_fatal() {
        let e = env();
        let mut text = lines(0..1);
        text.push_str("{not json\n");
        text.push_str(&lines(1..2));
        std::fs::write(e.src("s1"), &text).unwrap();
        // A directory named like a source cannot be read as a file.
        std::fs::create_dir_all(e.src("dir")).unwrap();
        let r = e.sync();
        assert_eq!(r.sources, 2);
        assert_eq!(r.turns_written, 2);
        assert_eq!(r.skipped_lines, 1);
        assert_eq!(r.skipped_sources, 1);
        assert_eq!(e.meta("s1").source_offset, text.len() as u64);
    }

    fn noise_env(filter: &SourceFilter) -> (Env, SyncReport) {
        let e = env();
        for (k, p) in ["-tmp-claude-1000-x", "-home-m--cache-cc-tmp-y"]
            .into_iter()
            .enumerate()
        {
            std::fs::create_dir_all(e.root.join(p)).unwrap();
            let r = (k + 1) * 10..(k + 1) * 10 + 2;
            std::fs::write(e.root.join(p).join("n1.jsonl"), lines(r)).unwrap();
        }
        std::fs::write(e.src("s1"), lines(0..2)).unwrap();
        let r = sync_all(&e.out, std::slice::from_ref(&e.root), filter).unwrap();
        (e, r)
    }

    #[test]
    fn a_noise_project_is_skipped_and_counted_by_default() {
        let (e, r) = noise_env(&SourceFilter::default());
        assert_eq!(r.sources, 1);
        assert_eq!(r.excluded_sources, 2);
        assert_eq!(r.turns_written, 2);
        assert!(e.seg("s1", 1).is_file());
        assert!(!e
            .out
            .join("claude-code/.claude/-tmp-claude-1000-x")
            .exists());
    }

    #[test]
    fn all_includes_the_noise_projects() {
        let f = SourceFilter {
            all: true,
            ..Default::default()
        };
        let (e, r) = noise_env(&f);
        assert_eq!((r.sources, r.excluded_sources), (3, 0));
        assert!(e
            .out
            .join("claude-code/.claude/-tmp-claude-1000-x")
            .is_dir());
    }

    #[test]
    fn an_explicit_project_filter_overrides_the_noise_rule() {
        let f = SourceFilter {
            project: Some("-tmp-claude".into()),
            ..Default::default()
        };
        let (e, r) = noise_env(&f);
        assert_eq!((r.sources, r.excluded_sources), (1, 0));
        assert!(e
            .out
            .join("claude-code/.claude/-tmp-claude-1000-x")
            .is_dir());
        assert!(!e.seg("s1", 1).exists());
    }

    #[test]
    fn a_second_sync_while_the_first_holds_the_lock_is_refused() {
        let e = env();
        std::fs::write(e.src("s1"), lines(0..2)).unwrap();
        let held = lock_sync(&e.out).unwrap();
        let err = sync_all(
            &e.out,
            std::slice::from_ref(&e.root),
            &SourceFilter::default(),
        )
        .unwrap_err()
        .to_string();
        assert_eq!(
            err,
            format!(
                "another sync is running (lock: {})",
                e.out.join(".meta").join("sync.lock").display()
            )
        );
        assert!(!e.seg("s1", 1).exists());
        drop(held);
        assert_eq!(e.sync().turns_written, 2);
    }

    #[test]
    fn the_lock_is_released_after_a_sync() {
        let e = env();
        std::fs::write(e.src("s1"), lines(0..2)).unwrap();
        assert_eq!(e.sync().turns_written, 2);
        assert_eq!(e.sync().turns_written, 0);
    }

    #[test]
    fn a_root_that_does_not_exist_yields_no_sources() {
        let e = env();
        let gone = e.root.parent().unwrap().join("nope").join("projects");
        assert!(discover(std::slice::from_ref(&gone)).is_empty());
        let r = sync_all(&e.out, &[gone], &SourceFilter::default()).unwrap();
        assert_eq!(r, SyncReport::default());
    }

    #[test]
    fn a_source_with_a_path_separator_in_its_name_is_refused() {
        let e = env();
        std::fs::write(e.src("s1"), lines(0..2)).unwrap();
        for (profile, project, id) in [
            ("..", "proj", "s1"),
            (".claude", "a/b", "s1"),
            (".claude", "proj", "..\\x"),
            (".claude", "", "s1"),
            (".claude", "proj", ".."),
        ] {
            let src = SourceFile {
                profile: profile.into(),
                project: project.into(),
                session_id: id.into(),
                path: e.src("s1"),
            };
            let mut seen = HashSet::new();
            let r = sync_source(&e.out, &src, &mut seen).unwrap();
            assert_eq!(
                r,
                SyncReport {
                    skipped_sources: 1,
                    ..Default::default()
                },
                "{profile}/{project}/{id}"
            );
            assert!(seen.is_empty());
        }
        assert!(!e.out.exists());
    }
}
