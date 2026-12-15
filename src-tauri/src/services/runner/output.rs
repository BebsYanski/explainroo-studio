//! Output handling: line cleanup, secret redaction, the in-memory tail and the capped log file.

use regex::Regex;
use serde::Serialize;
use std::collections::VecDeque;
use std::fs::File;
use std::io::{BufRead, BufReader, BufWriter, Write};
use std::path::Path;
use std::sync::LazyLock;

use crate::services::credentials::Secret;

/// Longest line kept; longer lines are cut (minified output, binary noise).
pub const MAX_LINE_CHARS: usize = 8_000;

#[derive(Serialize, Clone, Copy, PartialEq, Eq, Debug)]
#[serde(rename_all = "camelCase")]
pub enum Stream {
    Stdout,
    Stderr,
    /// Messages from Studio itself (cancellation steps, warnings), never from the process.
    Studio,
}

impl Stream {
    fn tag(self) -> &'static str {
        match self {
            Stream::Stdout => "[stdout] ",
            Stream::Stderr => "[stderr] ",
            Stream::Studio => "[studio] ",
        }
    }
}

#[derive(Serialize, Clone, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct OutputLine {
    /// Position in the run's output, starting at 0. Lets the UI merge a snapshot with live events.
    pub seq: u64,
    pub stream: Stream,
    pub text: String,
}

static ANSI: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\x1b\[[0-9;?]*[ -/]*[@-~]|\x1b\][^\x07\x1b]*(\x07|\x1b\\)").unwrap()
});

/// Secret patterns. Values are replaced, the surrounding text is kept so logs stay readable.
static SECRETS: LazyLock<Vec<(Regex, &'static str)>> = LazyLock::new(|| {
    vec![
        (Regex::new(r"(?i)\bbearer\s+[a-z0-9._~+/=-]{8,}").unwrap(), "Bearer [redacted]"),
        // Common provider key shapes: sk-..., sk_live_..., xi-..., AIza...
        (Regex::new(r"\b(?:sk|pk|rk)[-_](?:live_|test_|proj-|ant-)?[A-Za-z0-9_-]{16,}").unwrap(), "[redacted-key]"),
        (Regex::new(r"\bAIza[0-9A-Za-z_-]{30,}").unwrap(), "[redacted-key]"),
        // Last, so token shapes above are already masked. key=value / key: value for names that usually hold secrets
        (
            Regex::new(r#"(?i)\b([a-z0-9_]*(?:api[_-]?key|secret|token|password|passwd|authorization)[a-z0-9_]*)(\s*[:=]\s*)("[^"]*"|'[^']*'|\S+)"#).unwrap(),
            "$1$2[redacted]",
        ),
    ]
});

/// Removes secrets from one line of text.
pub fn redact(text: &str) -> String {
    let mut out = text.to_string();
    for (re, replacement) in SECRETS.iter() {
        if re.is_match(&out) {
            out = re.replace_all(&out, *replacement).into_owned();
        }
    }
    out
}

/// Turns raw bytes of one line into display text: lossy UTF-8, no trailing newline, only the last
/// carriage-return segment (progress bars redraw with \r), no ANSI escapes or other control
/// characters, redacted, and length-capped. Redaction comes before the cap, so a secret cannot
/// survive by being cut in half.
#[cfg(test)]
pub fn clean_line(raw: &[u8]) -> String {
    clean_line_with(raw, &Redactor::none())
}

/// [`clean_line`] that also removes this run's exact secrets (before and after cleaning).
pub fn clean_line_with(raw: &[u8], redactor: &Redactor) -> String {
    let text = redactor.exact(&String::from_utf8_lossy(raw));
    let text = text.trim_end_matches(['\n', '\r']);
    let text = text.rsplit('\r').next().unwrap_or("");
    let text = ANSI.replace_all(text, "");
    let text: String = text
        .chars()
        .filter(|c| *c == '\t' || !c.is_control())
        .collect();
    let mut text = redactor.all(&text);
    if text.chars().count() > MAX_LINE_CHARS {
        text = text.chars().take(MAX_LINE_CHARS).collect::<String>() + " …[line cut]";
    }
    text
}

