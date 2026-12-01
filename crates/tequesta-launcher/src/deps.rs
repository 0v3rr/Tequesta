use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::mpsc;

use serde_json::Value;

/// The Streamline release this launcher fetches, the same one
/// `scripts/get-nvidia-sdks.ps1` names. The direct URL avoids the
/// unauthenticated GitHub API (60 requests an hour, blocked on some networks);
/// the API is kept below as a fallback only.
const STREAMLINE_TAG: &str = "v2.14.16";
const STREAMLINE_ZIP: &str = "streamline-sdk-v2.14.16.zip";
const STREAMLINE_URL: &str = concat!(
    "https://github.com/NVIDIA-RTX/Streamline/releases/download/v2.14.16/",
    "streamline-sdk-v2.14.16.zip"
);
const STREAMLINE_API: &str = "https://api.github.com/repos/NVIDIA-RTX/Streamline/releases/latest";
const FIDELITYFX_API: &str =
    "https://api.github.com/repos/GPUOpen-LibrariesAndSDKs/FidelityFX-SDK/releases/latest";

#[derive(Debug, Clone, Default)]
pub struct DepsStatus {
    pub streamline_dir: Option<PathBuf>,
    pub fidelityfx_dir: Option<PathBuf>,
    /// Files DLSS Super Resolution needs that `streamline_dir` lacks. With
    /// any missing, Streamline still loads and says DLSS is supported (it
    /// asks the card, not the folder), but NGX has no DLSS context once the
    /// device is made: the title's upscaler is then made for DLSS and nothing
    /// fills the picture (a black screen for the whole run).
    pub dlss_missing: Vec<&'static str>,
    /// Files DLSS Frame Generation needs that `streamline_dir` lacks. DLSS
    /// upscaling can still run without them; frame generation cannot.
    pub fg_missing: Vec<&'static str>,
}

impl DepsStatus {
    /// Streamline was found and has every file DLSS upscaling needs.
    pub fn dlss_ready(&self) -> bool {
        self.streamline_dir.is_some() && self.dlss_missing.is_empty()
    }

    /// DLSS upscaling is ready and the frame generation files are there too.
    pub fn fg_ready(&self) -> bool {
        self.dlss_ready() && self.fg_missing.is_empty()
    }
}

/// The files DLSS Super Resolution needs beside `sl.interposer.dll`.
pub const DLSS_FILES: [&str; 4] = ["sl.interposer.dll", "sl.common.dll", "sl.dlss.dll", "nvngx_dlss.dll"];

/// The files DLSS Frame Generation needs on top of [`DLSS_FILES`].
pub const FG_FILES: [&str; 4] = ["sl.dlss_g.dll", "nvngx_dlssg.dll", "sl.reflex.dll", "sl.pcl.dll"];

/// Which of `files` are not in `dir` (names compared without case).
fn missing_files(dir: &Path, files: &[&'static str]) -> Vec<&'static str> {
    let present: Vec<String> = std::fs::read_dir(dir)
        .map(|rd| {
            rd.flatten()
                .filter(|e| e.path().is_file())
                .map(|e| e.file_name().to_string_lossy().to_ascii_lowercase())
                .collect()
        })
        .unwrap_or_default();
    files.iter().copied().filter(|f| !present.iter().any(|p| p == f)).collect()
}

/// Which of [`DLSS_FILES`] are not in `dir`.
pub fn missing_dlss_files(dir: &Path) -> Vec<&'static str> {
    missing_files(dir, &DLSS_FILES)
}

/// Which of [`FG_FILES`] are not in `dir`.
pub fn missing_fg_files(dir: &Path) -> Vec<&'static str> {
    missing_files(dir, &FG_FILES)
}

pub enum DownloadEvent {
    Status(String),
    Progress {
        label: String,
        downloaded: u64,
        total: Option<u64>,
    },
    Finished(Result<String, String>),
}

