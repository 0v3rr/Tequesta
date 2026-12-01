//! The window a crash opens: what the run left behind, and what to do with it.
//!
//! Nothing is sent by the launcher itself. "Open a GitHub issue" opens the
//! tracker's new-issue page in the browser with the report already in it, and
//! the user submits it there (so the report is theirs to send, and no token of
//! ours travels in the binary). "Copy issue" puts a short Markdown summary on
//! the clipboard. "Save report" writes a zip the user can attach to an issue
//! or send in a message.
//!
//! The report itself is the runtime's (`victory_core::crash`), written beside
//! the run's log as `crash-<stamp>.txt` when it panics or ends with an error.
//! This module adds the launcher's own log and the title's `crashes.log`, so a
//! report that could not name its log still carries the end of the session.

use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use crate::hardware::Hardware;

/// The longest issue body a browser accepts in a URL without cutting it.
const BODY_CHARS: usize = 6000;
/// Bytes of a file read for a tail.
const TAIL_BYTES: u64 = 256 << 10;
/// Lines of the session log promised by the Markdown summary.
const SUMMARY_LOG_LINES: usize = 150;
/// Lines of `crashes.log` kept in the summary and the issue body.
const CRASH_LOG_LINES: usize = 40;

/// What an exit code says about the run, in words. The number alone makes every
/// report read like a guess ("killed from outside"), when in fact the codes name
/// the failure: an exception of the title's own code, or DXGI handing the device
/// back. The codes are the ones the reports carry.
///
/// `0xC0000005` alone does not say *whose* code faulted: a driver's compiler
/// can end a run too. `exit_code_name_with` names the module when the report
/// has one; this is the wording for when it does not.
pub fn exit_code_name(code: i32) -> &'static str {
    match code as u32 {
        0xC000_0005 => "an access violation",
        0xC000_001D => "an uncaught C++ exception in the title",
        0xC000_00FD => "a stack overflow in the title",
        0xC000_0409 => "a fail-fast: the title overran its stack or corrupted its heap",
        0x8000_0003 => "a breakpoint: the title failed an assertion",
        0x8007_000E => "the host ran out of memory (E_OUTOFMEMORY)",
        0x887A_0005 => "the card was removed (DXGI_ERROR_DEVICE_REMOVED)",
        0x887A_0006 => "the card stopped answering (DXGI_ERROR_DEVICE_HUNG)",
        0x887A_0007 => "the card was reset (DXGI_ERROR_DEVICE_RESET)",
        _ => "killed from outside, or the card was removed or hung",
    }
}

/// GPU driver modules: a crash in one is the driver's, not the title's.
const DRIVER_MODULES: &[&str] = &[
    "amdxc64.dll",
    "amdxc32.dll",
    "atidxx64.dll",
    "atidxx32.dll",
    "nvwgf2umx.dll",
    "nvwgf2um.dll",
    "nvldumdx.dll",
    "nvldum.dll",
    "igxelpicd64.dll",
    "igd12umd64.dll",
    "igd10iumd64.dll",
    "amdvlk64.dll",
    "vulkan-1.dll",
    "opengl32.dll",
];

/// The Direct3D 12 runtime and DXGI, which the host goes through.
const D3D_MODULES: &[&str] = &[
    "d3d12.dll",
    "d3d12core.dll",
    "d3d11.dll",
    "d3d10warp.dll",
    "dxgi.dll",
];

/// Windows' own libraries: a crash here is not the title's code either.
const SYSTEM_MODULES: &[&str] = &[
    "ntdll.dll",
    "kernel32.dll",
    "kernelbase.dll",
    "ucrtbase.dll",
    "win32u.dll",
];

/// The module a report names as the one that faulted, when it does: the
/// runtime writes `... at amdxc64.dll+0x861b9f ...` and its frames
/// `#0  amdxc64.dll+0x861b9f`. The first one found wins (the head before
/// the appended `crashes.log`).
fn faulting_module(report: &str) -> Option<String> {
    for line in report.lines() {
        if let Some(at) = line.find(" at ")
            && let Some(module) = module_at(&line[at + 4..])
        {
            return Some(module);
        }
        if let Some(rest) = line.trim_start().strip_prefix("#0")
            && let Some(module) = module_at(rest.trim_start())
        {
            return Some(module);
        }
    }
    None
}

/// `<module>.dll+0x<address>` at the start of `text`, as the reports print it.
fn module_at(text: &str) -> Option<String> {
    let end = text.find("+0x")?;
    let module = &text[..end];
    let lower = module.to_ascii_lowercase();
    let named = lower.ends_with(".dll") || lower.ends_with(".exe") || lower.ends_with(".sys");
    (named && !module.chars().any(char::is_whitespace)).then(|| module.to_owned())
}