/// What replaces an exact secret.
pub const REDACTED: &str = "[redacted]";

/// The secrets of one run or probe, removed wherever its text goes (UI, log, records, errors).
#[derive(Clone, Default)]
pub struct Redactor {
    secrets: Vec<Secret>,
}

impl Redactor {
    pub fn none() -> Self {
        Redactor::default()
    }

    /// Very short values are not treated as secrets (they would mask ordinary words).
    pub fn new(secrets: impl IntoIterator<Item = Secret>) -> Self {
        Redactor {
            secrets: secrets
                .into_iter()
                .filter(|s| s.expose().len() >= 8)
                .collect(),
        }
    }

    /// Replaces every exact occurrence of a secret.
    pub fn exact(&self, text: &str) -> String {
        let mut out = text.to_string();
        for s in &self.secrets {
            if out.contains(s.expose()) {
                out = out.replace(s.expose(), REDACTED);
            }
        }
        out
    }

    /// Exact secrets, then the general patterns.
    pub fn all(&self, text: &str) -> String {
        redact(&self.exact(text))
    }

    /// Where an over-long line may be split without cutting through a secret: before any tail
    /// that could be the start of a secret whose rest has not arrived yet. Whole secrets in the
    /// part before the cut are removed by the line's own redaction.
    pub fn safe_cut(&self, line: &[u8]) -> usize {
        let mut cut = line.len();
        for s in &self.secrets {
            let secret = s.expose().as_bytes();
            let longest = secret.len().saturating_sub(1).min(line.len());
            for k in (1..=longest).rev() {
                if line[line.len() - k..] == secret[..k] {
                    cut = cut.min(line.len() - k);
                    break;
                }
            }
            // A whole secret that ends exactly at the end stays whole in the first part.
        }
        cut
    }
}

/// Collects a run's output: assigns sequence numbers, keeps the most recent lines in memory,
/// queues lines for the next UI batch, and writes the log file up to a byte cap. When the cap is
/// reached the log keeps its head; the tail is appended when the run ends.
pub struct OutputBuffer {
    next_seq: u64,
    recent: VecDeque<OutputLine>,
    recent_cap: usize,
    pending: Vec<OutputLine>,
    log: Option<BufWriter<File>>,
    log_bytes: u64,
    log_cap: u64,
    truncated: bool,
    omitted_from_log: u64,
    redactor: Redactor,
}

impl OutputBuffer {
    pub fn new(log: Option<File>, log_cap: u64, recent_cap: usize) -> Self {
        OutputBuffer {
            next_seq: 0,
            recent: VecDeque::new(),
            recent_cap: recent_cap.max(1),
            pending: Vec::new(),
            log: log.map(BufWriter::new),
            log_bytes: 0,
            log_cap,
            truncated: false,
            omitted_from_log: 0,
            redactor: Redactor::none(),
        }
    }

    /// Removes these exact secrets from every line, Studio's own included, before it is kept,
    /// logged or sent to the UI.
    pub fn with_redactor(mut self, redactor: Redactor) -> Self {
        self.redactor = redactor;
        self
    }

    pub fn push(&mut self, stream: Stream, text: String) {
        let line = OutputLine {
            seq: self.next_seq,
            stream,
            text: self.redactor.all(&text),
        };
        self.next_seq += 1;
        self.write_log(&line);
        if self.recent.len() == self.recent_cap {
            self.recent.pop_front();
        }
        self.recent.push_back(line.clone());
        self.pending.push(line);
    }

    fn write_log(&mut self, line: &OutputLine) {
        let Some(log) = self.log.as_mut() else { return };
        let bytes = (line.stream.tag().len() + line.text.len() + 1) as u64;
        if self.truncated || self.log_bytes + bytes > self.log_cap {
            self.truncated = true;
            self.omitted_from_log += 1;
            return;
        }
        if writeln!(log, "{}{}", line.stream.tag(), line.text).is_ok() {
            self.log_bytes += bytes;
        }
    }

    pub fn take_pending(&mut self) -> Vec<OutputLine> {
        std::mem::take(&mut self.pending)
    }

