use std::io::{BufRead, BufReader};
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc;

use serde_json::Value;

use crate::config::ReleaseChannel;
use crate::deps::{DownloadEvent, download_to_file};
use crate::launch::kill_ghost_runtimes;

const CREATE_NO_WINDOW: u32 = 0x0800_0000;
const DEFAULT_GITHUB_REPO: &str = "0v3rr/Tequesta";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReleaseRelation {
    /// The running build's tag.
    Same,
    /// A higher version number.
    Newer,
    /// A lower version number: installing it is a downgrade.
    Older,
    /// The same four numbers under another tag: a channel switch (stable <-> pre-release) or a
    /// re-issued build.
    Different,
}

#[derive(Debug, Clone)]
pub struct ReleaseInfo {
    pub tag: String,
    pub download_url: String,
    pub asset_name: String,
    pub asset_size: Option<u64>,
    pub channel: ReleaseChannel,
    /// The tag the running launcher was built from.
    pub installed_tag: String,
    pub relation: ReleaseRelation,
}

impl ReleaseInfo {
    /// True when the fetched release is not the running build: an update, a downgrade or a
    /// channel switch.
    pub fn actionable(&self) -> bool {
        self.relation != ReleaseRelation::Same
    }

    pub fn is_downgrade(&self) -> bool {
        self.relation == ReleaseRelation::Older
    }
}

pub enum UpdateEvent {
    Checked(Result<ReleaseInfo, String>),
    Progress { label: String, downloaded: u64, total: Option<u64> },
    Log(String),
    Finished(Result<String, String>),
}

/// Detects a Git/Cargo repo root from explicit config, current dir, or exe ancestors.
pub fn detect_repo_dir(configured: &str, exe_dir: &Path) -> Option<PathBuf> {
    let is_repo = |p: &Path| p.join("Cargo.toml").is_file() && p.join(".git").exists();
    if !configured.trim().is_empty() {
        let p = PathBuf::from(configured.trim());
        if is_repo(&p) {
            return Some(p);
        }
    }
    if let Ok(cwd) = std::env::current_dir() {
        if is_repo(&cwd) {
            return Some(cwd);
        }
    }
    for anc in exe_dir.ancestors().take(5) {
        if is_repo(anc) {
            return Some(anc.to_path_buf());
        }
    }
    None
}

/// Resolves `owner/repo` from `TEQUESTA_GITHUB_REPO`, `git remote get-url origin`, or default.
pub fn resolve_github_repo(repo_dir: Option<&Path>) -> String {
    if let Ok(v) = std::env::var("TEQUESTA_GITHUB_REPO") {
        if !v.trim().is_empty() {
            return v.trim().to_owned();
        }
    }
    if let Some(dir) = repo_dir {
        if let Ok(out) = Command::new("git")
            .args(["remote", "get-url", "origin"])
            .current_dir(dir)
            .creation_flags(CREATE_NO_WINDOW)
            .output()
        {
            if out.status.success() {
                let raw = String::from_utf8_lossy(&out.stdout).trim().to_owned();
                if let Some(slug) = parse_github_slug(&raw) {
                    return slug;
                }
            }
        }
    }
    DEFAULT_GITHUB_REPO.to_owned()
}

fn parse_github_slug(url: &str) -> Option<String> {
    let trimmed = url.trim().trim_end_matches(".git");
    if let Some(rest) = trimmed.strip_prefix("https://github.com/") {
        return Some(rest.to_owned());
    }
    if let Some(rest) = trimmed.strip_prefix("git@github.com:") {
        return Some(rest.to_owned());
    }
    None
}

