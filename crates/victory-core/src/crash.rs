//! What a crash leaves behind: a text report beside the run's log
//! (`crash-<stamp>.txt`), which the launcher offers to send to the
//! project's issue tracker. Nothing is sent by itself, and nothing here
//! contacts the network.
//!
//! A panic of ours and an error return each write one ([`install`],
//! [`report_error`]); so does an exception of the title's own code that nobody
//! handled ([`report_crash`]), which the loader reports.
//!
//! The report holds what a developer asks for first: the build, the panic or
//! the error, the thread and the backtrace, the host's lines of the log (GPU,
//! driver, shader model), the `VICTORY_*` settings and the tail of the log.
//!
//! `TEQUESTA_APP_VERSION` (the launcher sets it) names the build in the
//! report; a run started another way names the crate's version.

use std::fmt::Display;
use std::path::PathBuf;

/// Bytes of the log kept in the report (its end).
const LOG_TAIL_BYTES: u64 = 256 << 10;
/// The host's lines looked for in the whole log (GPU, driver, shader model).
const HOST_MARKERS: &[&str] = &[
    "\"adapter=",
    "adapter=",
    "host driver",
    "host shader model",
    "host wave lanes",
    "host D3D12 device ready",
    "runtime=",
    "Streamline loaded",
    "device removed",
];

/// Installs the panic hook: every panic of this process writes a report.
/// The hook chains to the one installed before it, so the console still gets
/// the message.
pub fn install() {
    use std::sync::Once;
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        let previous = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |info| {
            let thread = std::thread::current();
            let name = thread.name().unwrap_or("unnamed").to_owned();
            let backtrace = format!("{}", std::backtrace::Backtrace::force_capture());
            let written = write("panic", &name, &format!("{info}"), Some(&backtrace));
            if let Some(path) = &written {
                eprintln!("tequesta: crash report written to {}", path.display());
            }
            previous(info);
        }));
    });
}

/// A run that ended with an error rather than a panic (a failed device, a
/// missing file): the same report, without a backtrace. The first error
/// reported is the one written: a second call is a no-op, so a caller that
/// reports before showing the window and one that reports on the way out
/// leave a single report.
pub fn report_error(error: &dyn Display) -> Option<PathBuf> {
    use std::sync::atomic::{AtomicBool, Ordering};
    static REPORTED: AtomicBool = AtomicBool::new(false);
    if REPORTED.swap(true, Ordering::Relaxed) {
        return None;
    }
    let name = std::thread::current();
    let name = name.name().unwrap_or("unnamed").to_owned();
    write("error", &name, &format!("{error:#}"), None)
}

/// A crash of the title's own code: an exception nobody handled (an access
/// violation, a breakpoint a title asserts with). It is not a panic of ours,
/// so the panic hook never sees it and the run used to leave only
/// `crashes.log`; this writes the same report a panic does, once per process.
///
/// `message` is the text the caller already built (the faulting instruction,
/// the registers and the frames), so it is passed whole.
pub fn report_crash(kind: &str, message: &str) -> Option<PathBuf> {
    use std::sync::atomic::{AtomicBool, Ordering};
    static REPORTED: AtomicBool = AtomicBool::new(false);
    if REPORTED.swap(true, Ordering::Relaxed) {
        return None;
    }
    let name = std::thread::current();
    let name = name.name().unwrap_or("unnamed").to_owned();
    write(kind, &name, message, None)
}

/// Where reports are written: beside the run's log when it has one, else
/// under `%LOCALAPPDATA%\victory\logs`.
fn report_dir() -> PathBuf {
    if let Some(log) = std::env::var_os("VICTORY_LOG_FILE")
        .filter(|path| !path.is_empty())
        .map(PathBuf::from)
        && let Some(dir) = log.parent()
        && !dir.as_os_str().is_empty()
    {
        return dir.to_path_buf();
    }
    std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."))
        .join("victory")
        .join("logs")
}

