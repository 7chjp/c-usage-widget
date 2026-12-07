use crate::record::{parse_line, ParsedLine};
use crate::store::RecordStore;
use std::collections::{HashMap, HashSet};
use std::fs;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

#[derive(Debug, PartialEq)]
pub struct IngestResult {
    /// 読み取り位置を進めてよいバイト数
    pub consumed: usize,
    pub malformed: usize,
}

/// バッファを行ごとに読み、改行で終わる行はすべて消費する。
/// 改行のない末尾は、JSON として読めれば消費し、読めなければ書きかけとみなして残す。
pub fn ingest(buf: &[u8], store: &mut RecordStore) -> IngestResult {
    let mut start = 0;
    let mut consumed = 0;
    let mut malformed = 0;
    while start < buf.len() {
        match buf[start..].iter().position(|&b| b == b'\n') {
            Some(rel) => {
                let end = start + rel;
                let text = String::from_utf8_lossy(&buf[start..end]);
                let line = text.trim_end_matches('\r');
                if !line.trim().is_empty() {
                    match parse_line(line) {
                        ParsedLine::Record(r) => store.upsert(r),
                        ParsedLine::Title { session_id, title, custom } => store.set_title(session_id, title, custom),
                        ParsedLine::Compact(c) => store.upsert_compaction(c),
                        ParsedLine::Skip => {}
                        ParsedLine::Malformed => malformed += 1,
                    }
                }
                start = end + 1;
                consumed = start;
            }
            None => {
                let text = String::from_utf8_lossy(&buf[start..]);
                match parse_line(&text) {
                    ParsedLine::Record(r) => {
                        store.upsert(r);
                        consumed = buf.len();
                    }
                    ParsedLine::Title { session_id, title, custom } => {
                        store.set_title(session_id, title, custom);
                        consumed = buf.len();
                    }
                    ParsedLine::Compact(c) => {
                        store.upsert_compaction(c);
                        consumed = buf.len();
                    }
                    ParsedLine::Skip => consumed = buf.len(),
                    ParsedLine::Malformed => {}
                }
                break;
            }
        }
    }
    IngestResult { consumed, malformed }
}

#[derive(Debug, Default, PartialEq)]
pub struct ScanReport {
    pub files_seen: usize,
    /// 今回新しく読んだバイト数。0 なら何も変わっていない
    pub bytes_read: u64,
    pub malformed_lines: usize,
    pub unreadable_roots: Vec<PathBuf>,
}

/// ファイルごとの読み取り位置を覚え、ポーリングのたびに差分だけを読む。
#[derive(Debug, Default)]
pub struct LogScanner {
    offsets: HashMap<PathBuf, u64>,
    /// 直近のポーリングで一覧できた欄と、そこで見つかったファイル。消えたファイルの読み取り位置を保存に残さないために使う
    read_roots: Vec<PathBuf>,
    seen: HashSet<PathBuf>,
}

impl LogScanner {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn poll(&mut self, roots: &[PathBuf], store: &mut RecordStore) -> ScanReport {
        let mut report = ScanReport::default();
        self.read_roots.clear();
        self.seen.clear();
        for root in roots {
            let mut files = Vec::new();
            if collect_jsonl(root, &mut files).is_err() {
                report.unreadable_roots.push(root.clone());
                continue;
            }
            self.read_roots.push(root.clone());
            for path in files {
                report.files_seen += 1;
                self.seen.insert(path.clone());
                if let Ok((m, n)) = self.read_new(&path, store) {
                    report.malformed_lines += m;
                    report.bytes_read += n;
                }
            }
        }
        report
    }

    /// 保存しておいた読み取り位置から作り直す
    pub fn from_offsets(offsets: HashMap<PathBuf, u64>) -> Self {
        Self { offsets, ..Self::default() }
    }

    /// 読み取り位置を覚えているファイル（保存から戻したものを含む）
    pub fn paths(&self) -> impl Iterator<Item = &Path> {
        self.offsets.keys().map(PathBuf::as_path)
    }

    /// 保存に残す読み取り位置。直近のポーリングで一覧できた欄の下にあって、見つからなかったファイル（消えたファイル）は落とす。
    /// 読めなかった欄や今回渡されなかった欄（止まっている WSL など）の下は、存在を確かめられないのでそのまま残す
    pub fn offsets_to_keep(&self) -> HashMap<PathBuf, u64> {
        self.offsets
            .iter()
            .filter(|(p, _)| self.seen.contains(*p) || !self.read_roots.iter().any(|r| p.starts_with(r)))
            .map(|(p, o)| (p.clone(), *o))
            .collect()
    }