/// A version as four numbers: `0.1.4.2` is (0, 1, 4, 2), `0.2` is (0, 2, 0, 0).
///
/// Four, not three: the releases since 0.1.4.1 carry a fourth number, and with three
/// `0.1.4.1` and `0.1.4.2` both parsed to (0, 1, 4) - the launcher saw every release as the
/// one it was running and offered no update (fixed 2026-11-29).
fn parse_ver(s: &str) -> [u32; 4] {
    let clean = s.trim().trim_start_matches(['v', 'V']);
    // `-pre` and the `-dev.<date>.<sha>` build metadata are not version components:
    // `0.1.7-dev.20261201.abc` is 0.1.7, not 0.1.7.20261201.
    let clean = clean.split(['-', '+']).next().unwrap_or(clean);
    let mut out = [0u32; 4];
    for (i, part) in clean.split('.').take(4).enumerate() {
        out[i] = part
            .chars()
            .take_while(|c| c.is_ascii_digit())
            .collect::<String>()
            .parse::<u32>()
            .unwrap_or(0);
    }
    out
}

pub fn spawn_check_release(
    repo_slug: String,
    channel: ReleaseChannel,
    tx: mpsc::Sender<UpdateEvent>,
) {
    std::thread::spawn(move || {
        let res = check_release_inner(&repo_slug, channel);
        let _ = tx.send(UpdateEvent::Checked(res));
    });
}

fn check_release_inner(repo_slug: &str, channel: ReleaseChannel) -> Result<ReleaseInfo, String> {
    let path = match channel {
        ReleaseChannel::Stable => "releases/latest",
        ReleaseChannel::PreRelease => "releases?per_page=10",
    };
    let api = format!("https://api.github.com/repos/{repo_slug}/{path}");
    let val = github_json(&api, repo_slug)?;

    match channel {
        ReleaseChannel::Stable => release_from_json(&val, channel),
        ReleaseChannel::PreRelease => release_from_json(first_installable_release(&val)?, channel),
    }
}

/// GitHub lists releases newest first, drafts included: the first published one that carries a
/// `.zip` is the newest build the pre-release channel can install.
fn first_installable_release(releases: &Value) -> Result<&Value, String> {
    let list = releases
        .as_array()
        .ok_or_else(|| "GitHub returned no release list.".to_owned())?;
    list.iter()
        .filter(|r| !r.get("draft").and_then(Value::as_bool).unwrap_or(false))
        .find(|r| zip_asset(r).is_some())
        .ok_or_else(|| "No published release with a .zip asset.".to_owned())
}

fn github_json(api: &str, repo_slug: &str) -> Result<Value, String> {
    let resp = ureq::get(api)
        .set("User-Agent", "Tequesta-Launcher")
        .set("Accept", "application/vnd.github+json")
        .call()
        .map_err(|e| format!("GitHub API error ({repo_slug}): {e}"))?;
    resp.into_json()
        .map_err(|e| format!("Invalid GitHub JSON: {e}"))
}

/// Picks the `.zip` asset to install (`win64` preferred), if the release carries one.
fn zip_asset(val: &Value) -> Option<(String, String, Option<u64>)> {
    let assets = val.get("assets")?.as_array()?;
    let mut chosen: Option<(String, String, Option<u64>)> = None;
    for a in assets {
        let Some(name) = a.get("name").and_then(|v| v.as_str()) else {
            continue;
        };
        if !name.to_ascii_lowercase().ends_with(".zip") {
            continue;
        }
        let Some(url) = a.get("browser_download_url").and_then(|v| v.as_str()) else {
            continue;
        };
        let size = a.get("size").and_then(|v| v.as_u64());
        chosen = Some((url.to_owned(), name.to_owned(), size));
        if name.to_ascii_lowercase().contains("win64") {
            break;
        }
    }
    chosen
}

fn release_from_json(val: &Value, channel: ReleaseChannel) -> Result<ReleaseInfo, String> {
    let tag = val
        .get("tag_name")
        .and_then(|v| v.as_str())
        .ok_or_else(|| "No tag_name in release.".to_owned())?
        .to_owned();
    let (download_url, asset_name, asset_size) =
        zip_asset(val).ok_or_else(|| "No .zip release asset found.".to_owned())?;
    let installed_tag = env!("TEQUESTA_VERSION").to_owned();
    let relation = classify_tags(&installed_tag, &tag);

    Ok(ReleaseInfo {
        tag,
        download_url,
        asset_name,
        asset_size,
        channel,
        installed_tag,
        relation,
    })
}