fn write(kind: &str, thread: &str, message: &str, backtrace: Option<&str>) -> Option<PathBuf> {
    let dir = report_dir();
    std::fs::create_dir_all(&dir).ok()?;
    let stamp = stamp();
    let path = dir.join(format!("crash-{stamp}.txt"));
    let log = std::env::var_os("VICTORY_LOG_FILE").map(PathBuf::from);
    let mut text = String::new();
    let version = std::env::var("TEQUESTA_APP_VERSION")
        .ok()
        .filter(|v| !v.trim().is_empty())
        .unwrap_or_else(|| env!("CARGO_PKG_VERSION").to_owned());
    text.push_str(&format!("tequesta={version}\n"));
    text.push_str(&format!("kind={kind}\n"));
    text.push_str(&format!("created={stamp}\n"));
    text.push_str(&format!(
        "os={} arch={} cpus={}\n",
        std::env::consts::OS,
        std::env::consts::ARCH,
        std::thread::available_parallelism().map_or(0, |n| n.get()),
    ));
    if let Ok(cpu) = std::env::var("PROCESSOR_IDENTIFIER") {
        text.push_str(&format!("cpu={cpu}\n"));
    }
    if let Some(path) = &log {
        text.push_str(&format!("log={}\n", path.display()));
    }
    text.push_str(&format!("thread={thread}\n"));
    for line in message.lines() {
        text.push_str(&format!("message={line}\n"));
    }
    // The host's lines: the GPU, the driver, the shader model are what most reports turn on.
    if let Some(path) = &log
        && let Ok(content) = std::fs::read(path)
    {
        let content = String::from_utf8_lossy(&content);
        for marker in HOST_MARKERS {
            if let Some(at) = content.find(marker) {
                let start = content[..at].rfind('\n').map_or(0, |n| n + 1);
                let end = content[at..].find('\n').map_or(content.len(), |n| at + n);
                let line = content[start..end].trim();
                let line = line.split_once("] ").map_or(line, |(_, rest)| rest);
                let line = line.split_once("Z  ").map_or(line, |(_, rest)| rest);
                text.push_str(&format!("host={line}\n"));
            }
        }
    }
    let mut settings: Vec<(String, String)> = std::env::vars()
        .filter(|(key, _)| key.starts_with("VICTORY_") && !key.starts_with("VICTORY_MENU_"))
        .collect();
    settings.sort();
    for (key, value) in settings {
        text.push_str(&format!("setting={key}={value}\n"));
    }
    if let Some(backtrace) = backtrace {
        text.push_str("backtrace=\n");
        text.push_str(backtrace);
        if !backtrace.ends_with('\n') {
            text.push('\n');
        }
    }
    text.push_str("log_tail=\n");
    if let Some(path) = &log {
        if let Ok(file) = std::fs::File::open(path) {
            use std::io::{Read, Seek, SeekFrom};
            let mut file = file;
            let len = file.metadata().map(|m| m.len()).unwrap_or(0);
            let from = len.saturating_sub(LOG_TAIL_BYTES);
            if file.seek(SeekFrom::Start(from)).is_ok() {
                let mut tail = Vec::new();
                let _ = file.take(LOG_TAIL_BYTES).read_to_end(&mut tail);
                text.push_str(&String::from_utf8_lossy(&tail));
            }
        }
    } else {
        text.push_str("(this run had no log file)\n");
    }
    std::fs::write(&path, text).ok()?;
    Some(path)
}

/// `YYYYMMDD-HHMMSS` in UTC, from the system clock.
fn stamp() -> String {
    use std::time::{SystemTime, UNIX_EPOCH};
    let seconds = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    // (split into days and seconds of the day; a civil date from days since 1970, as
    // `Howard Hinnant`'s algorithm)
    let days = seconds / 86_400;
    let of_day = seconds % 86_400;
    let (hour, minute, second) = (of_day / 3600, of_day % 3600 / 60, of_day % 60);
    let (mut year, mut month, mut day) = (1970i64, 1i64, 1i64);
    let mut remaining = days as i64;
    loop {
        let leap = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
        let year_days = if leap { 366 } else { 365 };
        if remaining < year_days {
            break;
        }
        remaining -= year_days;
        year += 1;
    }
    let months = [31, 28, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31];
    for (index, days_in_month) in months.iter().enumerate() {
        let leap = (month == 2) && year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
        let days_in_month = if leap { *days_in_month + 1 } else { *days_in_month };
        if remaining < days_in_month {
            month = index as i64 + 1;
            day = remaining + 1;
            break;
        }
        remaining -= days_in_month;
    }
    format!("{year:04}{month:02}{day:02}-{hour:02}{minute:02}{second:02}")
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The tests that set `VICTORY_LOG_FILE` take turns: `cargo test` runs them
    /// in parallel threads of one process, and they share the environment.
    static ENV: std::sync::Mutex<()> = std::sync::Mutex::new(());

    #[test]
    fn a_report_names_the_build_and_keeps_the_log_tail() {
        let dir = tempfile::tempdir().unwrap();
        let log = dir.path().join("run.log");
        std::fs::write(&log, "first line\nsecond line\n").unwrap();
        let env = ENV.lock().unwrap_or_else(|e| e.into_inner());
        // SAFETY: no other test of this module holds `ENV`.
        unsafe { std::env::set_var("VICTORY_LOG_FILE", &log) };
        let path = report_error(&"something failed").expect("a report");
        let text = std::fs::read_to_string(&path).unwrap();
        unsafe { std::env::remove_var("VICTORY_LOG_FILE") };
        drop(env);
        assert_eq!(path.parent(), Some(dir.path()));
        assert!(text.contains("kind=error"));
        assert!(text.contains("message=something failed"));
        assert!(text.contains("second line"), "the log tail is in the report");
        assert!(text.contains("tequesta="));
    }

    #[test]
    fn a_title_crash_writes_one_report_and_says_so() {
        let dir = tempfile::tempdir().unwrap();
        let log = dir.path().join("run.log");
        std::fs::write(&log, "the log's last line\n").unwrap();
        let env = ENV.lock().unwrap_or_else(|e| e.into_inner());
        // SAFETY: no other test of this module holds `ENV`.
        unsafe { std::env::set_var("VICTORY_LOG_FILE", &log) };
        let path = report_crash("crash", "VIctory: unhandled exception 0xc0000005\n  #0 title+0x1").unwrap();
        let second = report_crash("crash", "again");
        unsafe { std::env::remove_var("VICTORY_LOG_FILE") };
        drop(env);
        assert_eq!(path.parent(), Some(dir.path()));
        assert_eq!(second, None, "one report per process");
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.contains("kind=crash"));
        assert!(text.contains("message=VIctory: unhandled exception 0xc0000005"));
        assert!(text.contains("message=  #0 title+0x1"), "the frames are kept whole");
        assert!(text.contains("the log's last line"), "the log tail is in the report");
    }

    #[test]
    fn the_stamp_is_a_date_and_a_time() {
        let stamp = stamp();
        assert_eq!(stamp.len(), 15, "{stamp}");
        assert_eq!(&stamp[8..9], "-", "{stamp}");
        assert!(stamp.chars().filter(|c| c.is_ascii_digit()).count() == 14);
    }
}
