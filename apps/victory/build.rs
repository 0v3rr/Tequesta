//! victory.exe exports `D3D12SDKVersion` and `D3D12SDKPath` (main.rs): Windows'
//! Direct3D 12 reads them from the process's executable to load Microsoft's
//! newer runtime from `D3D12\` beside it. An executable exports nothing by
//! itself, so the linker is told to.
//!
//! Direct3D 12 reads `D3D12SDKVersion` when `d3d12.dll` is loaded. Imported the
//! usual way, it is loaded before `main` runs, so the version `main` sets from
//! the `D3D12` folder (or Windows' own, without one) came too late and every
//! start asked for 614. Loaded on its first use instead, it reads that version.
//!
//! The same script embeds `assets/tequesta.ico` in the executable's Win32
//! resources, so Explorer, the task manager and shortcuts show Tequesta's icon.
use std::path::{Path, PathBuf};

const ICON: &str = "../../assets/tequesta.ico";

fn main() {
    println!("cargo:rerun-if-changed={ICON}");
    embed_icon();
    if std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc") {
        println!("cargo:rustc-link-arg-bins=/EXPORT:D3D12SDKVersion,DATA");
        println!("cargo:rustc-link-arg-bins=/EXPORT:D3D12SDKPath,DATA");
        println!("cargo:rustc-link-arg-bins=/DELAYLOAD:d3d12.dll");
        println!("cargo:rustc-link-arg-bins=delayimp.lib");
    }
}

/// Embeds the icon with `winres` when it is present. Branding assets are kept
/// out of the source tree (`.gitignore`), so a checkout without them still
/// builds; the resource is simply absent then.
fn embed_icon() {
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") || !Path::new(ICON).is_file() {
        return;
    }
    let mut res = winres::WindowsResource::new();
    res.set_icon(ICON);
    if let Some(bin_dir) = find_rc() {
        res.set_toolkit_path(&bin_dir.to_string_lossy());
    }
    if let Err(err) = res.compile() {
        println!("cargo:warning=winres skipped ({err}); continuing build");
    }
}

/// `winres` runs `rc.exe` from `PATH` unless told otherwise; the Windows SDK's
/// bin directory is not always on it.
fn find_rc() -> Option<PathBuf> {
    if let Ok(path_var) = std::env::var("PATH") {
        for dir in std::env::split_paths(&path_var) {
            if dir.join("rc.exe").is_file() {
                return Some(dir);
            }
        }
    }
    let sdk_roots = [
        r"C:\Program Files (x86)\Windows Kits\10\bin",
        r"C:\Program Files (x86)\Windows Kits\11\bin",
    ];
    for root in sdk_roots {
        let Ok(entries) = std::fs::read_dir(root) else {
            continue;
        };
        let mut versions: Vec<PathBuf> = entries
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.join("x64").join("rc.exe").is_file())
            .collect();
        versions.sort();
        if let Some(latest) = versions.pop() {
            return Some(latest.join("x64"));
        }
    }
    None
}