/// `v0.1.7-pre` and `0.1.7` read as the same four numbers, so a plain `>` cannot tell a
/// channel switch from a re-run. Compare the tags themselves first, then order by version.
fn classify_tags(installed: &str, remote: &str) -> ReleaseRelation {
    if normalize_tag(installed) == normalize_tag(remote) {
        return ReleaseRelation::Same;
    }
    let installed = parse_ver(installed);
    let remote = parse_ver(remote);
    if remote > installed {
        ReleaseRelation::Newer
    } else if remote < installed {
        ReleaseRelation::Older
    } else {
        ReleaseRelation::Different
    }
}

fn normalize_tag(tag: &str) -> String {
    tag.trim()
        .trim_start_matches(['v', 'V'])
        .trim()
        .to_ascii_lowercase()
}

pub fn spawn_apply_binary_update(
    info: ReleaseInfo,
    exe_path: PathBuf,
    tx: mpsc::Sender<UpdateEvent>,
) {
    std::thread::spawn(move || {
        let res = apply_binary_update_inner(&info, &exe_path, &tx);
        let _ = tx.send(UpdateEvent::Finished(res));
    });
}

fn apply_binary_update_inner(
    info: &ReleaseInfo,
    exe_path: &Path,
    tx: &mpsc::Sender<UpdateEvent>,
) -> Result<String, String> {
    let exe_dir = exe_path
        .parent()
        .ok_or_else(|| "Cannot determine launcher directory.".to_owned())?;
    let action = match info.relation {
        ReleaseRelation::Older => "Downgrading to",
        ReleaseRelation::Different => "Switching to",
        _ => "Updating to",
    };
    let _ = tx.send(UpdateEvent::Log(format!(
        "{action} {} ({} channel)...",
        info.tag,
        info.channel.label()
    )));
    let _ = tx.send(UpdateEvent::Log(format!("Downloading {}...", info.asset_name)));

    let tmp_zip = std::env::temp_dir().join("tequesta-release-update.zip");
    let (dl_tx, dl_rx) = mpsc::channel::<DownloadEvent>();
    let url = info.download_url.clone();
    let label = info.asset_name.clone();
    let size = info.asset_size;
    let zip_clone = tmp_zip.clone();

    let handle = std::thread::spawn(move || download_to_file(&url, &label, size, &zip_clone, &dl_tx));
    for ev in dl_rx {
        if let DownloadEvent::Progress { label, downloaded, total } = ev {
            let _ = tx.send(UpdateEvent::Progress { label, downloaded, total });
        }
    }
    handle
        .join()
        .map_err(|_| "Download thread panicked.".to_owned())??;

    kill_ghost_runtimes();
    let _ = tx.send(UpdateEvent::Log("Extracting update...".to_owned()));

    let file = std::fs::File::open(&tmp_zip).map_err(|e| format!("Open zip failed: {e}"))?;
    let mut archive =
        zip::ZipArchive::new(file).map_err(|e| format!("Invalid release zip: {e}"))?;

    let mut replaced_self = false;
    for i in 0..archive.len() {
        let mut entry = archive.by_index(i).map_err(|e| format!("Zip error: {e}"))?;
        if entry.is_dir() {
            continue;
        }
        let norm = entry.name().replace('\\', "/");
        let Some(fname) = Path::new(&norm).file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        let lower = fname.to_ascii_lowercase();
        let target = if lower == "tequesta.exe" {
            let old = exe_dir.join("Tequesta.exe.old");
            let _ = std::fs::remove_file(&old);
            std::fs::rename(exe_path, &old)
                .map_err(|e| format!("Failed to stage Tequesta.exe.old: {e}"))?;
            replaced_self = true;
            exe_dir.join("Tequesta.exe")
        } else if lower == "tequesta-runtime.exe" || lower == "license" {
            exe_dir.join(fname)
        } else {
            continue;
        };

        let mut out = std::fs::File::create(&target)
            .map_err(|e| format!("Failed writing {}: {e}", target.display()))?;
        std::io::copy(&mut entry, &mut out)
            .map_err(|e| format!("Failed extracting {}: {e}", target.display()))?;
        let _ = tx.send(UpdateEvent::Log(format!("Updated {fname}")));
    }
    let _ = std::fs::remove_file(&tmp_zip);

    if replaced_self {
        let new_exe = exe_dir.join("Tequesta.exe");
        let _ = Command::new(&new_exe).current_dir(exe_dir).spawn();
        std::process::exit(0);
    }
    Ok(format!(
        "Installed {} ({} channel) successfully.",
        info.tag,
        info.channel.label()
    ))
}