/// `an access violation in <where> (<module>)`, where `<where>` says whose
/// code the faulting module is. A crash in `amdxc64.dll` (AMD's shader
/// compiler), `nvwgf2umx.dll` or `D3D12Core.dll` is not "the title's own
/// code", and calling it that sends every reader the wrong way.
fn access_violation_name(module: Option<&str>) -> String {
    let Some(module) = module else {
        return "an access violation".to_owned();
    };
    let lower = module.to_ascii_lowercase();
    let owner = if lower.starts_with("victory-image-") {
        "the title's own code"
    } else if lower == "tequesta-runtime.exe" || lower == "victory.exe" {
        "Tequesta's own code"
    } else if DRIVER_MODULES.contains(&lower.as_str()) {
        "the GPU driver"
    } else if D3D_MODULES.contains(&lower.as_str()) {
        "the Direct3D 12 runtime"
    } else if SYSTEM_MODULES.contains(&lower.as_str())
        || lower.starts_with("vcruntime")
        || lower.starts_with("msvcp")
    {
        "a system library"
    } else {
        "a module outside the title"
    };
    format!("an access violation in {owner} ({module})")
}

/// [`exit_code_name`] with the faulting module when the report names one, or
/// with the out-of-memory wording when the logs carry the allocator's line.
fn exit_code_name_with(code: i32, module: Option<&str>, oom: Option<&str>) -> String {
    match code as u32 {
        0xC000_0005 => access_violation_name(module),
        // Rust's allocator aborts with the same code as a corrupted heap; only
        // the allocation line tells the two apart.
        0xC000_0409 => oom.map_or_else(|| exit_code_name(code).to_owned(), str::to_owned),
        _ => exit_code_name(code).to_owned(),
    }
}

/// The allocation size from Rust's `memory allocation of <n> bytes failed`,
/// which the allocator prints just before aborting with `0xC0000409`.
fn oom_allocation(text: &str) -> Option<String> {
    text.lines().find_map(|line| {
        let start = line.find("memory allocation of ")? + "memory allocation of ".len();
        let rest = &line[start..];
        let end = rest.find(" bytes failed")?;
        let size = rest[..end].trim();
        (!size.is_empty() && size.bytes().all(|byte| byte.is_ascii_digit()))
            .then(|| size.to_owned())
    })
}

/// The crash in words when the allocator failed instead of the heap being
/// corrupted: what ran out, and what the player can do about it.
fn oom_description(size: Option<&str>) -> String {
    let failed = match size {
        Some(size) => format!("memory allocation of {size} bytes failed"),
        None => "memory allocation failed".to_owned(),
    };
    format!(
        "Out of Memory (RAM / Windows commit limit exhausted): {failed}. \
         Lower the graphics preset or check the Windows page file size."
    )
}

/// The explicit failure the runtime prints before ending the process itself
/// (`victory_gpu`: `Error: this PC's Direct3D 12 cannot run the translated
/// shaders...`, then `std::process::exit(3)`): the last `Error:` line, which
/// is the one the run died on. A report is not written on that path, so
/// without this the dialog would only say "killed from outside".
fn fatal_error(text: &str) -> Option<String> {
    text.lines().rev().find_map(|line| {
        let message = line.trim().strip_prefix("Error:")?.trim();
        (!message.is_empty()).then(|| message.split_whitespace().collect::<Vec<_>>().join(" "))
    })
}

/// The advice the Shader Model 6.6 / Direct3D 12 error calls for: Windows 10's
/// own runtime lacks it, and a driver older than the shaders does too.
const AGILITY_ADVICE: &str = "Install or update the DirectX 12 Agility SDK (Download Agility SDK in the launcher's Runtime & Dependencies section), and update the graphics driver.";

fn is_shader_model_66(message: &str) -> bool {
    let lower = message.to_ascii_lowercase();
    (lower.contains("shader model 6.6") || lower.contains("translated shaders"))
        && (lower.contains("direct3d 12") || lower.contains("d3d12"))
}

/// [`fatal_error`] with the Agility SDK / driver advice when the runtime named
/// the Shader Model 6.6 failure.
fn fatal_error_description(text: &str) -> Option<String> {
    let message = fatal_error(text)?;
    if is_shader_model_66(&message) {
        Some(format!("{message} {AGILITY_ADVICE}"))
    } else {
        Some(message)
    }
}

/// The exit code as the reports write it (`0xC0000005`).
fn exit_code_hex(code: i32) -> String {
    format!("0x{:08X}", code as u32)
}

pub struct CrashDialog {
    pub code: i32,
    /// The whole report (`crash-*.txt`), plus the launcher's and the title's
    /// own tails, or what the launcher can say when there is none.
    pub report: String,
    /// Where the report was read from.
    pub report_path: Option<PathBuf>,
    pub log_path: Option<PathBuf>,
    pub settings_path: Option<PathBuf>,
    /// The title's `crashes.log`, when one from this run was found.
    pub crashes_path: Option<PathBuf>,
    /// The crash as an out-of-memory abort, when the logs show Rust's
    /// allocator failing rather than a corrupted heap.
    pub oom: Option<String>,
    /// The runtime's own `Error:` line when the run ended through
    /// `process::exit` (exit code 3) and left no report.
    pub fatal: Option<String>,
    /// The machine the launcher detected, for `report.md` when the runtime's
    /// report does not carry the GPU.
    pub hardware: Option<Hardware>,
    pub status: String,
}

