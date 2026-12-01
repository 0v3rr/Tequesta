# Tequesta

**Tequesta** is a Rust-based High-Level Emulation (HLE) compatibility layer, D3D12.X → D3D12 translation runtime, and native Windows launcher built to run the Xbox Series (Scarlett) build of **Grand Theft Auto VI (GTA VI)** natively on Windows 10/11, tuned for **NVIDIA RTX** GPUs (with AMD FSR 3 Frame Generation support).

> Named after the indigenous Tequesta people of southeastern Florida and Biscayne Bay.

> **This repository contains no game files, code, or assets.** You must supply your own legally obtained Xbox Series build (`game_scarlett_master.exe`, v1.0.2.1). Not affiliated with or endorsed by Rockstar Games, Take-Two Interactive, NVIDIA, or AMD. See [docs/asset-policy.md](docs/asset-policy.md).

---

## Repository Branches

| Branch | Status | Description |
| :--- | :--- | :--- |
| **`tequesta-victory`** *(formerly `tequesta-nvidia`)* | **Active (Default)** | Current Tequesta line built on the `VIctory-NVIDIA` / `foxhound` base. Features the native **Tequesta GUI Launcher** (`Tequesta.exe`), Windows installer (`Tequesta-Setup`), in-app GitHub updates (`Updates & Build`) with **Stable / Pre-release** channels, crash reports (**Save report…** / **Copy issue**), custom branding (`America | VIctory-tequesta` + `tequesta.ico`), **Series X (1440p)** profile, **NVIDIA DLSS Super Resolution & Frame Generation (2x–6x)**, and **AMD FSR 3**. |
| **`tequesta-old`** *(formerly `tequesta-main`)* | **Legacy Archive** | Earlier pre-`foxhound` Tequesta codebase featuring `ExactArenaPool`, `VICTORY_PORT_STATIC`, the `760x716` `tequesta_ui.rs` overlay, `125 Hz` `RawMousePump`, and `tequesta_config.toml` (~2–14 FPS on RTX A4500). |

---

## Current Status & Benchmarks (GTA VI)

| Milestone | Status | Verified Notes |
| :--- | :--- | :--- |
| **Launcher & Installer** | Working | Native Windows GUI (`Play`, `Upscaling & FG`, `Graphics`, `Controls & HUD`, `Updates & Build`), Inno Setup installer, in-app GitHub release updates on the **Stable / Pre-release** channel you pick, and crash reports **Save report…** / **Copy issue** |
| **Crash Reporting** | Working | `crash-<stamp>.txt` for panics, runtime errors, and the title's own unhandled exceptions; `crashes.log` capped at 512 KiB; launcher ZIP and copied Markdown redact `%USERPROFILE%` / `%USERNAME%` |
| **Executable Load & Boot** | Working | Native x86-64 PE/XEX mapping with TLS redirection and GDK/Scarlett HLE |
| **Main Menu & UI** | Working | Full 2D/UI, loading screens, and subtitles on both **Series X** and **Series S** profiles |
| **In-Game 3D World** | Working | Boots into Lucia's opening prologue and transitions into playable 3D gameplay |
| **Upscaling & Frame Gen** | Working | NVIDIA **DLSS Super Resolution**, **DLSS Frame Generation (2x–6x)** via Streamline, and **AMD FSR 3 (2x)** |
| **In-Game Frame Rate** | **26–30+ FPS rendered** | Measured in opening rooms on `foxhound` base (Series X, 2560×1440, DLSS Quality on RTX 5070), up to **170+ FPS** with Frame Generation |
| **3D Lighting & Shaders** | Partial | Indirect light and reflection estimates replace hardware ray tracing (`VICTORY_BVH_BUILDER=1` remains experimental); dark-tile water shader workaround enabled by default |
| **Known Issues** | Active | First run of a new build stutters during pipeline compilation; Frame Generation pauses when the game window loses focus; cutscene hitches and heat-haze pass omitted |