#[derive(Clone, Copy)]
pub enum DevBuildAction {
    PullAndRebuildRuntime,
    RebuildRuntimeOnly,
    RebuildLauncher,
}

pub fn spawn_dev_action(
    repo_dir: PathBuf,
    action: DevBuildAction,
    tx: mpsc::Sender<UpdateEvent>,
) {
    std::thread::spawn(move || {
        let res = run_dev_action(&repo_dir, action, &tx);
        let _ = tx.send(UpdateEvent::Finished(res));
    });
}

fn run_dev_action(
    repo_dir: &Path,
    action: DevBuildAction,
    tx: &mpsc::Sender<UpdateEvent>,
) -> Result<String, String> {
    let killed = kill_ghost_runtimes();
    if killed > 0 {
        let _ = tx.send(UpdateEvent::Log(format!(
            "Stopped {killed} active runtime process(es)."
        )));
    }

    match action {
        DevBuildAction::PullAndRebuildRuntime => {
            stream_cmd("git", &["pull"], repo_dir, tx)?;
            stream_cmd(
                "cargo",
                &["build", "--release", "--locked", "-p", "victory"],
                repo_dir,
                tx,
            )?;
            Ok("Git pull + runtime release build succeeded.".to_owned())
        }
        DevBuildAction::RebuildRuntimeOnly => {
            stream_cmd(
                "cargo",
                &["build", "--release", "--locked", "-p", "victory"],
                repo_dir,
                tx,
            )?;
            Ok("Runtime release build succeeded.".to_owned())
        }
        DevBuildAction::RebuildLauncher => {
            stream_cmd(
                "cargo",
                &["build", "--release", "-p", "tequesta-launcher"],
                repo_dir,
                tx,
            )?;
            Ok("Launcher release build succeeded.".to_owned())
        }
    }
}