fn contains_streamline_or_dlss(dir: &Path) -> bool {
    if !dir.is_dir() {
        return false;
    }
    if dir.join("sl.interposer.dll").is_file() {
        return true;
    }
    if let Ok(rd) = std::fs::read_dir(dir) {
        for entry in rd.flatten() {
            let p = entry.path();
            if p.is_file() {
                let name = entry.file_name().to_string_lossy().to_lowercase();
                if name.starts_with("sl.") && name.ends_with(".dll")
                    || name.starts_with("nvngx_dlss") && name.ends_with(".dll")
                {
                    return true;
                }
            }
        }
    }
    false
}

fn find_streamline_dir(roots: &[PathBuf], max_depth: usize) -> Option<PathBuf> {
    fn walk(dir: &Path, depth: usize) -> Option<PathBuf> {
        if contains_streamline_or_dlss(dir) {
            return Some(dir.to_path_buf());
        }
        if depth == 0 {
            return None;
        }
        let Ok(rd) = std::fs::read_dir(dir) else {
            return None;
        };
        for entry in rd.flatten() {
            let p = entry.path();
            if p.is_dir() {
                if let Some(found) = walk(&p, depth - 1) {
                    return Some(found);
                }
            }
        }
        None
    }

    for root in roots {
        if let Some(found) = walk(root, max_depth) {
            return Some(found);
        }
    }
    None
}

pub fn persistent_streamline_dir(exe_dir: &Path) -> PathBuf {
    if let Ok(local_app_data) = std::env::var("LOCALAPPDATA") {
        let p = PathBuf::from(local_app_data).join("Tequesta").join("deps").join("streamline");
        let _ = std::fs::create_dir_all(&p);
        return p;
    }
    let p = exe_dir.join("deps").join("streamline");
    let _ = std::fs::create_dir_all(&p);
    p
}

/// Where `victory get-dlss` puts NVIDIA's files: `%LOCALAPPDATA%\victory`
/// (or `VICTORY_HOME`). The launcher keeps its own copy under `Tequesta`, so
/// this folder is looked at too: a fetch made by the CLI is found as is.
fn victory_nvidia_dir() -> Option<PathBuf> {
    let base = std::env::var_os("VICTORY_HOME")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("LOCALAPPDATA").map(|b| PathBuf::from(b).join("victory")))?;
    Some(base.join("nvidia-sdk").join("Streamline").join("bin").join("x64"))
}