* **Early Tequesta Capture (`tequesta-old` milestone — HUD + `F1` Overlay + Movement on RTX A4500):** [Watch on YouTube](https://www.youtube.com/watch?v=m0yCL6uZvAU)

---

## Quick Start (Recommended — Installer)

### How to Install
1. Download **`Tequesta-Setup-<version>.exe`** from the [latest GitHub release](https://github.com/0v3rr/Tequesta/releases/latest) (or from a `vX.Y.Z-beta.N` [pre-release](https://github.com/0v3rr/Tequesta/releases) if you are testing one).
2. Run the installer (default path: `%LOCALAPPDATA%\Programs\Tequesta`; no administrator rights required).
3. Launch **Tequesta** from your Desktop or Start Menu shortcut.
4. In the **`Play`** tab, point Tequesta to your local `game_scarlett_master.exe` dump and launch.

### How to Update
1. Open **Tequesta** and switch to the **`Updates & Build`** tab.
2. Under **Binary Release Updates (GitHub)** (`0v3rr/Tequesta`), pick the **channel**:
   * **`STABLE`** *(default)*: reads GitHub's `/releases/latest`, i.e. full releases only.
   * **`PRE-RELEASE`**: lists the published releases and takes the newest tag with an installable zip (drafts excluded). Pre-releases ship sensitive runtime changes first and can break; the launcher shows a **`PRE-RELEASE`** badge while this channel is active.
   * Switching back to **`STABLE`** is offered as its own action (`Switch to` / `Downgrade to <tag>`), so a tester can return to the full release.
3. Click **`Check Updates`** to download and apply the selected release directly from the launcher (it restarts itself after installing).
4. *(Dev Mode)* Point the launcher to your local Git/Cargo repository to use **`Pull & Rebuild Runtime`**, **`Rebuild Runtime Only`**, or **`Rebuild Launcher`**.

---

## Upscaling & Frame Generation

| GPU | Frame Generation | Notes |
| :--- | :--- | :--- |
| **GeForce RTX 40 / RTX 50** | **DLSS Frame Generation** | 2x on RTX 40; up to 6x on RTX 50 (live-switchable via `F1`) |
| **GeForce RTX 20 / RTX 30** | **AMD FSR 3 (2x)** or **[MFG Unlocker](https://github.com/dashdogy/MFG-Unlocker)** | DLSS Super Resolution works natively; MFG Unlocker is an optional third-party mod (off by default in `F1`) |
| **Other GPUs (no DLSS)** | **AMD FSR 3 (2x)** | Series S profile only |

* **NVIDIA Streamline / DLSS DLLs:** Not bundled in this repository due to NVIDIA's license. Place `sl.interposer.dll`, `nvngx_dlss.dll`, etc. inside `%LOCALAPPDATA%\Programs\Tequesta\deps\streamline\` (or download via `Get-NVIDIA-DLSS.cmd` / `tequesta-runtime.exe get-dlss`). Restart Tequesta and verify DLSS shows **`READY`**.
* **AMD FSR 3 DLLs:** Downloaded on demand (`Get-AMD-FSR.cmd` / `tequesta-runtime.exe get-fsr`) into `deps\fidelityfx\`.
* **Windows 10 Users:** Direct3D 12 Shader Model 6.6 is required. On Windows 10, the runtime automatically offers to fetch Microsoft's D3D12 Agility SDK (`D3D12Core.dll`, `tequesta-runtime.exe get-d3d12`).

---

## Architecture Overview

Unlike traditional CPU emulators, x86-64 game instructions execute natively on the Windows host:

* **`tequesta-launcher`**: Native Rust GUI launcher (`Tequesta.exe`) managing game paths, upscaling/FG dependency detection (`deps\streamline`, `deps\fidelityfx`), graphics & HUD settings (`victory-settings.txt`), GitHub release updates, and Dev Mode Cargo rebuilds.
* **`victory-loader`**: Maps the target executable and libraries into host memory, redirects static TLS, and binds imports to native Windows DLLs or HLE modules.
* **`victory-hle`**: Implements Scarlett / GDK OS interfaces, DirectStorage streaming, XMA audio decoding, synchronization primitives, and input handling.
* **`victory-gpu`**: Translates D3D12.X command lists, descriptors, unified memory tracking, and Xbox BCn textures to standard Windows D3D12, hosts NVIDIA Streamline / AMD FidelityFX integration, renders the `F1` settings menu & `F3` telemetry HUD, and applies Tequesta window branding (`America | VIctory-tequesta`).
* **`victory-shader` & `victory-formats`**: Translates Xbox RDNA2/GFX10 shaders to DXIL and decodes console texture tiling, BCPack, and audio formats.

---

## In-Game Controls & Hotkeys

* **`F1`** — Open / close the in-game settings menu (DLSS mode, Frame Generation 2x–6x, FPS cap, console profile, water light, live toggles, save export/import). Settings are saved to `victory-settings.txt`.
* **`F3`** — Toggle the real-time performance & VRAM telemetry panel (rendered FPS, FG FPS, frame time, draw calls, GPU/CPU busy, RAM & VRAM).

---

## Building from Source

### Prerequisites
* Windows 10 or 11 (x64), AVX2 CPU, 32 GB RAM recommended, SSD, DirectX 12 GPU (NVIDIA RTX with recent drivers recommended)
* [Rust](https://rustup.rs/): the toolchain pinned by [`rust-toolchain.toml`](rust-toolchain.toml) (`1.98.1`, `x86_64-pc-windows-msvc`), installed by rustup on first use
* [Visual Studio Build Tools](https://visualstudio.microsoft.com/visual-cpp-build-tools/) with **Desktop development with C++** (MSVC linker and Windows SDK)

### Compile Runtime & Launcher
```powershell
git clone -b tequesta-victory https://github.com/0v3rr/Tequesta.git
Set-Location Tequesta
cargo build --release --locked -p victory -p tequesta-launcher
```
Binaries land in `target\release\` (`Tequesta.exe`, `victory.exe`).

### Package Windows Installer (`Tequesta-Setup-<version>.exe`)
```powershell
.\scripts\package-release.ps1 -Version <version>
```

---

## Reporting Issues

When a run fails, the launcher opens a crash-report window with the failure, the report, and these actions. Nothing is sent automatically; you choose what to submit.

* **Save report…** writes a ZIP (`report.md`, `crash.txt`, `run.log`, `crashes.log`, `victory-settings.txt`) that you can attach to an issue.
* **Copy issue** copies a short Markdown summary to the clipboard: build, system/GPU context, the error and its top frames, and the last 150 lines of the run.
* **Open a GitHub issue** opens the tracker prefilled in your browser; **Copy raw report** copies the full report instead.
* Both the copied Markdown and every file in the ZIP have `%USERPROFILE%` and `%USERNAME%` redacted before they leave the machine.

Include your GPU, Windows version (10/11), Tequesta version, and the launch settings. The relevant files all live under `%LOCALAPPDATA%` (paste that in File Explorer):

1. **Logs (launcher & runtime):** `%LOCALAPPDATA%\victory\logs\` — `tequesta-<stamp>.log` (launcher) and `tequesta-<stamp>-runtime.log` (runtime, including the `host=` GPU/driver lines).
2. **Crash report:** the newest `crash-<YYYYMMDD-HHMMSS>.txt` in the same folder (written beside `VICTORY_LOG_FILE` when the runtime is started outside the launcher).
3. **Title crash log:** `%LOCALAPPDATA%\VIctory\data\7952987A\crashes.log` — the launcher appends it to the report and the saved ZIP when it exists. It is capped at 512 KiB (past that, the oldest half is dropped).

See [docs/crash-reports.md](docs/crash-reports.md) for what each report contains and why it is a prefilled issue rather than a silent upload.

---

## Release Channels

- **Sensitive runtime changes ship first as a pre-release** (`vX.Y.Z-pre` or `vX.Y.Z-beta.N`). GitHub marks it as a pre-release, so the launcher's **`STABLE`** channel (`/releases/latest`) does not return it and existing installs stay on the current full release. Testers opt in with the **`PRE-RELEASE`** channel in `Updates & Build`.
- **After positive reports, the same code becomes a full release** (`vX.Y.Z`) and reaches every install on the stable channel.
- The pre-release stays available as an archive, with the same assets, and the launcher can switch back to `STABLE` (including a downgrade from a newer pre-release).

## Documentation

* [foxhound Base README](docs/README-foxhound.md)
* [Architecture Overview](docs/architecture.md)
* [DLSS & Frame Generation](docs/dlss.md)
* [Ray Tracing & Light Estimate](docs/fork-ray-tracing.md)
* [Crash Reports](docs/crash-reports.md)
* [Windows Memory Troubleshooting](docs/windows-memory.md)
* [Linux / Proton Notes (Experimental)](docs/linux-proton.md)
* [Asset Policy](docs/asset-policy.md)
* [Performance Findings](docs/findings.md)

---

## How to contribute

### Reporting bugs

Run the game through the launcher so the crash reporter can attach the session's context. On a failed run, use **Save report…** (a ZIP with `report.md`, `crash.txt`, `run.log`, `crashes.log` and `victory-settings.txt`) or **Copy issue** (a short Markdown summary) from the crash window, and attach/paste it into a GitHub issue. Paths are redacted before the files or the summary leave the machine.

For findings that only a long run shows — shaders that do not translate, error counts by kind, where a frame's time goes — set `VICTORY_CAPTURE_DIR=<folder>` before launching. The runtime then writes `shaders/` (the container and its DXIL when it parses), `shaders.jsonl`, `errors.csv` and `timings.jsonl` (per 30 s window) there. Nothing is written when the variable is unset — keep the folder outside the repository.

Include the GPU, driver, Windows version, Tequesta version and the launch settings with the report.

### Pull requests

* Fork the repository and branch from `tequesta-victory`: `git switch -c fix/<topic>` or `git switch -c feat/<topic>`.
* One subject per PR. Keep refactorings, formatting sweeps and unrelated fixes out of a bug fix; a PR that does two things is reviewed as neither.
* Run the checks below before opening it, and say what changed and how it was tested (GPU, driver, Windows version, measured FPS where relevant).

### Building & testing locally

Prerequisites:

* **Rust**: the toolchain pinned by [`rust-toolchain.toml`](rust-toolchain.toml) (currently `1.98.1`, `x86_64-pc-windows-msvc`); rustup installs it on first use.
* **Windows**: [Visual Studio Build Tools](https://visualstudio.microsoft.com/visual-cpp-build-tools/) with **Desktop development with C++** (MSVC linker and Windows SDK).
* AVX2 CPU, DirectX 12 GPU, SSD recommended.

From the repository root (`--locked` builds against the committed `Cargo.lock`):

```powershell
cargo check --locked -p tequesta-launcher -p victory -p victory-gpu
cargo test --locked -p tequesta-launcher -p victory-core -p victory
cargo build --release --locked -p victory -p tequesta-launcher
```

The release binaries land in `target\release\` (`Tequesta.exe`, `victory.exe`).

### Packaging (maintainers)

From the repository root:

```powershell
.\scripts\package-release.ps1 -Version <version>
```

The script builds both binaries, stages `dist\Tequesta-win64\`, writes `dist\Tequesta-<version>-portable.zip`, and produces `Tequesta-Setup-<version>.exe` when Inno Setup 6 (`ISCC.exe`) is installed.

---

## Credits & License

Tequesta builds upon the work of:
* **[VIctory-NVIDIA](https://github.com/trustno1-coder/VIctory-NVIDIA)** by trustno1-coder
* **[foxhound](https://github.com/readmet3xt-lab/foxhound)** by readmet3xt-lab
* **[VIctory](https://github.com/Marvisak/VIctory)** by Marvisak and contributors
* **[fxceless/victory-fork](https://github.com/fxceless/victory-fork)**, **[avatarmanz/VIctory-7900XTX](https://github.com/avatarmanz/VIctory-7900XTX)**, **[codec-d/cool_fox](https://github.com/codec-d/cool_fox)**, **[DexNom/VIctory](https://github.com/DexNom/VIctory)**, and **[Belobug/VIctory-Belobug-AMD](https://github.com/Belobug/VIctory-Belobug-AMD)**

Licensed under **GPL-3.0-or-later**. See [LICENSE](LICENSE) and [docs/asset-policy.md](docs/asset-policy.md).
