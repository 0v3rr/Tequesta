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