fn stream_cmd(
    program: &str,
    args: &[&str],
    cwd: &Path,
    tx: &mpsc::Sender<UpdateEvent>,
) -> Result<(), String> {
    let _ = tx.send(UpdateEvent::Log(format!("> {program} {}", args.join(" "))));
    let mut child = Command::new(program)
        .args(args)
        .current_dir(cwd)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .creation_flags(CREATE_NO_WINDOW)
        .spawn()
        .map_err(|e| format!("Failed to start {program}: {e}"))?;

    let (line_tx, line_rx) = mpsc::channel::<String>();
    if let Some(stdout) = child.stdout.take() {
        let t = line_tx.clone();
        std::thread::spawn(move || {
            for l in BufReader::new(stdout).lines().map_while(Result::ok) {
                let _ = t.send(l);
            }
        });
    }
    if let Some(stderr) = child.stderr.take() {
        let t = line_tx.clone();
        std::thread::spawn(move || {
            for l in BufReader::new(stderr).lines().map_while(Result::ok) {
                let _ = t.send(l);
            }
        });
    }
    drop(line_tx);

    for line in line_rx {
        let _ = tx.send(UpdateEvent::Log(line));
    }

    let status = child
        .wait()
        .map_err(|e| format!("Failed waiting for {program}: {e}"))?;
    if !status.success() {
        return Err(format!(
            "{program} exited with code {}",
            status.code().unwrap_or(-1)
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::{
        ReleaseRelation, classify_tags, first_installable_release, normalize_tag, parse_ver,
    };

    /// The fourth number counts: 0.1.4.2 is newer than 0.1.4.1 (it was not, while versions
    /// were read as three numbers, and the launcher offered no update from 0.1.4.1 on).
    #[test]
    fn a_fourth_version_number_is_newer() {
        assert!(parse_ver("v0.1.4.2") > parse_ver("0.1.4.1"));
        assert!(parse_ver("0.1.4.1") > parse_ver("0.1.4"));
        // A pre-release reads as its four numbers (`0.1.7-pre` is 0.1.7.0); GitHub's
        // `/releases/latest` is what keeps it from being offered on the stable channel, not
        // the parser.
        assert_eq!(parse_ver("v0.1.7-pre"), [0, 1, 7, 0]);
        assert!(parse_ver("v0.1.7-pre") > parse_ver("0.1.6"));
        assert_eq!(parse_ver("v0.2"), [0, 2, 0, 0]);
        assert_eq!(parse_ver("0.1.4.1-dev.20261129.abc"), [0, 1, 4, 1]);
        // The dev date must not land in the fourth version slot.
        assert_eq!(parse_ver("0.1.7-dev.20261201.abc"), [0, 1, 7, 0]);
        assert_eq!(parse_ver(""), [0, 0, 0, 0]);
    }

    #[test]
    fn tags_compare_ignoring_the_v_prefix_and_case() {
        assert_eq!(normalize_tag(" v0.1.7-PRE "), "0.1.7-pre");
        assert_eq!(normalize_tag("0.1.7"), "0.1.7");
    }

    /// The case the old `is_newer` could not see: `v0.1.7-pre` and `v0.1.7` are numerically
    /// equal, so returning to stable (and re-issued pre-releases) needs the tag comparison.
    #[test]
    fn switching_channels_is_not_a_version_upgrade() {
        assert_eq!(
            classify_tags("0.1.7-pre", "v0.1.7"),
            ReleaseRelation::Different
        );
        assert_eq!(classify_tags("0.1.7", "v0.1.7"), ReleaseRelation::Same);
        assert_eq!(
            classify_tags("0.1.7-pre", "v0.1.7-pre"),
            ReleaseRelation::Same
        );
        assert_eq!(classify_tags("0.1.6", "v0.1.7-pre"), ReleaseRelation::Newer);
        assert_eq!(classify_tags("v0.1.8-pre", "0.1.7"), ReleaseRelation::Older);
        assert_eq!(
            classify_tags("0.1.7-dev.20261201.abc", "v0.1.7"),
            ReleaseRelation::Different
        );
    }

    /// The pre-release channel takes the first published release, drafts and releases without a
    /// `.zip` skipped (GitHub returns the list newest first).
    #[test]
    fn the_first_installable_non_draft_release_wins() {
        let releases = json!([
            {
                "tag_name": "v0.2.0-pre",
                "draft": true,
                "assets": [zip("Tequesta-0.2.0-win64.zip")]
            },
            {
                "tag_name": "v0.1.9-pre",
                "draft": false,
                "assets": [{ "name": "release-notes.txt" }]
            },
            {
                "tag_name": "v0.1.8-pre",
                "draft": false,
                "prerelease": true,
                "assets": [zip("Tequesta-0.1.8-win64.zip")]
            },
            {
                "tag_name": "v0.1.7",
                "draft": false,
                "assets": [zip("Tequesta-0.1.7-win64.zip")]
            }
        ]);

        let selected = first_installable_release(&releases).unwrap();
        assert_eq!(selected["tag_name"], "v0.1.8-pre");

        assert!(first_installable_release(&json!([])).is_err());
    }

    fn zip(name: &str) -> Value {
        json!({
            "name": name,
            "browser_download_url": format!("https://example.invalid/{name}"),
            "size": 12
        })
    }
}