impl CrashDialog {
    /// The report of a run that ended with exit `code`, if it left one: the
    /// newest `crash-*.txt` beside its log **written since `started`**, and
    /// failing that the log's own tail is all there is (a run killed from
    /// outside, a hung card: nothing wrote a report).
    ///
    /// `launcher.log` and the title's `crashes.log` are appended to the report
    /// in every case, including the fallback, so a log-less crash still shows
    /// what the session said last.
    pub fn find(
        log_path: Option<&Path>,
        code: i32,
        started: Option<SystemTime>,
        settings: Option<&Path>,
        hardware: Option<&Hardware>,
    ) -> Self {
        let dir = log_path.and_then(Path::parent);
        let newest = dir.and_then(|dir| newest_report(dir, started));
        let (report, report_path) = match &newest {
            Some(path) => match std::fs::read_to_string(path) {
                Ok(text) if !text.is_empty() => (text, Some(path.clone())),
                _ => (String::new(), None),
            },
            None => (String::new(), None),
        };
        let launcher_tail = log_path.map(|log| tail_lines(log, SUMMARY_LOG_LINES)).unwrap_or_default();
        let crashes_path = dir.and_then(|dir| newest_crashes_log(dir, started));
        let crash_tail = crashes_path
            .as_deref()
            .map(|path| tail_lines(path, SUMMARY_LOG_LINES))
            .unwrap_or_default();
        // A report that names the faulting module (the runtime's message) or,
        // without one, a log tail that still has the exception: the exit code
        // is then named with the module instead of blaming the title.
        let module = faulting_module(&report)
            .or_else(|| faulting_module(&launcher_tail))
            .or_else(|| faulting_module(&crash_tail));
        // The allocator's own line outranks the generic `0xC0000409` wording:
        // an allocation failure is not a corrupted heap.
        let oom = [&report, &launcher_tail, &crash_tail]
            .into_iter()
            .find_map(|text| oom_allocation(text))
            .map(|size| oom_description(Some(&size)));
        // A run that ends through `process::exit(3)` writes no report: the
        // runtime's own `Error:` line, at the end of the logs, is the failure.
        let fatal = report
            .is_empty()
            .then(|| {
                [&launcher_tail, &crash_tail]
                    .into_iter()
                    .find_map(|text| fatal_error_description(text))
            })
            .flatten();
        let mut report = if report.is_empty() {
            match &fatal {
                Some(message) => format!(
                    "kind=killed\ntequesta={}\nexit_code={}\nmessage={message}\n",
                    env!("TEQUESTA_VERSION"),
                    exit_code_hex(code)
                ),
                None => format!(
                    "kind=killed\ntequesta={}\nmessage=The run ended with exit code {code} ({}) and left no crash report: {}.\n",
                    env!("TEQUESTA_VERSION"),
                    exit_code_hex(code),
                    exit_code_name_with(code, module.as_deref(), oom.as_deref())
                ),
            }
        } else {
            report
        };
        append_tail(&mut report, "launcher_tail", &launcher_tail);
        append_tail(&mut report, "crash_tail", &crash_tail);
        let settings_path = find_settings(settings, dir);
        Self {
            code,
            report,
            report_path,
            log_path: log_path.map(Path::to_path_buf),
            settings_path,
            crashes_path,
            oom,
            fatal,
            hardware: hardware.cloned(),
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
        let message = if message.is_empty() {
            self.oom.clone().unwrap_or_else(|| format!("exit code {}", self.code))
        } else if let Some(oom) = &self.oom
            && message.to_ascii_lowercase().contains("fail-fast")
        {
            oom.clone()
        } else {
            message
        };
        format!("{kind}: {message}")
    }

    /// The raw report with the user's profile path and name removed.
    pub fn redacted_report(&self) -> String {
        redact(&self.report)
    }

    /// A short Markdown summary, ready to paste into a GitHub issue: build,
    /// system/GPU context, the error and its top frames, and the last 150
    /// lines of the run. It is already redacted.
    pub fn summary_markdown(&self) -> String {
        let parts = parts(&self.report);
        let get = |key: &str| {
            parts
                .head
                .iter()
                .find_map(|line| line.strip_prefix(&format!("{key}=")))
                .unwrap_or("")
        };
        let messages: Vec<&str> = parts
            .head
            .iter()
            .filter_map(|line| line.strip_prefix("message="))
            .collect();
        let hosts: Vec<&str> = parts
            .head
            .iter()
            .filter_map(|line| line.strip_prefix("host="))
            .collect();
        let settings: Vec<&str> = parts
            .head
            .iter()
            .filter_map(|line| line.strip_prefix("setting="))
            .collect();
        let first = messages
            .first()
            .copied()
            .or(self.oom.as_deref())
            .unwrap_or("the run failed");
        let kind = get("kind");
        let mut out = String::new();
        out.push_str(&format!("# [crash] {kind}: {first}\n\n"));

        out.push_str("## Build\n");
        if !get("tequesta").is_empty() {
            out.push_str(&format!("- Tequesta: `{}`\n", get("tequesta")));
        }
        if !get("kind").is_empty() {
            out.push_str(&format!("- Kind: `{}`\n", get("kind")));
        }
        if !get("created").is_empty() {
            out.push_str(&format!("- Created: `{}`\n", get("created")));
        }
        if !get("thread").is_empty() {
            out.push_str(&format!("- Thread: `{}`\n", get("thread")));
        }
        // The runtime's own error outranks the generic "killed from outside"
        // wording for the exit code as well as for the message.
        let exit_what = match &self.fatal {
            Some(message) => message.clone(),
            None => exit_code_name_with(
                self.code,
                faulting_module(&self.report).as_deref(),
                self.oom.as_deref(),
            ),
        };
        out.push_str(&format!(
            "- Exit code: `{}` ({}) — {exit_what}\n",
            self.code,
            exit_code_hex(self.code)
        ));

        out.push_str("\n## System\n");
        let os = get("os");
        let arch = get("arch");
        if !os.is_empty() || !arch.is_empty() {
            out.push_str(&format!("- OS: `{os}` `{arch}`\n"));
        }
        if !get("cpus").is_empty() {
            out.push_str(&format!("- CPUs: {}\n", get("cpus")));
        }
        if !get("cpu").is_empty() {
            out.push_str(&format!("- CPU: {}\n", get("cpu")));
        }
        if hosts.is_empty() {
            // The runtime's report only carries `host=` lines when its log had
            // them; fall back to what the launcher detected itself.
            match &self.hardware {
                Some(hw) => {
                    let gpu = hw.gpu.as_deref().unwrap_or("unknown GPU");
                    out.push_str(&format!(
                        "- GPU / driver: {gpu} (detected by the launcher; driver not in the log)\n"
                    ));
                    if let Some(vram) = hw.vram_gib() {
                        out.push_str(&format!("- VRAM: {vram:.0} GB dedicated\n"));
                    }
                    out.push_str(&format!("- RAM: {:.0} GB total\n", hw.ram_gib()));
                    if get("cpus").is_empty() {
                        out.push_str(&format!("- CPU threads: {}\n", hw.cores));
                    }
                }
                None => out.push_str("- GPU / driver: not in the report\n"),
            }
        } else {
            for line in &hosts {
                out.push_str(&format!("- {line}\n"));
            }
        }

        out.push_str("\n## Error\n```text\n");
        if messages.is_empty() {
            if self.oom.is_none() {
                out.push_str("(no message)\n");
            }
        } else {
            for line in &messages {
                out.push_str(line);
                out.push('\n');
            }
        }
        if let Some(oom) = &self.oom
            && !messages.iter().any(|line| line.contains("Out of Memory"))
        {
            out.push_str(oom);
            out.push('\n');
        }
        out.push_str("```\n");

        if !parts.backtrace.is_empty() {
            out.push_str("\n## Stack (top 10)\n```text\n");
            for line in parts.backtrace.iter().take(10) {
                out.push_str(line);
                out.push('\n');
            }
            out.push_str("```\n");
        }

        if !settings.is_empty() {
            out.push_str("\n## Configuration\n");
            for line in settings.iter().take(30) {
                out.push_str(&format!("- `{line}`\n"));
            }
            if settings.len() > 30 {
                out.push_str(&format!("- … {} more\n", settings.len() - 30));
            }
        }

        let tail = primary_tail(&parts);
        let tail = last_n(&tail, SUMMARY_LOG_LINES);
        out.push_str("\n## Last 150 log lines\n```text\n");
        if tail.is_empty() {
            out.push_str("(no log lines available)\n");
        } else {
            for line in tail {
                out.push_str(line);
                out.push('\n');
            }
        }
        out.push_str("```\n");

        let crashes = last_n(&parts.crash_tail, CRASH_LOG_LINES);
        if !crashes.is_empty() {
            out.push_str("\n## crashes.log (last lines)\n```text\n");
            for line in crashes {
                out.push_str(line);
                out.push('\n');
            }
            out.push_str("```\n");
        }

        out.push_str("\n---\n");
        out.push_str("Generated by Tequesta. Attach the zip if the tracker asks for the full log.\n");
        redact(&out)
    }

    /// The text of an issue: the report without the backtrace's frames, cut to what a URL
    /// takes, with the log's own tail kept whole.
    pub fn body(&self) -> String {
        let parts = parts(&self.report);
        let mut text = String::new();
        for line in &parts.head {
            text.push_str(line);
            text.push('\n');
        }
        let tail = primary_tail(&parts);
        let tail: String = last_n(&tail, 120)
            .join("\n")
            .replace('\r', "")
            .replace(['\u{0000}', '\u{2028}', '\u{2029}'], "");
        text.push_str("\nlog (last lines):\n```\n");
        text.push_str(&tail);
        text.push_str("\n```\n");
        if !parts.crash_tail.is_empty() {
            let crashes: String = last_n(&parts.crash_tail, CRASH_LOG_LINES)
                .join("\n")
                .replace('\r', "")
                .replace(['\u{0000}', '\u{2028}', '\u{2029}'], "");
            text.push_str("\ncrashes.log (last lines):\n```\n");
            text.push_str(&crashes);
            text.push_str("\n```\n");
        }
        if self.status.is_empty() {
            text.push_str("\n(report from `Tequesta ");
            text.push_str(env!("TEQUESTA_VERSION"));
            text.push_str("`)\n");
        }
        truncate(redact(&text), BODY_CHARS)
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
            Err(e) => format!("Could not open the browser: {e}. Use Copy issue instead."),
        };
    }