pub fn detect_deps(exe_dir: &Path, repo_dir: Option<&Path>) -> DepsStatus {
    let mut sl_candidates = Vec::new();
    if let Some(env_dir) = std::env::var_os("VICTORY_STREAMLINE_DIR").filter(|v| !v.is_empty()) {
        sl_candidates.push(PathBuf::from(env_dir));
    }
    sl_candidates.push(persistent_streamline_dir(exe_dir));
    if let Some(victory) = victory_nvidia_dir() {
        sl_candidates.push(victory);
    }
    sl_candidates.push(exe_dir.join("deps").join("streamline"));
    sl_candidates.push(exe_dir.join("deps"));
    if let Some(repo) = repo_dir {
        sl_candidates.push(repo.join("nvidia-sdk").join("Streamline").join("bin").join("x64"));
    if let Ok(exe) = std::env::current_exe() {
        if let Some(exe_dir) = exe.parent() {
            sl_candidates.push(exe_dir.join("nvidia-sdk").join("Streamline").join("bin").join("x64"));
            sl_candidates.push(exe_dir.join("deps").join("streamline"));
        }
    }
    }

    let mut fx_candidates = Vec::new();
    if let Some(env_dir) = std::env::var_os("VICTORY_FIDELITYFX_DIR").filter(|v| !v.is_empty()) {
        fx_candidates.push(PathBuf::from(env_dir));
    }
    fx_candidates.push(exe_dir.join("deps").join("fidelityfx"));
    fx_candidates.push(exe_dir.join("deps"));
    if let Some(repo) = repo_dir {
        fx_candidates.push(repo.join("amd-sdk").join("FidelityFX").join("bin"));
    }

    let mut extra_roots = sl_candidates.clone();
    extra_roots.push(exe_dir.join("deps"));
    extra_roots.push(exe_dir.to_path_buf());
    if let Some(repo) = repo_dir {
        extra_roots.push(repo.join("deps"));
        extra_roots.push(repo.join("nvidia-sdk"));
    if let Ok(exe) = std::env::current_exe() {
        if let Some(exe_dir) = exe.parent() {
            extra_roots.push(exe_dir.join("nvidia-sdk"));
            extra_roots.push(exe_dir.join("deps").join("streamline"));
        }
    }
    }
    // A folder with every DLSS file wins over an earlier one that only has
    // some (Download DLSS writes beside the launcher, while an incomplete
    // %LOCALAPPDATA% copy is looked at first).
    let streamline_dir = sl_candidates
        .iter()
        .find(|cand| contains_streamline_or_dlss(cand) && missing_dlss_files(cand).is_empty())
        .or_else(|| sl_candidates.iter().find(|cand| contains_streamline_or_dlss(cand)))
        .cloned()
        .or_else(|| find_streamline_dir(&extra_roots, 3));
    let fidelityfx_dir = fx_candidates
        .into_iter()
        .find(|d| d.join("amd_fidelityfx_framegeneration_dx12.dll").is_file());

    let dlss_missing = streamline_dir.as_deref().map(missing_dlss_files).unwrap_or_default();
    let fg_missing = streamline_dir.as_deref().map(missing_fg_files).unwrap_or_default();
    DepsStatus {
        streamline_dir,
        fidelityfx_dir,
        dlss_missing,
        fg_missing,
    }
}

pub fn spawn_download_streamline(exe_dir: PathBuf, tx: mpsc::Sender<DownloadEvent>) {
    std::thread::spawn(move || {
        let res = download_streamline_inner(&exe_dir, &tx);
        let _ = tx.send(DownloadEvent::Finished(res));
    });
}

pub fn spawn_download_fidelityfx(exe_dir: PathBuf, tx: mpsc::Sender<DownloadEvent>) {
    std::thread::spawn(move || {
        let res = download_fidelityfx_inner(&exe_dir, &tx);
        let _ = tx.send(DownloadEvent::Finished(res));
    });
}

fn download_streamline_inner(
    exe_dir: &Path,
    tx: &mpsc::Sender<DownloadEvent>,
) -> Result<String, String> {
    let _ = tx.send(DownloadEvent::Status(format!(
        "Downloading NVIDIA Streamline {STREAMLINE_TAG}..."
    )));

    let tmp_zip = std::env::temp_dir().join("tequesta-streamline-dl.zip");
    let direct = (STREAMLINE_URL.to_owned(), STREAMLINE_ZIP.to_owned(), None);
    if let Err(first) = download_to_file(&direct.0, &direct.1, direct.2, &tmp_zip, tx) {
        // The fixed release is the normal path (no unauthenticated API). If it
        // cannot be fetched, fall back to GitHub's latest release asset.
        let _ = tx.send(DownloadEvent::Status(format!(
            "Direct download failed ({first}); asking GitHub for the latest release..."
        )));
        let release = fetch_json(STREAMLINE_API)?;
        let (url, name, size) = pick_zip_asset(&release, Some("streamline"))
            .ok_or_else(|| "No Streamline .zip asset found in latest release.".to_owned())?;
        download_to_file(&url, &name, size, &tmp_zip, tx)?;
    }

    let _ = tx.send(DownloadEvent::Status("Extracting Streamline DLLs...".to_owned()));
    // The persistent %LOCALAPPDATA%\Tequesta\deps\streamline: writable even
    // when the launcher sits in a read-only folder, checked first by
    // `detect_deps`, and kept across updates.
    let dest = persistent_streamline_dir(exe_dir);
    std::fs::create_dir_all(&dest).map_err(|e| format!("Failed to create {}: {e}", dest.display()))?;

    let count = extract_dlls(&tmp_zip, &dest, |entry_lower| {
        if !entry_lower.ends_with(".dll") {
            return false;
        }
        let is_x64 = entry_lower.contains("bin/x64/") || !entry_lower.contains('/');
        let is_debug = entry_lower.contains("/debug/")
            || entry_lower.contains("/development/")
            || entry_lower.contains("/relwithdebinfo/");
        is_x64 && !is_debug
    })?;
    let _ = std::fs::remove_file(&tmp_zip);

    // Every file DLSS needs, not only the interposer: without nvngx_dlss.dll
    // Streamline loads and says DLSS is supported, but NGX has no DLSS
    // context and the title's upscaler then shows a black screen.
    let missing = missing_dlss_files(&dest);
    if !missing.is_empty() {
        return Err(format!(
            "Extracted {count} DLL(s), but {} not found in archive.",
            missing.join(", ")
        ));
    }
    let fg_missing = missing_fg_files(&dest);
    if !fg_missing.is_empty() {
        return Ok(format!(
            "NVIDIA Streamline ready for DLSS ({count} DLLs in the persistent deps folder), but DLSS Frame Generation is missing {}.",
            fg_missing.join(", ")
        ));
    }
    Ok(format!(
        "NVIDIA Streamline ready ({count} DLLs in the persistent deps folder)."
    ))
}

