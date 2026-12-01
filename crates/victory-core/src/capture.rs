//! A folder of a long run's findings (`VICTORY_CAPTURE_DIR`): the shaders
//! that do not translate, a deduplicated book of the GPU's and the HLE's
//! errors, and where a frame's time goes.
//!
//! Nothing is written when the variable is unset: [`on`] is one load of a
//! `OnceLock`, and a [`StageTimer`] is a guarded `Instant`. With it set, the
//! files are:
//!
//! - `shaders/<hash>.<stage>.bin`: the console container as the title gave it;
//! - `shaders/<hash>.<stage>.dxil`: its DXIL bytecode, when it parses;
//! - `shaders.jsonl`: one line per shader that does not translate, with the
//!   error and the frame it was first used in;
//! - `errors.csv`: the errors counted by kind and key, most frequent first,
//!   rewritten every 30 s and at the end;
//! - `timings.jsonl`: one line per 30 s window with the time each stage of a
//!   frame took.
//!
//! Only the background thread and [`finish`] write files. The rendering
//! thread adds to atomics and, when an error is noted, to a map under a lock;
//! it never waits for the disk, except once at [`start`] (the folder made and
//! the thread started before the title runs).

use std::collections::{HashMap, HashSet};
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

/// How often the counters are written while the title runs.
const FLUSH_EVERY: Duration = Duration::from_secs(30);
/// Errors kept per kind (the map is bounded: a title can fail a thousand ways).
const MAX_ERRORS: usize = 8192;
/// Characters of an error's detail kept.
const MAX_DETAIL: usize = 400;
/// The stages timed in a frame.
const STAGES: usize = 5;

/// The parts of a frame whose time is summed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stage {
    /// A shader's first use: cache hit or translation.
    Translate,
    /// The title's barriers, converted and recorded.
    Barrier,
    /// Preparing copies (title memory, fills, refreshes) and copy-back.
    Copy,
    /// `Host::submit`: waiting for the lock, preparing, sending.
    Submit,
    /// The host's present, Streamline and swap chain included.
    Present,
}

impl Stage {
    const ALL: [Stage; STAGES] = [
        Stage::Translate,
        Stage::Barrier,
        Stage::Copy,
        Stage::Submit,
        Stage::Present,
    ];

    fn index(self) -> usize {
        self as usize
    }

    fn name(self) -> &'static str {
        match self {
            Stage::Translate => "translate",
            Stage::Barrier => "barrier",
            Stage::Copy => "copy",
            Stage::Submit => "submit",
            Stage::Present => "present",
        }
    }
}

static STAGE_NS: [AtomicU64; STAGES] = [const { AtomicU64::new(0) }; STAGES];
static STAGE_CALLS: [AtomicU64; STAGES] = [const { AtomicU64::new(0) }; STAGES];
/// Frames presented since the last line.
static FRAMES: AtomicU64 = AtomicU64::new(0);
/// Errors noted since the last line.
static ERRORS: AtomicU64 = AtomicU64::new(0);
/// Errors refused for want of room since the last line.
static OVERFLOW: AtomicU64 = AtomicU64::new(0);
/// Milliseconds since [`START`] at the last write.
static LAST_FLUSH: AtomicU64 = AtomicU64::new(0);
static START: OnceLock<Instant> = OnceLock::new();

/// One error key's counts. `detail` is the first one's text.
#[derive(Clone)]
struct Entry {
    kind: &'static str,
    key: String,
    count: u64,
    first: u64,
    last: u64,
    detail: String,
}

/// The errors by kind, then by key. `None` until the first one.
static BOOK: Mutex<Option<HashMap<&'static str, HashMap<String, Entry>>>> = Mutex::new(None);

/// The shaders whose container was written already (by hash and stage).
static DUMPED: Mutex<Option<HashSet<String>>> = Mutex::new(None);

/// Whether the capture folder is in use. Cheap after the first call.
pub fn on() -> bool {
    folder().is_some()
}

/// Makes the folder and starts the thread that writes, before the title runs
/// (so that the first barrier or shader does not pay for it).
pub fn start() {
    let _ = folder();
}

/// The folder, made on first use; `None` without `VICTORY_CAPTURE_DIR` or if
/// it lies inside the source tree.
fn folder() -> Option<&'static Path> {
    static FOLDER: OnceLock<Option<PathBuf>> = OnceLock::new();
    FOLDER
        .get_or_init(|| {
            let asked = std::env::var_os("VICTORY_CAPTURE_DIR").filter(|v| !v.is_empty())?;
            let path = PathBuf::from(asked);
            // Rule #1: game-derived data never lands in the source tree.
            if crate::policy::ensure_outside_repo(&path).is_err() {
                return None;
            }
            if std::fs::create_dir_all(&path).is_err() {
                return None;
            }
            let _ = START.set(Instant::now());
            spawn(&path);
            Some(path)
        })
        .as_deref()
}