    /// Writes a zip with the summary, the report, both logs and the settings,
    /// all redacted: what to attach when the browser is not the way to report it.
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
            let text = redact(&text);
            if zip.start_file(name, options).is_ok() {
                let _ = zip.write_all(text.as_bytes());
            }
        };
        add("report.md", self.summary_markdown());
        add("crash.txt", self.report.clone());
        if let Some(log) = &self.log_path
            && let Ok(text) = std::fs::read(log)
        {
            add("run.log", String::from_utf8_lossy(&text).into_owned());
        }
        if let Some(crashes) = &self.crashes_path
            && let Ok(text) = std::fs::read(crashes)
        {
            add("crashes.log", String::from_utf8_lossy(&text).into_owned());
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

/// The sections a report can have. The tails are kept together and last, so a
/// log line that happens to look like a section name cannot split the head.
#[derive(Default)]
struct ReportParts<'a> {
    head: Vec<&'a str>,
    backtrace: Vec<&'a str>,
    log_tail: Vec<&'a str>,
    launcher_tail: Vec<&'a str>,
    crash_tail: Vec<&'a str>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Section {
    Head,
    Backtrace,
    LogTail,
    LauncherTail,
    CrashTail,
}

fn parts(report: &str) -> ReportParts<'_> {
    let mut parts = ReportParts::default();
    let mut section = Section::Head;
    for line in report.lines() {
        let next = match line {
            "backtrace=" => Some(Section::Backtrace),
            "log_tail=" => Some(Section::LogTail),
            "launcher_tail=" => Some(Section::LauncherTail),
            "crash_tail=" => Some(Section::CrashTail),
            _ => None,
        };
        if let Some(next) = next {
            section = next;
            continue;
        }
        match section {
            Section::Head => parts.head.push(line),
            Section::Backtrace => parts.backtrace.push(line),
            Section::LogTail => parts.log_tail.push(line),
            Section::LauncherTail => parts.launcher_tail.push(line),
            Section::CrashTail => parts.crash_tail.push(line),
        }
    }
    parts
}

