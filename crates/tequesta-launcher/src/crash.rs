//! The window a crash opens: what the run left behind, and what to do with it.
//!
//! Nothing is sent by the launcher itself. "Open a GitHub issue" opens the
//! tracker's new-issue page in the browser with the report already in it, and
//! the user submits it there (so the report is theirs to send, and no token of
//! ours travels in the binary). "Save report" writes a zip the user can attach
//! to an issue or send in a message.
//!
//! The report itself is the runtime's (`victory_core::crash`), written beside
//! the run's log as `crash-<stamp>.txt` when it panics or ends with an error.

use std::io::Write;
use std::path::{Path, PathBuf};

/// The longest issue body a browser accepts in a URL without cutting it.
const BODY_CHARS: usize = 6000;

pub struct CrashDialog {
    pub code: i32,
    /// The whole report (`crash-*.txt`), or what the launcher can say when there is none.
    pub report: String,
    /// Where the report was read from.
    pub report_path: Option<PathBuf>,
    pub log_path: Option<PathBuf>,
    pub settings_path: Option<PathBuf>,
    pub status: String,
}

impl CrashDialog {
    /// The report of a run that ended with exit `code`, if it left one: the newest
    /// `crash-*.txt` beside its log, and failing that the log's own tail is all there is
    /// (a run killed from outside, a hung card: nothing wrote a report).
    pub fn find(log_path: Option<&Path>, code: i32) -> Self {
        let dir = log_path.and_then(Path::parent);
        let newest = dir.and_then(newest_report);
        let (report, report_path) = match &newest {
            Some(path) => (
                std::fs::read_to_string(path).unwrap_or_default(),
                Some(path.clone()),
            ),
            None => (String::new(), None),
        };
        let report = if report.is_empty() {
            format!(
                "kind=killed\ntequesta={}\nmessage=The run ended with exit code {code} and left no crash report \\
                 (killed from outside, or the card was removed or hung).\n",
                env!("TEQUESTA_VERSION")
            )
        } else {
            report
        };
        let settings_path = log_path
            .and_then(Path::parent)
            .map(|dir| dir.join("victory-settings.txt"))
            .filter(|path| path.is_file());
        Self {
            code,
            report,
            report_path,
            log_path: log_path.map(Path::to_path_buf),
            settings_path,
            status: String::new(),
        }
    }

    /// The lines a dialog shows and an issue's title comes from.
    pub fn headline(&self) -> String {
        let get = |key: &str| {
            self.report
                .lines()
                .find_map(|line| line.strip_prefix(&format!("{key}=")))
                .unwrap_or("")
                .to_owned()
        };
        let kind = get("kind");
        let message = get("message");
        let message = if message.is_empty() { format!("exit code {}", self.code) } else { message };
        format!("{kind}: {message}")
    }

    /// The text of an issue: the report without the backtrace's frames, cut to what a URL
    /// takes, with the log's own tail kept whole.
    pub fn body(&self) -> String {
        let mut text = String::new();
        let mut in_backtrace = false;
        let mut in_tail = false;
        let mut tail = String::new();
        for line in self.report.lines() {
            if line == "backtrace=" {
                in_backtrace = true;
                text.push_str("backtrace: (see the saved report; the frames do not fit in an issue)\n");
                continue;
            }
            if line == "log_tail=" {
                in_backtrace = false;
                in_tail = true;
                continue;
            }
            if in_backtrace {
                continue;
            }
            if in_tail {
                tail.push_str(line);
                tail.push('\n');
                continue;
            }
            text.push_str(line);
            text.push('\n');
        }
        // The log tail is kept to its last lines, which is where the failure is.
        let tail_lines: Vec<&str> = tail.lines().collect();
        let keep = tail_lines.len().saturating_sub(120);
        let tail: String = tail_lines[keep..].join("\n");
        let tail = tail
            .replace('\r', "")
            .replace(['\u{0000}', '\u{2028}', '\u{2029}'], "");
        text.push_str("\nlog (last lines):\n```\n");
        text.push_str(&tail);
        text.push_str("\n```\n");
        if self.status.is_empty() {
            text.push_str("\n(report from `Tequesta ");
            text.push_str(env!("TEQUESTA_VERSION"));
            text.push_str("`)\n");
        }
        // A report goes to a public tracker: the user's own profile path is no one's business.
        if let Some(home) = std::env::var_os("USERPROFILE") {
            let home = home.to_string_lossy();
            if home.len() > 3 {
                text = text.replace(home.as_ref(), r"C:\Users\<user>");
                text = text.replace(&home.replace('\\', "/"), "C:/Users/<user>");
            }
        }
        truncate(text, BODY_CHARS)
    }

    /// The tracker's new-issue page, with the report in it: `labels=crash`.
    pub fn issue_url(&self, repo_slug: &str) -> String {
        let title = format!("[crash] {}", self.headline());
        let title: String = title.chars().take(120).collect();
        format!(
            "https://github.com/{repo_slug}/issues/new?labels=crash&title={}&body={}",
            encode(&title),
            encode(&self.body()),
        )
    }

