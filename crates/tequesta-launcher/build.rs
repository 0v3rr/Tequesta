use std::path::PathBuf;

fn find_rc() -> Option<PathBuf> {
    if let Ok(path_var) = std::env::var("PATH") {
        for dir in std::env::split_paths(&path_var) {
            let candidate = dir.join("rc.exe");
            if candidate.is_file() {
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

fn main() {
    emit_tequesta_version();
    println!("cargo:rerun-if-changed=../../assets/tequesta.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let mut res = winres::WindowsResource::new();
        res.set_icon("../../assets/tequesta.ico");
        if let Some(bin_dir) = find_rc() {
            res.set_toolkit_path(&bin_dir.to_string_lossy());
        }
        if let Err(err) = res.compile() {
            println!("cargo:warning=winres skipped ({err}); continuing build");
        }
    }
}


fn emit_tequesta_version() {
    println!("cargo:rerun-if-env-changed=TEQUESTA_BUILD_VERSION");
    println!("cargo:rerun-if-changed=../../.git/HEAD");
    if let Ok(v) = std::env::var("TEQUESTA_BUILD_VERSION") {
        let v = v.trim();
        if !v.is_empty() {
            println!("cargo:rustc-env=TEQUESTA_VERSION={v}");
            return;
        }
    }
    let base = std::env::var("CARGO_PKG_VERSION").unwrap_or_else(|_| "0.0.0".into());
    if base.ends_with("-dev") {
        let sha = std::process::Command::new("git")
            .args(["rev-parse", "--short", "HEAD"])
            .output()
            .ok()
            .filter(|o| o.status.success())
            .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "nogit".into());
        let date = std::process::Command::new("powershell")
            .args(["-NoProfile", "-Command", "Get-Date -Format yyyyMMdd"])
            .output()
            .ok()
            .filter(|o| o.status.success())
            .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "00000000".into());
        println!("cargo:rustc-env=TEQUESTA_VERSION={base}.{date}.{sha}");
    } else {
        println!("cargo:rustc-env=TEQUESTA_VERSION={base}");
    }
}