/// The tail a report should show first: a usable tail with at least 150
/// lines, else the longest usable one. The runtime's log is preferred when
/// both are long enough; the launcher's capture is the fallback when the
/// runtime could not write its own file.
fn primary_tail<'a>(parts: &ReportParts<'a>) -> Vec<&'a str> {
    let usable = |lines: &[&str]| {
        !lines.is_empty()
            && !lines
                .iter()
                .all(|line| line.trim().is_empty() || line.contains("had no log file"))
    };
    let mut longest: &[&str] = &[];
    for candidate in [&parts.log_tail, &parts.launcher_tail, &parts.crash_tail] {
        if !usable(candidate) {
            continue;
        }
        if candidate.len() >= SUMMARY_LOG_LINES {
            return candidate.clone();
        }
        if candidate.len() > longest.len() {
            longest = candidate;
        }
    }
    longest.to_vec()
}

fn last_n<'a>(lines: &[&'a str], n: usize) -> Vec<&'a str> {
    let start = lines.len().saturating_sub(n);
    lines[start..].to_vec()
}

fn append_tail(report: &mut String, name: &str, tail: &str) {
    if tail.trim().is_empty() {
        return;
    }
    if !report.ends_with('\n') {
        report.push('\n');
    }
    report.push_str(name);
    report.push_str("=\n");
    report.push_str(tail);
    if !tail.ends_with('\n') {
        report.push('\n');
    }
}

/// The last `max_lines` lines of a file, read from its end.
fn tail_lines(path: &Path, max_lines: usize) -> String {
    let Ok(mut file) = std::fs::File::open(path) else {
        return String::new();
    };
    let len = file.metadata().map(|m| m.len()).unwrap_or(0);
    let from = len.saturating_sub(TAIL_BYTES);
    if file.seek(SeekFrom::Start(from)).is_err() {
        return String::new();
    }
    let mut bytes = Vec::new();
    let _ = file.take(TAIL_BYTES).read_to_end(&mut bytes);
    let text = String::from_utf8_lossy(&bytes);
    let mut lines: Vec<&str> = text.lines().collect();
    // The first line of a mid-file read is usually partial.
    if from > 0 && !lines.is_empty() {
        lines.remove(0);
    }
    last_n(&lines, max_lines).join("\n")
}

/// The newest `crash-*.txt` in `dir` written at or after `since`.
fn newest_report(dir: &Path, since: Option<SystemTime>) -> Option<PathBuf> {
    let mut best: Option<(SystemTime, PathBuf)> = None;
    for entry in std::fs::read_dir(dir).ok()? {
        let Ok(entry) = entry else { continue };
        let name = entry.file_name();
        let name = name.to_string_lossy();
        if !(name.starts_with("crash-") && name.ends_with(".txt")) {
            continue;
        }
        let Ok(modified) = entry.metadata().and_then(|m| m.modified()) else { continue };
        if since.is_some_and(|started| modified < started) {
            continue;
        }
        if best.as_ref().is_none_or(|(when, _)| modified > *when) {
            best = Some((modified, entry.path()));
        }
    }
    best.map(|(_, path)| path)
}