/// The thread that writes every [`FLUSH_EVERY`], and nowhere else.
fn spawn(dir: &Path) {
    let dir = dir.to_path_buf();
    let _ = std::thread::Builder::new()
        .name("victory-capture".into())
        .spawn(move || {
            loop {
                std::thread::sleep(FLUSH_EVERY);
                flush_to(&dir, false);
            }
        });
}

fn now_ms() -> u64 {
    START.get_or_init(Instant::now).elapsed().as_millis() as u64
}

/// A frame was presented (diagnostics: the average divides by it).
pub fn frame() {
    if on() {
        FRAMES.fetch_add(1, Ordering::Relaxed);
    }
}

/// Adds a stage's time. [`StageTimer`] is preferred (it covers every return).
pub fn stage(stage: Stage, took: Duration) {
    if !on() {
        return;
    }
    add(stage, took);
}

fn add(stage: Stage, took: Duration) {
    STAGE_NS[stage.index()].fetch_add(took.as_nanos() as u64, Ordering::Relaxed);
    STAGE_CALLS[stage.index()].fetch_add(1, Ordering::Relaxed);
}

/// Times a scope: the stage is added when the timer is dropped, on every
/// path. Nothing is measured when the capture folder is not asked for.
pub struct StageTimer {
    stage: Stage,
    began: Option<Instant>,
}

impl StageTimer {
    pub fn new(stage: Stage) -> StageTimer {
        StageTimer {
            stage,
            began: on().then(Instant::now),
        }
    }
}

impl Drop for StageTimer {
    fn drop(&mut self) {
        if let Some(began) = self.began {
            add(self.stage, began.elapsed());
        }
    }
}

/// Notes an error, deduplicated by `kind` and `key`; `false` when it was
/// seen before. `detail` is asked for only for the first one. With the
/// capture off this always returns `true`, so callers log as they did.
pub fn error(kind: &'static str, key: &str, detail: impl FnOnce() -> String) -> bool {
    if !on() {
        return true;
    }
    let frame = FRAMES.load(Ordering::Relaxed);
    let mut book = BOOK.lock().unwrap_or_else(|e| e.into_inner());
    let map = book.get_or_insert_with(HashMap::new);
    let by_kind = map.entry(kind).or_default();
    if let Some(entry) = by_kind.get_mut(key) {
        entry.count += 1;
        entry.last = frame;
        ERRORS.fetch_add(1, Ordering::Relaxed);
        return false;
    }
    if by_kind.len() >= MAX_ERRORS {
        OVERFLOW.fetch_add(1, Ordering::Relaxed);
        return false;
    }
    let detail = shorten(&detail(), MAX_DETAIL);
    by_kind.insert(
        key.to_owned(),
        Entry {
            kind,
            key: key.to_owned(),
            count: 1,
            first: frame,
            last: frame,
            detail,
        },
    );
    ERRORS.fetch_add(1, Ordering::Relaxed);
    true
}

/// Writes a shader that does not translate: its container, its DXIL part
/// when it parses, and a line of `shaders.jsonl`. Once per hash and stage.
pub fn shader_failure(hash: &str, stage: &str, container: &[u8], dxil: Option<&[u8]>, error: &str) {
    if !on() {
        return;
    }
    let key = format!("{hash}:{stage}");
    // The book wants every failure; the files only write one each.
    let _ = self::error("shader", &key, || error.to_owned());
    {
        let mut dumped = DUMPED.lock().unwrap_or_else(|e| e.into_inner());
        if !dumped.get_or_insert_with(HashSet::new).insert(key.clone()) {
            return;
        }
    }
    let Some(dir) = folder() else { return };
    let shaders = dir.join("shaders");
    if std::fs::create_dir_all(&shaders).is_err() {
        return;
    }
    let stem = sanitize(hash, stage);
    let _ = std::fs::write(shaders.join(format!("{stem}.bin")), container);
    if let Some(dxil) = dxil {
        let _ = std::fs::write(shaders.join(format!("{stem}.dxil")), dxil);
    }
    let line = format!(
        "{{\"t_ms\":{},\"frame\":{},\"hash\":\"{}\",\"stage\":\"{}\",\"container_bytes\":{},\"dxil_bytes\":{},\"error\":\"{}\"}}\n",
        now_ms(),
        FRAMES.load(Ordering::Relaxed),
        json(hash),
        json(stage),
        container.len(),
        dxil.map_or(0, |d| d.len()),
        json(error),
    );
    append(&dir.join("shaders.jsonl"), &line);
}

/// Writes what was counted and ends the run's capture; called on the way out.
pub fn finish() {
    if let Some(dir) = folder() {
        flush_to(dir, true);
    }
}