    /// Lines still in memory, and how many earlier lines were dropped from memory.
    pub fn snapshot(&self) -> (Vec<OutputLine>, u64) {
        let first = self.recent.front().map(|l| l.seq).unwrap_or(self.next_seq);
        (self.recent.iter().cloned().collect(), first)
    }

    pub fn truncated(&self) -> bool {
        self.truncated
    }

    /// Completes the log: if it was capped, appends a marker and the in-memory tail.
    pub fn finish_log(&mut self) {
        let Some(mut log) = self.log.take() else {
            return;
        };
        if self.truncated {
            let last_logged = self.next_seq - self.omitted_from_log;
            let tail: Vec<&OutputLine> = self
                .recent
                .iter()
                .filter(|l| l.seq >= last_logged)
                .collect();
            let skipped = self.omitted_from_log - tail.len() as u64;
            let _ = writeln!(
                log,
                "{}… {skipped} lines omitted: the log reached its size limit; the last {} lines follow …",
                Stream::Studio.tag(),
                tail.len()
            );
            for l in tail {
                let _ = writeln!(log, "{}{}", l.stream.tag(), l.text);
            }
        }
        let _ = log.flush();
    }
}

/// Reads a finished run's log back into lines (at most the last `max_lines`).
/// Returns the lines and whether older lines were left out.
pub fn read_log(path: &Path, max_lines: usize) -> std::io::Result<(Vec<OutputLine>, bool)> {
    let reader = BufReader::new(File::open(path)?);
    let mut lines: VecDeque<OutputLine> = VecDeque::new();
    let mut dropped = false;
    for (i, raw) in reader.split(b'\n').enumerate() {
        let raw = raw?;
        let text = String::from_utf8_lossy(&raw).into_owned();
        let (stream, body) = if let Some(rest) = text.strip_prefix(Stream::Stdout.tag()) {
            (Stream::Stdout, rest)
        } else if let Some(rest) = text.strip_prefix(Stream::Stderr.tag()) {
            (Stream::Stderr, rest)
        } else if let Some(rest) = text.strip_prefix(Stream::Studio.tag()) {
            (Stream::Studio, rest)
        } else {
            (Stream::Stdout, text.as_str())
        };
        if lines.len() == max_lines {
            lines.pop_front();
            dropped = true;
        }
        lines.push_back(OutputLine {
            seq: i as u64,
            stream,
            text: body.to_string(),
        });
    }
    Ok((lines.into(), dropped))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cleans_progress_bars_ansi_and_control_characters() {
        assert_eq!(clean_line(b"10%\r50%\r100% done\n"), "100% done");
        assert_eq!(clean_line(b"\x1b[32mok\x1b[0m tests\r\n"), "ok tests");
        assert_eq!(clean_line(b"a\x07b\tc"), "ab\tc");
        assert_eq!(clean_line(&[0xff, b'x']), "\u{fffd}x");
        let long = vec![b'x'; MAX_LINE_CHARS + 50];
        assert!(clean_line(&long).ends_with("…[line cut]"));
    }

    #[test]
    fn exact_secrets_are_removed_before_cleaning_and_before_the_length_cap() {
        let key = "zq-canary-7f3a9c1e5b";
        let r = Redactor::new([
            crate::services::credentials::Secret::new(key.into()),
            crate::services::credentials::Secret::new("short".into()),
        ]);
        assert_eq!(
            r.exact(&format!("a {key} b {key}")),
            "a [redacted] b [redacted]"
        );
        assert_eq!(
            r.exact("a short word"),
            "a short word",
            "values under 8 characters are ignored"
        );
        // At the cap: without redaction first, the first part of the key would survive the cut.
        let line = format!("{}{key}", "y".repeat(MAX_LINE_CHARS - 5));
        let out = clean_line_with(line.as_bytes(), &r);
        assert!(!out.contains("zq-ca"), "{}", &out[out.len() - 40..]);
        // Hidden behind a carriage return or ANSI colour codes.
        assert_eq!(
            clean_line_with(format!("{key}\rdone").as_bytes(), &r),
            "done"
        );
        assert_eq!(
            clean_line_with(format!("\x1b[31m{key}\x1b[0m").as_bytes(), &r),
            "[redacted]"
        );
    }

    #[test]
    fn long_lines_are_never_split_inside_a_secret() {
        let key = "zq-canary-7f3a9c1e5b";
        let r = Redactor::new([crate::services::credentials::Secret::new(key.into())]);
        for k in 1..key.len() {
            let line = format!("{}{}", "x".repeat(100), &key[..k]);
            assert_eq!(r.safe_cut(line.as_bytes()), 100, "prefix of length {k}");
        }
        let whole = format!("{}{key}", "x".repeat(100));
        assert_eq!(r.safe_cut(whole.as_bytes()), whole.len());
        assert_eq!(r.safe_cut(b"plain text"), 10);
        assert_eq!(Redactor::none().safe_cut(b"abc"), 3);
    }

    #[test]
    fn redacts_common_secret_shapes() {
        assert_eq!(
            redact("ELEVENLABS_API_KEY=abc123xyz"),
            "ELEVENLABS_API_KEY=[redacted]"
        );
        assert_eq!(redact(r#"token: "s3cr3t value""#), "token: [redacted]");
        let auth = redact("Authorization: Bearer abcdefgh12345678");
        assert!(!auth.contains("abcdefgh12345678"), "{auth}");
        assert_eq!(
            redact("using sk-proj-ABCDEFGHIJKLMNOPQRSTUV now"),
            "using [redacted-key] now"
        );
        assert_eq!(
            redact("curl -H 'x' Bearer abcdefgh12345678"),
            "curl -H 'x' Bearer [redacted]"
        );
        assert_eq!(
            redact("render 12 frames, token budget fine"),
            "render 12 frames, token budget fine"
        );
        assert_eq!(redact("rendered scene sk-2 ok"), "rendered scene sk-2 ok");
    }

    #[test]
    fn buffer_numbers_lines_keeps_recent_and_batches() {
        let mut b = OutputBuffer::new(None, 1024, 3);
        for i in 0..5 {
            b.push(Stream::Stdout, format!("l{i}"));
        }
        let pending = b.take_pending();
        assert_eq!(pending.len(), 5);
        assert_eq!(pending[4].seq, 4);
        assert!(b.take_pending().is_empty());
        let (recent, first) = b.snapshot();
        assert_eq!(first, 2);
        assert_eq!(
            recent.iter().map(|l| l.text.as_str()).collect::<Vec<_>>(),
            ["l2", "l3", "l4"]
        );
    }

    #[test]
    fn log_keeps_head_and_tail_when_capped() {
        let t = tempfile::tempdir().unwrap();
        let path = t.path().join("run.log");
        let mut b = OutputBuffer::new(Some(File::create(&path).unwrap()), 60, 2);
        for i in 0..10 {
            b.push(
                if i % 2 == 0 {
                    Stream::Stdout
                } else {
                    Stream::Stderr
                },
                format!("line {i}"),
            );
        }
        assert!(b.truncated());
        b.finish_log();
        let (lines, _) = read_log(&path, 100).unwrap();
        let texts: Vec<&str> = lines.iter().map(|l| l.text.as_str()).collect();
        assert_eq!(texts.first(), Some(&"line 0"));
        assert!(texts.iter().any(|t| t.contains("lines omitted")));
        assert_eq!(&texts[texts.len() - 2..], ["line 8", "line 9"]);
        assert_eq!(lines[1].stream, Stream::Stderr);
    }

    #[test]
    fn read_log_returns_only_the_last_lines() {
        let t = tempfile::tempdir().unwrap();
        let path = t.path().join("run.log");
        std::fs::write(&path, "[stdout] a\n[stderr] b\n[studio] c\n").unwrap();
        let (lines, dropped) = read_log(&path, 2).unwrap();
        assert!(dropped);
        assert_eq!(lines.len(), 2);
        assert_eq!(lines[0].stream, Stream::Stderr);
        assert_eq!(lines[1].stream, Stream::Studio);
    }
}