    /// 読んだ行の不正な数と、新しく読んだバイト数を返す
    fn read_new(&mut self, path: &Path, store: &mut RecordStore) -> std::io::Result<(usize, u64)> {
        let len = fs::metadata(path)?.len();
        let saved = self.offsets.get(path).copied().unwrap_or(0);
        // ファイルが縮んでいたら作り直されたとみなして先頭から読む
        let offset = if len < saved { 0 } else { saved };
        if len == offset {
            return Ok((0, 0));
        }
        let mut file = fs::File::open(path)?;
        file.seek(SeekFrom::Start(offset))?;
        let mut buf = Vec::with_capacity((len - offset) as usize);
        file.read_to_end(&mut buf)?;
        let result = ingest(&buf, store);
        self.offsets.insert(path.to_path_buf(), offset + result.consumed as u64);
        Ok((result.malformed, result.consumed as u64))
    }
}

fn collect_jsonl(dir: &Path, out: &mut Vec<PathBuf>) -> std::io::Result<()> {
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let path = entry.path();
        if entry.file_type()?.is_dir() {
            // 配下のディレクトリが読めなくても、ほかの走査は続ける
            let _ = collect_jsonl(&path, out);
        } else if path.extension().is_some_and(|e| e == "jsonl") {
            out.push(path);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{assistant_line, with_fields};
    use std::fs;
    use std::io::Write;

    const TS: &str = "2026-09-27T00:00:00Z";

    fn lines(ls: &[String]) -> String {
        ls.iter().map(|l| format!("{l}\n")).collect()
    }

    #[test]
    fn keeps_last_line_of_same_message() {
        let mut store = RecordStore::new();
        let buf = lines(&[
            assistant_line("m1", "claude-opus-5", TS, 4),
            assistant_line("m1", "claude-opus-5", TS, 120),
            assistant_line("m1", "claude-opus-5", TS, 348),
        ]);
        let r = ingest(buf.as_bytes(), &mut store);
        assert_eq!(r.consumed, buf.len());
        assert_eq!(store.len(), 1);
        assert_eq!(store.get("m1").unwrap().output, 348);
    }

    #[test]
    fn keeps_cwd_of_last_line() {
        let mut store = RecordStore::new();
        let buf = lines(&[
            with_fields(&assistant_line("m1", "claude-opus-5", TS, 1), r#""cwd":"/p/alpha""#),
            with_fields(&assistant_line("m1", "claude-opus-5", TS, 2), r#""cwd":"/p/alpha/src""#),
        ]);
        ingest(buf.as_bytes(), &mut store);
        assert_eq!(store.get("m1").unwrap().cwd.as_deref(), Some("/p/alpha/src"));
    }

    #[test]
    fn leaves_incomplete_tail_unconsumed() {
        let mut store = RecordStore::new();
        let first = format!("{}\n", assistant_line("m1", "claude-opus-5", TS, 1));
        let buf = format!("{first}{{\"type\":\"assist");
        let r = ingest(buf.as_bytes(), &mut store);
        assert_eq!(r.consumed, first.len());
        assert_eq!(r.malformed, 0);
    }

    #[test]
    fn consumes_valid_tail_without_newline() {
        let mut store = RecordStore::new();
        let buf = assistant_line("m1", "claude-opus-5", TS, 1);
        assert_eq!(ingest(buf.as_bytes(), &mut store).consumed, buf.len());
        assert_eq!(store.len(), 1);
    }

    #[test]
    fn counts_and_skips_broken_complete_lines() {
        let mut store = RecordStore::new();
        let buf = format!("not json\n\n{}\n", assistant_line("m1", "claude-opus-5", TS, 1));
        let r = ingest(buf.as_bytes(), &mut store);
        assert_eq!(r.malformed, 1);
        assert_eq!(store.len(), 1);
    }

    #[test]
    fn poll_overwrites_across_polls() {
        let dir = tempfile::tempdir().unwrap();
        let proj = dir.path().join("proj");
        fs::create_dir_all(&proj).unwrap();
        let file = proj.join("s.jsonl");
        fs::write(&file, lines(&[assistant_line("m1", "claude-opus-5", TS, 4)])).unwrap();
        let mut scanner = LogScanner::new();
        let mut store = RecordStore::new();
        let roots = vec![dir.path().to_path_buf()];
        scanner.poll(&roots, &mut store);
        assert_eq!(store.get("m1").unwrap().output, 4);

        let mut f = fs::OpenOptions::new().append(true).open(&file).unwrap();
        f.write_all(lines(&[
            assistant_line("m1", "claude-opus-5", TS, 120),
            assistant_line("m1", "claude-opus-5", TS, 348),
        ]).as_bytes()).unwrap();
        scanner.poll(&roots, &mut store);
        assert_eq!(store.len(), 1);
        assert_eq!(store.get("m1").unwrap().output, 348);
    }

    #[test]
    fn poll_resumes_incomplete_line() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("s.jsonl");
        let full = assistant_line("m2", "claude-opus-5", TS, 7);
        let (head, tail) = full.split_at(full.len() / 2);
        fs::write(&file, format!("{}\n{head}", assistant_line("m1", "claude-opus-5", TS, 1))).unwrap();
        let mut scanner = LogScanner::new();
        let mut store = RecordStore::new();
        let roots = vec![dir.path().to_path_buf()];
        scanner.poll(&roots, &mut store);
        assert_eq!(store.len(), 1);

        let mut f = fs::OpenOptions::new().append(true).open(&file).unwrap();
        f.write_all(format!("{tail}\n").as_bytes()).unwrap();
        let report = scanner.poll(&roots, &mut store);
        assert_eq!(report.malformed_lines, 0);
        assert_eq!(store.get("m2").unwrap().output, 7);
    }

    #[test]
    fn poll_walks_subagent_directories() {
        let dir = tempfile::tempdir().unwrap();
        let sub = dir.path().join("proj").join("sess").join("subagents");
        fs::create_dir_all(&sub).unwrap();
        fs::write(dir.path().join("proj").join("sess.jsonl"),
            lines(&[assistant_line("parent", "claude-opus-5", TS, 1)])).unwrap();
        fs::write(sub.join("agent-a.jsonl"),
            lines(&[assistant_line("child", "claude-sonnet-5", TS, 1)])).unwrap();
        fs::write(sub.join("notes.txt"), "ignored").unwrap();
        let mut store = RecordStore::new();
        let report = LogScanner::new().poll(&[dir.path().to_path_buf()], &mut store);
        assert_eq!(report.files_seen, 2);
        assert!(store.get("parent").is_some());
        assert!(store.get("child").is_some());
    }

    #[test]
    fn poll_rereads_truncated_file() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("s.jsonl");
        fs::write(&file, lines(&[
            assistant_line("m1", "claude-opus-5", TS, 1),
            assistant_line("m2", "claude-opus-5", TS, 1),
        ])).unwrap();
        let mut scanner = LogScanner::new();
        let mut store = RecordStore::new();
        let roots = vec![dir.path().to_path_buf()];
        scanner.poll(&roots, &mut store);
        fs::write(&file, lines(&[assistant_line("m3", "claude-opus-5", TS, 1)])).unwrap();
        scanner.poll(&roots, &mut store);
        assert!(store.get("m3").is_some());
    }

    #[test]
    fn offsets_of_deleted_files_are_not_kept_but_unread_roots_are() {
        let dir = tempfile::tempdir().unwrap();
        let (a, b, c) = (dir.path().join("a"), dir.path().join("b"), dir.path().join("c"));
        for d in [&a, &b, &c] {
            fs::create_dir_all(d).unwrap();
        }
        let line = lines(&[assistant_line("m1", "claude-opus-5", TS, 1)]);
        for f in [a.join("keep.jsonl"), a.join("gone.jsonl"), b.join("x.jsonl"), c.join("y.jsonl")] {
            fs::write(f, &line).unwrap();
        }
        let mut scanner = LogScanner::new();
        let mut store = RecordStore::new();
        scanner.poll(&[a.clone(), b.clone(), c.clone()], &mut store);
        assert_eq!(scanner.offsets_to_keep().len(), 4);

        // a の中の1つを消し、b は欄ごと読めなくし、c は今回の走査に渡さない
        fs::remove_file(a.join("gone.jsonl")).unwrap();
        fs::remove_dir_all(&b).unwrap();
        scanner.poll(&[a.clone(), b.clone()], &mut store);
        let mut kept: Vec<_> = scanner.offsets_to_keep().into_keys().collect();
        kept.sort();
        assert_eq!(kept, [a.join("keep.jsonl"), b.join("x.jsonl"), c.join("y.jsonl")]);
    }

    #[test]
    fn restored_scanner_keeps_all_offsets_until_it_polls() {
        let offsets = HashMap::from([(PathBuf::from("/x/a.jsonl"), 10)]);
        assert_eq!(LogScanner::from_offsets(offsets.clone()).offsets_to_keep(), offsets);
    }

    #[test]
    fn poll_reports_missing_root_and_continues() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join("s.jsonl"), lines(&[assistant_line("m1", "claude-opus-5", TS, 1)])).unwrap();
        let missing = dir.path().join("does-not-exist");
        let mut store = RecordStore::new();
        let report = LogScanner::new().poll(&[missing.clone(), dir.path().to_path_buf()], &mut store);
        assert_eq!(report.unreadable_roots, vec![missing]);
        assert_eq!(store.len(), 1);
    }
}