fn download_fidelityfx_inner(
    exe_dir: &Path,
    tx: &mpsc::Sender<DownloadEvent>,
) -> Result<String, String> {
    let _ = tx.send(DownloadEvent::Status(
        "Querying AMD FidelityFX SDK latest release...".to_owned(),
    ));
    let release = fetch_json(FIDELITYFX_API)?;
    let (url, name, size) = pick_zip_asset(&release, None).or_else(|| {
        release
            .get("zipball_url")
            .and_then(|v| v.as_str())
            .map(|u| (u.to_owned(), "FidelityFX-SDK.zip".to_owned(), None))
    }).ok_or_else(|| "No FidelityFX .zip asset found in latest release.".to_owned())?;

    let tmp_zip = std::env::temp_dir().join("tequesta-fidelityfx-dl.zip");
    download_to_file(&url, &name, size, &tmp_zip, tx)?;

    let _ = tx.send(DownloadEvent::Status("Extracting FidelityFX DLLs...".to_owned()));
    let dest = exe_dir.join("deps").join("fidelityfx");
    std::fs::create_dir_all(&dest).map_err(|e| format!("Failed to create {}: {e}", dest.display()))?;

    let count = extract_dlls(&tmp_zip, &dest, |entry_lower| {
        if !entry_lower.ends_with(".dll") {
            return false;
        }
        let file_name = entry_lower.rsplit('/').next().unwrap_or(entry_lower);
        let is_fx = file_name.starts_with("amd_fidelityfx");
        let not_x86 = !entry_lower.contains("/x86/") && !entry_lower.contains("/win32/");
        is_fx && not_x86
    })?;
    let _ = std::fs::remove_file(&tmp_zip);

    if !dest.join("amd_fidelityfx_framegeneration_dx12.dll").is_file() {
        return Err(format!(
            "Extracted {count} DLL(s), but amd_fidelityfx_framegeneration_dx12.dll was not found."
        ));
    }
    Ok(format!("AMD FSR 3 ready ({count} DLLs in deps/fidelityfx)."))
}

fn fetch_json(url: &str) -> Result<Value, String> {
    let resp = ureq::get(url)
        .set("User-Agent", "Tequesta-Launcher")
        .set("Accept", "application/vnd.github+json")
        .call()
        .map_err(|e| format!("HTTP request failed: {e}"))?;
    resp.into_json::<Value>()
        .map_err(|e| format!("Failed to parse JSON: {e}"))
}