/// Where the runtime keeps its title-side crash log: beside the run log, or
/// under `VICTORY_DATA_DIR`/`<title id>/crashes.log`.
fn newest_crashes_log(log_dir: &Path, since: Option<SystemTime>) -> Option<PathBuf> {
    let mut best: Option<(SystemTime, PathBuf)> = None;
    {
        let mut consider = |path: PathBuf| {
            let Ok(modified) = std::fs::metadata(&path).and_then(|m| m.modified()) else {
                return;
            };
            if since.is_some_and(|started| modified < started) {
                return;
            }
            if best.as_ref().is_none_or(|(when, _)| modified > *when) {
                best = Some((modified, path));
            }
        };
        consider(log_dir.join("crashes.log"));
        for base in victory_bases(Some(log_dir)) {
            consider(base.join("crashes.log"));
            if let Ok(entries) = std::fs::read_dir(base.join("data")) {
                for entry in entries.flatten() {
                    let path = entry.path();
                    if path.is_dir() {
                        consider(path.join("crashes.log"));
                    }
                }
            }
        }
    }
    best.map(|(_, path)| path)
}

/// The folders `victory` uses below `%LOCALAPPDATA%` or `VICTORY_HOME`.
fn victory_bases(log_dir: Option<&Path>) -> Vec<PathBuf> {
    let mut bases = Vec::new();
    if let Some(dir) = log_dir
        && let Some(parent) = dir.parent()
    {
        bases.push(parent.to_path_buf());
    }
    if let Some(home) = std::env::var_os("VICTORY_HOME").filter(|v| !v.is_empty()) {
        bases.push(PathBuf::from(home));
    }
    if let Some(base) = std::env::var_os("LOCALAPPDATA").filter(|v| !v.is_empty()) {
        bases.push(PathBuf::from(base).join("victory"));
    }
    bases.sort();
    bases.dedup();
    bases
}

