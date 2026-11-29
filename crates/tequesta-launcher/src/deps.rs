use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::mpsc;

use serde_json::Value;

const STREAMLINE_API: &str = "https://api.github.com/repos/NVIDIA-RTX/Streamline/releases/latest";
const FIDELITYFX_API: &str =
    "https://api.github.com/repos/GPUOpen-LibrariesAndSDKs/FidelityFX-SDK/releases/latest";

#[derive(Debug, Clone, Default)]
pub struct DepsStatus {
    pub streamline_dir: Option<PathBuf>,
    pub fidelityfx_dir: Option<PathBuf>,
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

pub fn detect_deps(exe_dir: &Path, repo_dir: Option<&Path>) -> DepsStatus {
    let mut sl_candidates = Vec::new();
    if let Some(env_dir) = std::env::var_os("VICTORY_STREAMLINE_DIR").filter(|v| !v.is_empty()) {
        sl_candidates.push(PathBuf::from(env_dir));
    }
    sl_candidates.push(persistent_streamline_dir(exe_dir));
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
    let streamline_dir = sl_candidates
        .into_iter()
        .find(|cand| contains_streamline_or_dlss(cand))
        .or_else(|| find_streamline_dir(&extra_roots, 3));
    let fidelityfx_dir = fx_candidates
        .into_iter()
        .find(|d| d.join("amd_fidelityfx_framegeneration_dx12.dll").is_file());

    DepsStatus {
        streamline_dir,
        fidelityfx_dir,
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
    let _ = tx.send(DownloadEvent::Status(
        "Querying NVIDIA Streamline latest release...".to_owned(),
    ));
    let release = fetch_json(STREAMLINE_API)?;
    let (url, name, size) = pick_zip_asset(&release, Some("streamline"))
        .ok_or_else(|| "No Streamline .zip asset found in latest release.".to_owned())?;

    let tmp_zip = std::env::temp_dir().join("tequesta-streamline-dl.zip");
    download_to_file(&url, &name, size, &tmp_zip, tx)?;

    let _ = tx.send(DownloadEvent::Status("Extracting Streamline DLLs...".to_owned()));
    let dest = exe_dir.join("deps").join("streamline");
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

    if !dest.join("sl.interposer.dll").is_file() {
        return Err(format!(
            "Extracted {count} DLL(s), but sl.interposer.dll was not found in archive."
        ));
    }
    Ok(format!("NVIDIA Streamline ready ({count} DLLs in deps/streamline)."))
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

fn pick_zip_asset(release: &Value, prefer_substr: Option<&str>) -> Option<(String, String, Option<u64>)> {
    let assets = release.get("assets")?.as_array()?;
    let mut fallback: Option<(String, String, Option<u64>)> = None;
    for asset in assets {
        let name = asset.get("name")?.as_str()?;
        let lower = name.to_ascii_lowercase();
        if !lower.ends_with(".zip") {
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