    /// Opens the new-issue page in the default browser.
    pub fn open_issue(&mut self, repo_slug: &str) {
        let url = self.issue_url(repo_slug);
        self.status = match open(&url) {
            Ok(()) => "Opened the issue page in your browser. Submit it there.".to_owned(),
            Err(e) => format!("Could not open the browser: {e}. Use Copy report instead."),
        };
    }

    /// Writes a zip with the report, the log and the settings: what to attach when the
    /// browser is not the way to report it.
    pub fn save(&mut self, to: &Path) -> String {
        let file = match std::fs::File::create(to) {
            Ok(file) => file,
            Err(e) => {
                let message = format!("Could not write {}: {e}", to.display());
                self.status = message.clone();
                return message;
            }
        };
        let mut zip = zip::ZipWriter::new(file);
        let options = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated);
        let mut add = |name: &str, text: String| {
            if zip.start_file(name, options).is_ok() {
                let _ = zip.write_all(text.as_bytes());
            }
        };
        add("crash.txt", self.report.clone());
        if let Some(log) = &self.log_path
            && let Ok(text) = std::fs::read(log)
        {
            add("run.log", String::from_utf8_lossy(&text).into_owned());
        }
        if let Some(settings) = &self.settings_path
            && let Ok(text) = std::fs::read(settings)
        {
            add("victory-settings.txt", String::from_utf8_lossy(&text).into_owned());
        }
        if let Err(e) = zip.finish() {
            let message = format!("Could not finish {}: {e}", to.display());
            self.status = message.clone();
            return message;
        }
        let message = format!("Report saved to {}.", to.display());
        self.status = message.clone();
        message
    }
}

/// The newest `crash-*.txt` in `dir`.
fn newest_report(dir: &Path) -> Option<PathBuf> {
    let mut best: Option<(std::time::SystemTime, PathBuf)> = None;
    for entry in std::fs::read_dir(dir).ok()? {
        let Ok(entry) = entry else { continue };
        let name = entry.file_name();
        let name = name.to_string_lossy();
        if !(name.starts_with("crash-") && name.ends_with(".txt")) {
            continue;
        }
        let Ok(modified) = entry.metadata().and_then(|m| m.modified()) else { continue };
        if best.as_ref().is_none_or(|(when, _)| modified > *when) {
            best = Some((modified, entry.path()));
        }
    }
    best.map(|(_, path)| path)
}

fn open(url: &str) -> std::io::Result<()> {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        std::process::Command::new("cmd")
            .args(["/C", "start", "", url])
            .creation_flags(CREATE_NO_WINDOW)
            .spawn()
            .map(|_| ())
    }
    #[cfg(not(windows))]
    {
        std::process::Command::new("xdg-open").arg(url).spawn().map(|_| ())
    }
}

fn truncate(text: String, chars: usize) -> String {
    if text.chars().count() <= chars {
        return text;
    }
    let mut out: String = text.chars().take(chars).collect();
    out.push_str("\n\n(report shortened)");
    out
}

/// `application/x-www-form-urlencoded`, as the issue page expects.
fn encode(text: &str) -> String {
    let mut out = String::with_capacity(text.len() * 3);
    for byte in text.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' => {
                out.push(byte as char)
            }
            b' ' => out.push('+'),
            _ => out.push_str(&format!("%{byte:02X}")),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dialog(report: &str) -> CrashDialog {
        CrashDialog {
            code: 0,
            report: report.to_owned(),
            report_path: None,
            log_path: None,
            settings_path: None,
            status: String::new(),
        }
    }

    #[test]
    fn the_headline_is_the_kind_and_the_message() {
        let d = dialog("tequesta=0.1.5\nkind=panic\nmessage=called `Option::unwrap()` on a `None` value\n");
        assert_eq!(d.headline(), "panic: called `Option::unwrap()` on a `None` value");
    }

    #[test]
    fn an_issue_url_carries_the_report_and_leaves_the_frames_out() {
        let d = dialog(
            "kind=panic\nmessage=boom\nbacktrace=\n  0: std::panicking\n  1: victory::run\nlog_tail=\nline one\nline two\n",
        );
        let url = d.issue_url("0v3rr/Tequesta");
        assert!(url.starts_with("https://github.com/0v3rr/Tequesta/issues/new?labels=crash&title="));
        assert!(url.contains("boom"));
        assert!(url.contains("line+two"), "the log tail is kept: {url}");
        assert!(!url.contains("std%3A%3Apanicking"), "the frames are not: {url}");
        // A URL of this size is well inside what a browser takes.
        assert!(d.body().chars().count() <= BODY_CHARS + 40);
    }

    #[test]
    fn a_long_report_is_cut_and_says_so() {
        let d = dialog(&format!("kind=error\nmessage={}\n", "x".repeat(BODY_CHARS * 2)));
        assert!(d.body().ends_with("(report shortened)"));
    }
}