/// The settings file the run actually used: the launcher knows its exact
/// path; the usual locations are tried when it does not.
fn find_settings(explicit: Option<&Path>, log_dir: Option<&Path>) -> Option<PathBuf> {
    if let Some(path) = explicit.filter(|path| path.is_file()) {
        return Some(path.to_path_buf());
    }
    let mut candidates = Vec::new();
    if let Some(dir) = log_dir {
        candidates.push(dir.join("victory-settings.txt"));
        if let Some(parent) = dir.parent() {
            candidates.push(parent.join("victory-settings.txt"));
        }
    }
    for base in victory_bases(log_dir) {
        candidates.push(base.join("victory-settings.txt"));
    }
    candidates.into_iter().find(|path| path.is_file())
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

/// A report goes to a public tracker: the user's own profile path and name
/// are no one's business. Applied to the copied summary and every zip entry.
fn redact(text: &str) -> String {
    let home = std::env::var_os("USERPROFILE").map(|v| v.to_string_lossy().into_owned());
    let user = std::env::var_os("USERNAME").map(|v| v.to_string_lossy().into_owned());
    redact_with(text, home.as_deref(), user.as_deref())
}

fn redact_with(text: &str, home: Option<&str>, user: Option<&str>) -> String {
    let mut out = text.to_owned();
    if let Some(home) = home
        && home.len() > 3
    {
        out = out.replace(home, r"C:\Users\<user>");
        out = out.replace(&home.replace('\\', "/"), "C:/Users/<user>");
    }
    if let Some(user) = user
        && user.len() >= 3
    {
        out = out.replace(user, "<user>");
    }
    out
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
    use std::io::Read;

    fn dialog(report: &str) -> CrashDialog {
        CrashDialog {
            code: 0,
            report: report.to_owned(),
            report_path: None,
            log_path: None,
            settings_path: None,
            crashes_path: None,
            oom: None,
            fatal: None,
            hardware: None,
            status: String::new(),
        }
    }

    #[test]
    fn the_headline_is_the_kind_and_the_message() {
        let d = dialog("tequesta=0.1.8-beta.1\nkind=panic\nmessage=called `Option::unwrap()` on a `None` value\n");
        assert_eq!(d.headline(), "panic: called `Option::unwrap()` on a `None` value");
    }

    #[test]
    fn the_fallback_names_the_exit_code_instead_of_blaming_the_card() {
        let d = CrashDialog::find(None, -1_073_741_819, None, None, None);
        let headline = d.headline();
        assert!(headline.starts_with("killed:"), "{headline}");
        assert!(headline.contains("0xC0000005"), "{headline}");
        assert!(headline.contains("access violation"), "{headline}");
        assert!(!headline.contains("card was removed"), "{headline}");
        // Without a report or a module, the code alone does not say whose it was.
        assert!(!headline.contains("title's own code"), "{headline}");
    }

    #[test]
    fn the_faulting_module_comes_from_the_message_or_the_first_frame() {
        assert_eq!(
            faulting_module("message=VIctory: unhandled exception 0xc0000005 at amdxc64.dll+0x861b9f (read 0x8)\n")
                .as_deref(),
            Some("amdxc64.dll")
        );
        assert_eq!(
            faulting_module("kind=crash\nmessage=boom\nbacktrace=\n  #0  nvwgf2umx.dll+0x1234\n").as_deref(),
            Some("nvwgf2umx.dll")
        );
        assert_eq!(faulting_module("kind=panic\nmessage=boom\n"), None);
    }

    #[test]
    fn a_crash_in_a_gpu_driver_is_named_as_the_drivers() {
        let mut d = dialog(
            "kind=crash\nmessage=VIctory: unhandled exception 0xc0000005 at amdxc64.dll+0x861b9f (read 0x8: nothing mapped there)\n",
        );
        d.code = -1_073_741_819;
        let markdown = d.summary_markdown();
        assert!(markdown.contains("amdxc64.dll"), "{markdown}");
        assert!(markdown.contains("the GPU driver"), "{markdown}");
        assert!(!markdown.contains("title's own code"), "{markdown}");
    }

    #[test]
    fn a_crash_in_the_titles_image_is_still_the_titles_code() {
        let mut d = dialog(
            "kind=crash\nmessage=VIctory: unhandled exception 0xc0000005 at victory-image-b99f876b74d4a77f-p2f9ea84c.dll+0x23cf683 (write 0x0: nothing mapped there)\n",
        );
        d.code = -1_073_741_819;
        let markdown = d.summary_markdown();
        assert!(markdown.contains("the title's own code"), "{markdown}");
        assert!(markdown.contains("victory-image-"), "{markdown}");
    }

    #[test]
    fn a_crash_in_the_d3d12_runtime_names_it() {
        let mut d = dialog(
            "kind=crash\nmessage=VIctory: unhandled exception 0xc0000005 at D3D12Core.dll+0xd896c (read 0x8: nothing mapped there)\n",
        );
        d.code = -1_073_741_819;
        let markdown = d.summary_markdown();
        assert!(markdown.contains("the Direct3D 12 runtime"), "{markdown}");
        assert!(markdown.contains("D3D12Core.dll"), "{markdown}");
        assert!(!markdown.contains("title's own code"), "{markdown}");
    }

    #[test]
    fn the_summary_names_the_exit_code() {
        let mut d = dialog("kind=crash\nmessage=boom\n");
        d.code = -2_147_483_645;
        let markdown = d.summary_markdown();
        assert!(
            markdown.contains("`-2147483645` (0x80000003) — a breakpoint"),
            "{markdown}"
        );
    }

    #[test]
    fn an_unknown_exit_code_keeps_the_old_guess() {
        assert_eq!(exit_code_name(1), "killed from outside, or the card was removed or hung");
    }

    #[test]
    fn an_oom_abort_names_the_failed_allocation() {
        let dir = tempfile::tempdir().unwrap();
        let log = dir.path().join("run.log");
        std::fs::write(
            &log,
            "runtime started\nthread 'main' panicked\nmemory allocation of 1636992 bytes failed\n",
        )
        .unwrap();
        let since = SystemTime::now() - std::time::Duration::from_secs(60);
        let d = CrashDialog::find(Some(&log), -1_073_740_791, Some(since), None, None);
        let headline = d.headline();
        assert!(headline.contains("Out of Memory"), "{headline}");
        assert!(headline.contains("1636992"), "{headline}");
        let markdown = d.summary_markdown();
        assert!(markdown.contains("0xC0000409"), "{markdown}");
        assert!(markdown.contains("Out of Memory"), "{markdown}");
        assert!(markdown.contains("1636992"), "{markdown}");
        assert!(markdown.contains("graphics preset"), "{markdown}");
        assert!(markdown.contains("page file"), "{markdown}");
        assert!(!markdown.contains("a fail-fast"), "{markdown}");
    }

    #[test]
    fn an_explicit_error_line_with_exit_code_3_becomes_the_message() {
        // Issue #17: victory_gpu prints `Error: ...` and calls process::exit(3),
        // so no crash report exists and the old dialog only said "killed".
        let dir = tempfile::tempdir().unwrap();
        let log = dir.path().join("tequesta-123.log");
        std::fs::write(
            &log,
            "runtime started\n\
             D3D12 device made\n\
             Error: this PC's Direct3D 12 cannot run the translated shaders: they need Shader Model 6.6 with directly indexed descriptor heaps (highest shader model here 0x6500; such a root signature was refused). Windows 10's built-in Direct3D 12 does not have it, Windows 11 does; a current graphics driver is needed too.\n",
        )
        .unwrap();
        let since = SystemTime::now() - std::time::Duration::from_secs(60);
        let d = CrashDialog::find(Some(&log), 3, Some(since), None, None);

        let headline = d.headline();
        assert!(
            headline.starts_with("killed: this PC's Direct3D 12 cannot run the translated shaders"),
            "{headline}"
        );
        assert!(!headline.contains("killed from outside"), "{headline}");

        let markdown = d.summary_markdown();
        assert!(markdown.contains("cannot run the translated shaders"), "{markdown}");
        assert!(markdown.contains("Agility SDK"), "{markdown}");
        assert!(markdown.contains("graphics driver"), "{markdown}");
        assert!(!markdown.contains("killed from outside"), "{markdown}");
    }

    #[test]
    fn an_explicit_error_line_keeps_its_own_wording() {
        let dir = tempfile::tempdir().unwrap();
        let log = dir.path().join("tequesta-124.log");
        std::fs::write(&log, "working\nError: could not open the game's data files.\n").unwrap();
        let since = SystemTime::now() - std::time::Duration::from_secs(60);
        let d = CrashDialog::find(Some(&log), 3, Some(since), None, None);
        assert_eq!(d.headline(), "killed: could not open the game's data files.");
        assert!(!d.summary_markdown().contains("Agility SDK"));
    }

    #[test]
    fn a_heap_corruption_still_keeps_the_fail_fast_wording() {
        let mut d = dialog("kind=killed\nmessage=boom\n");
        d.code = -1_073_740_791;
        let markdown = d.summary_markdown();
        assert!(markdown.contains("a fail-fast"), "{markdown}");
        assert!(!markdown.contains("Out of Memory"), "{markdown}");
    }

    #[test]
    fn the_summary_uses_detected_hardware_when_the_log_has_no_gpu() {
        let mut d = dialog("kind=error\nmessage=boom\n");
        d.hardware = Some(Hardware {
            ram_bytes: 16 * 1024 * 1024 * 1024,
            vram_bytes: Some(8 * 1024 * 1024 * 1024),
            gpu: Some("NVIDIA GeForce RTX 4060".to_owned()),
            cores: 16,
        });
        let markdown = d.summary_markdown();
        assert!(markdown.contains("NVIDIA GeForce RTX 4060"), "{markdown}");
        assert!(markdown.contains("8 GB dedicated"), "{markdown}");
        assert!(markdown.contains("16 GB total"), "{markdown}");
        assert!(markdown.contains("CPU threads: 16"), "{markdown}");
        assert!(!markdown.contains("not in the report"), "{markdown}");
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

    #[test]
    fn a_report_before_the_run_is_ignored() {
        let dir = tempfile::tempdir().unwrap();
        let old = dir.path().join("crash-20200101-000000.txt");
        std::fs::write(&old, "old\n").unwrap();
        let old_time = SystemTime::now() - std::time::Duration::from_secs(120);
        let file = std::fs::OpenOptions::new().write(true).open(&old).unwrap();
        file.set_times(std::fs::FileTimes::new().set_modified(old_time)).unwrap();

        let new = dir.path().join("crash-20261201-000000.txt");
        std::fs::write(&new, "new\n").unwrap();
        let since = SystemTime::now() - std::time::Duration::from_secs(60);
        assert_eq!(newest_report(dir.path(), Some(since)), Some(new));
    }

    #[test]
    fn the_summary_keeps_the_last_150_log_lines() {
        let mut report = String::from("kind=error\nmessage=boom\nlog_tail=\n");
        for i in 1..=200 {
            report.push_str(&format!("log line {i}\n"));
        }
        let d = dialog(&report);
        let markdown = d.summary_markdown();
        assert!(markdown.contains("log line 51"), "the 150th line from the end is kept");
        assert!(markdown.contains("log line 200"));
        assert!(!markdown.contains("log line 50\n"), "older lines are dropped");
    }

    #[test]
    fn the_summary_falls_back_to_the_launcher_log() {
        let mut report = String::from("kind=killed\nmessage=boom\n");
        append_tail(&mut report, "launcher_tail", "launcher line");
        let markdown = dialog(&report).summary_markdown();
        assert!(markdown.contains("launcher line"));
        assert!(!markdown.contains("(no log lines available)"));
    }

    #[test]
    fn redaction_hides_the_home_and_the_user_name() {
        let text = r"C:\Users\alice\game\save.dat (alice)";
        assert_eq!(
            redact_with(text, Some(r"C:\Users\alice"), Some("alice")),
            r"C:\Users\<user>\game\save.dat (<user>)"
        );
    }

    #[test]
    fn the_zip_carries_both_logs_and_redacts_them() {
        let dir = tempfile::tempdir().unwrap();
        let home = std::env::var("USERPROFILE").unwrap_or_default();
        let log = dir.path().join("launcher.log");
        std::fs::write(&log, format!("launcher line\npath {home}\\game\n")).unwrap();
        let crashes = dir.path().join("crashes.log");
        std::fs::write(&crashes, format!("crash line\npath {home}\\game\n")).unwrap();
        let settings = dir.path().join("victory-settings.txt");
        std::fs::write(&settings, "VICTORY_DLSS=1\n").unwrap();
        let mut d = dialog("kind=error\nmessage=boom\n");
        d.log_path = Some(log);
        d.crashes_path = Some(crashes);
        d.settings_path = Some(settings);
        let zip_path = dir.path().join("report.zip");
        d.save(&zip_path);

        let file = std::fs::File::open(&zip_path).unwrap();
        let mut archive = zip::ZipArchive::new(file).unwrap();
        for name in ["report.md", "crash.txt", "run.log", "crashes.log", "victory-settings.txt"] {
            assert!(archive.by_name(name).is_ok(), "missing {name}");
        }
        let mut run = String::new();
        archive.by_name("run.log").unwrap().read_to_string(&mut run).unwrap();
        let mut crash = String::new();
        archive.by_name("crashes.log").unwrap().read_to_string(&mut crash).unwrap();
        if home.len() > 3 {
            assert!(!run.contains(&home), "the home path is redacted: {run}");
            assert!(!crash.contains(&home), "the crash log is redacted: {crash}");
        }
    }
}