fn flush_to(dir: &Path, force: bool) {
    /// One writer at a time, the thread and the exit.
    static FLUSHING: Mutex<()> = Mutex::new(());
    let every = FLUSH_EVERY.as_millis() as u64;
    let now = now_ms();
    if !force && now.saturating_sub(LAST_FLUSH.load(Ordering::Relaxed)) < every {
        return;
    }
    let _serial = FLUSHING.lock().unwrap_or_else(|e| e.into_inner());
    // Another thread may have written while this one waited for the lock.
    let now = now_ms();
    let last = LAST_FLUSH.load(Ordering::Relaxed);
    if !force && now.saturating_sub(last) < every {
        return;
    }
    LAST_FLUSH.store(now, Ordering::Relaxed);
    write_errors(dir);
    write_timings(dir, now.saturating_sub(last));
}

fn write_errors(dir: &Path) {
    let mut rows: Vec<Entry> = {
        let book = BOOK.lock().unwrap_or_else(|e| e.into_inner());
        book.as_ref()
            .map(|map| {
                map.values()
                    .flat_map(|by_kind| by_kind.values())
                    .cloned()
                    .collect()
            })
            .unwrap_or_default()
    };
    rows.sort_by(|a, b| {
        b.count
            .cmp(&a.count)
            .then_with(|| a.kind.cmp(b.kind))
            .then_with(|| a.key.cmp(&b.key))
    });
    let mut text = String::from("kind,key,count,first_frame,last_frame,detail\n");
    for e in &rows {
        let _ = writeln!(
            text,
            "{},{},{},{},{},{}",
            csv(e.kind),
            csv(&e.key),
            e.count,
            e.first,
            e.last,
            csv(&e.detail)
        );
    }
    let overflow = OVERFLOW.swap(0, Ordering::Relaxed);
    if overflow > 0 {
        let _ = writeln!(
            text,
            "{},{},{},0,0,{}",
            csv("overflow"),
            csv("-"),
            overflow,
            csv("errors past the map's bound")
        );
    }
    let path = dir.join("errors.csv");
    let tmp = dir.join("errors.csv.tmp");
    if std::fs::write(&tmp, text).is_ok() {
        let _ = std::fs::remove_file(&path);
        let _ = std::fs::rename(&tmp, &path);
    }
}

fn write_timings(dir: &Path, window_ms: u64) {
    let frames = FRAMES.swap(0, Ordering::Relaxed);
    let errors = ERRORS.swap(0, Ordering::Relaxed);
    let fps = if window_ms > 0 {
        frames as f64 * 1000.0 / window_ms as f64
    } else {
        0.0
    };
    let mut line = format!(
        "{{\"t_ms\":{},\"window_ms\":{},\"frames\":{},\"fps\":{fps:.3},\"errors\":{errors}",
        now_ms(),
        window_ms,
        frames,
    );
    for stage in Stage::ALL {
        let i = stage.index();
        let ns = STAGE_NS[i].swap(0, Ordering::Relaxed);
        let calls = STAGE_CALLS[i].swap(0, Ordering::Relaxed);
        let per_frame = ns as f64 / 1e6 / frames.max(1) as f64;
        let _ = write!(
            line,
            ",\"{}\":{{\"ms_per_frame\":{per_frame:.3},\"calls\":{calls}}}",
            stage.name()
        );
    }
    line.push_str("}\n");
    append(&dir.join("timings.jsonl"), &line);
}

fn append(path: &Path, line: &str) {
    use std::io::Write as _;
    if let Ok(mut file) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
    {
        let _ = file.write_all(line.as_bytes());
    }
}

/// `hash.stage` as a file name: alphanumerics and `_` only.
fn sanitize(hash: &str, stage: &str) -> String {
    let mut stem = String::with_capacity(hash.len() + stage.len() + 1);
    for c in hash.chars().chain(['.']).chain(stage.chars()) {
        stem.push(if c.is_ascii_alphanumeric() || c == '_' || c == '.' {
            c
        } else {
            '_'
        });
    }
    stem
}

fn shorten(text: &str, most: usize) -> String {
    if text.chars().count() <= most {
        return text.to_owned();
    }
    let mut out: String = text.chars().take(most).collect();
    out.push_str("...");
    out
}

fn csv(text: &str) -> String {
    let text = text.replace('"', "\"\"").replace(['\n', '\r'], " ");
    format!("\"{text}\"")
}

fn json(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if c.is_control() => out.push(' '),
            c => out.push(c),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn csv_quotes_and_flattens() {
        assert_eq!(csv("a,b"), "\"a,b\"");
        assert_eq!(csv("a\"b\nc"), "\"a\"\"b c\"");
    }

    #[test]
    fn json_escapes() {
        assert_eq!(json("a\"b\\c\n"), "a\\\"b\\\\c\\n");
    }

    #[test]
    fn sanitize_keeps_the_hash_and_stage() {
        assert_eq!(sanitize("0123abcd", "pixel"), "0123abcd.pixel");
        assert_eq!(sanitize("a/b", "p s"), "a_b.p_s");
    }

    #[test]
    fn shorten_counts_characters() {
        assert_eq!(shorten("abc", 4), "abc");
        assert_eq!(shorten("abcde", 3), "abc...");
    }
}