/// The Streamline release also ships an aarch64 and an arm64ec build; this
/// launcher runs x64 only, and those archives have no `bin/x64/` to extract.
fn is_arm_asset(lower: &str) -> bool {
    lower.contains("aarch64") || lower.contains("arm64ec") || lower.contains("arm64")
}

fn pick_zip_asset(release: &Value, prefer_substr: Option<&str>) -> Option<(String, String, Option<u64>)> {
    let assets = release.get("assets")?.as_array()?;
    let mut fallback: Option<(String, String, Option<u64>)> = None;
    for asset in assets {
        let name = asset.get("name")?.as_str()?;
        let lower = name.to_ascii_lowercase();
        if !lower.ends_with(".zip") || is_arm_asset(&lower) {
            continue;
        }
        let url = asset.get("browser_download_url")?.as_str()?.to_owned();
        let size = asset.get("size").and_then(|s| s.as_u64());
        if let Some(pref) = prefer_substr {
            if lower.contains(pref) {
                return Some((url, name.to_owned(), size));
            }
        }
        if fallback.is_none() {
            fallback = Some((url, name.to_owned(), size));
        }
    }
    fallback
}

pub fn download_to_file(
    url: &str,
    label: &str,
    known_size: Option<u64>,
    dest: &Path,
    tx: &mpsc::Sender<DownloadEvent>,
) -> Result<(), String> {
    let resp = ureq::get(url)
        .set("User-Agent", "Tequesta-Launcher")
        .call()
        .map_err(|e| format!("Download failed: {e}"))?;

    let total = known_size.or_else(|| {
        resp.header("Content-Length")
            .and_then(|s| s.parse::<u64>().ok())
    });

    let mut reader = resp.into_reader();
    let mut file =
        std::fs::File::create(dest).map_err(|e| format!("Cannot create {}: {e}", dest.display()))?;
    let mut buf = [0u8; 65536];
    let mut downloaded = 0u64;

    loop {
        let n = reader
            .read(&mut buf)
            .map_err(|e| format!("Read error during download: {e}"))?;
        if n == 0 {
            break;
        }
        file.write_all(&buf[..n])
            .map_err(|e| format!("Write error: {e}"))?;
        downloaded += n as u64;
        let _ = tx.send(DownloadEvent::Progress {
            label: label.to_owned(),
            downloaded,
            total,
        });
    }
    file.flush().map_err(|e| format!("Flush error: {e}"))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(name: &str, files: &[&str]) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("tequesta-deps-test-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        for f in files {
            std::fs::write(dir.join(f), b"").unwrap();
        }
        dir
    }

    #[test]
    fn a_streamline_folder_without_the_dlss_model_is_incomplete() {
        // The set that showed a black screen: Streamline and frame generation, no nvngx_dlss.dll.
        let dir = folder("no-model", &["sl.interposer.dll", "sl.common.dll", "sl.dlss.dll", "sl.dlss_g.dll", "nvngx_dlssg.dll"]);
        assert_eq!(missing_dlss_files(&dir), vec!["nvngx_dlss.dll"]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_complete_folder_misses_nothing_whatever_the_case() {
        let dir = folder("complete", &["SL.INTERPOSER.DLL", "sl.common.dll", "sl.dlss.dll", "nvngx_dlss.dll"]);
        assert!(missing_dlss_files(&dir).is_empty());
        let status = DepsStatus { streamline_dir: Some(dir.clone()), fidelityfx_dir: None, dlss_missing: Vec::new(), fg_missing: missing_fg_files(&dir) };
        assert!(status.dlss_ready());
        assert!(!status.fg_ready());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_arm_builds_are_never_chosen() {
        // GitHub lists aarch64, then arm64ec, then the x64 archive that has bin/x64.
        let release: serde_json::Value = serde_json::from_str(
            r#"{"assets":[
                {"name":"streamline-sdk-v2.14.16-aarch64.zip","browser_download_url":"https://example.invalid/aarch64.zip","size":1},
                {"name":"streamline-sdk-v2.14.16-arm64ec.zip","browser_download_url":"https://example.invalid/arm64ec.zip","size":2},
                {"name":"streamline-sdk-v2.14.16.zip","browser_download_url":"https://example.invalid/x64.zip","size":3}
            ]}"#,
        )
        .unwrap();
        let (url, name, _) = pick_zip_asset(&release, Some("streamline")).unwrap();
        assert_eq!(name, "streamline-sdk-v2.14.16.zip");
        assert_eq!(url, "https://example.invalid/x64.zip");
    }

    #[test]
    fn framegen_needs_its_own_files_on_top_of_dlss() {
        // DLSS upscaling alone: ready, but frame generation is not.
        let dir = folder(
            "dlss-only",
            &["sl.interposer.dll", "sl.common.dll", "sl.dlss.dll", "nvngx_dlss.dll"],
        );
        assert_eq!(missing_fg_files(&dir), FG_FILES.to_vec());
        let status = DepsStatus {
            streamline_dir: Some(dir.clone()),
            fidelityfx_dir: None,
            dlss_missing: missing_dlss_files(&dir),
            fg_missing: missing_fg_files(&dir),
        };
        assert!(status.dlss_ready());
        assert!(!status.fg_ready());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_folder_with_every_file_is_ready_for_dlss_and_framegen() {
        let dir = folder(
            "full",
            &[
                "sl.interposer.dll",
                "sl.common.dll",
                "sl.dlss.dll",
                "nvngx_dlss.dll",
                "sl.dlss_g.dll",
                "nvngx_dlssg.dll",
                "sl.reflex.dll",
                "sl.pcl.dll",
            ],
        );
        let status = DepsStatus {
            streamline_dir: Some(dir.clone()),
            fidelityfx_dir: None,
            dlss_missing: missing_dlss_files(&dir),
            fg_missing: missing_fg_files(&dir),
        };
        assert!(status.dlss_ready());
        assert!(status.fg_ready());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn downloads_go_to_the_persistent_localappdata_folder() {
        // The folder `detect_deps` checks first: writable when the launcher
        // itself sits in a read-only folder, and kept across updates.
        let exe_dir = std::env::temp_dir().join(format!("tequesta-deps-exe-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&exe_dir);
        let dir = persistent_streamline_dir(&exe_dir);
        assert!(dir.is_dir());
        if std::env::var_os("LOCALAPPDATA").is_some() {
            assert!(
                dir.ends_with(Path::new("Tequesta").join("deps").join("streamline")),
                "{}",
                dir.display()
            );
        }
        let _ = std::fs::remove_dir_all(&exe_dir);
    }
}

fn extract_dlls(
    zip_path: &Path,
    dest_dir: &Path,
    predicate: impl Fn(&str) -> bool,
) -> Result<usize, String> {
    let file = std::fs::File::open(zip_path).map_err(|e| format!("Open zip failed: {e}"))?;
    let mut archive =
        zip::ZipArchive::new(file).map_err(|e| format!("Invalid zip archive: {e}"))?;
    let mut count = 0usize;

    for i in 0..archive.len() {
        let mut entry = archive
            .by_index(i)
            .map_err(|e| format!("Zip entry error: {e}"))?;
        if entry.is_dir() {
            continue;
        }
        let normalized = entry.name().replace('\\', "/");
        let lower = normalized.to_ascii_lowercase();
        if !predicate(&lower) {
            continue;
        }
        let Some(file_name) = Path::new(&normalized).file_name() else {
            continue;
        };
        let out_path = dest_dir.join(file_name);
        let mut out_file = std::fs::File::create(&out_path)
            .map_err(|e| format!("Failed to create {}: {e}", out_path.display()))?;
        std::io::copy(&mut entry, &mut out_file)
            .map_err(|e| format!("Failed to extract {}: {e}", out_path.display()))?;
        count += 1;
    }
    Ok(count)
}

