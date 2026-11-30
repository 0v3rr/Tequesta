# Tequesta

**Tequesta** is a Rust-based High-Level Emulation (HLE) compatibility layer, D3D12.X → D3D12 translation runtime, and native Windows launcher built to run the Xbox Series (Scarlett) build of **Grand Theft Auto VI (GTA VI)** natively on Windows 10/11, tuned for **NVIDIA RTX** GPUs (with AMD FSR 3 Frame Generation support).

> Named after the indigenous Tequesta people of southeastern Florida and Biscayne Bay.

> **This repository contains no game files, code, or assets.** You must supply your own legally obtained Xbox Series build (`game_scarlett_master.exe`, v1.0.2.1). Not affiliated with or endorsed by Rockstar Games, Take-Two Interactive, NVIDIA, or AMD. See [docs/asset-policy.md](docs/asset-policy.md).

---

## Repository Branches

| Branch | Status | Description |
| :--- | :--- | :--- |
| **`tequesta-victory`** *(formerly `tequesta-nvidia`)* | **Active (Default)** | Current Tequesta line built on the `VIctory-NVIDIA` / `foxhound` base. Features the native **Tequesta GUI Launcher** (`Tequesta.exe`), Windows installer (`Tequesta-Setup`), in-app GitHub updates (`Updates & Build`), custom branding (`America | VIctory-tequesta` + `tequesta.ico`), **Series X (1440p)** profile, **NVIDIA DLSS Super Resolution & Frame Generation (2x–6x)**, and **AMD FSR 3**. |
| **`tequesta-old`** *(formerly `tequesta-main`)* | **Legacy Archive** | Earlier pre-`foxhound` Tequesta codebase featuring `ExactArenaPool`, `VICTORY_PORT_STATIC`, the `760x716` `tequesta_ui.rs` overlay, `125 Hz` `RawMousePump`, and `tequesta_config.toml` (~2–14 FPS on RTX A4500). |

---

## Current Status & Benchmarks (GTA VI)

| Milestone | Status | Verified Notes |
| :--- | :--- | :--- |
| **Launcher & Installer** | Working | Native Windows GUI (`Play`, `Upscaling & FG`, `Graphics`, `Controls & HUD`, `Updates & Build`), Inno Setup installer, and in-app GitHub release updates |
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
1. Download **`Tequesta-Setup-0.x.x.exe`** from the [latest GitHub release](https://github.com/0v3rr/Tequesta/releases/latest).
2. Run the installer (default path: `%LOCALAPPDATA%\Programs\Tequesta`).
3. Launch **Tequesta** from your Desktop or Start Menu shortcut.
4. In the **`Play`** tab, point Tequesta to your local `game_scarlett_master.exe` dump and launch.

### How to Update
1. Open **Tequesta** and switch to the **`Updates & Build`** tab.
2. Under **Binary Release Updates (GitHub)** (`0v3rr/Tequesta`), click **`Check Updates`** to download and apply new releases directly from the launcher.
3. *(Dev Mode)* Point the launcher to your local Git/Cargo repository to use **`Pull & Rebuild Runtime`**, **`Rebuild Runtime Only`**, or **`Rebuild Launcher`**.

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
* [Rust](https://rustup.rs/) (`stable-x86_64-pc-windows-msvc`)
* [Visual Studio Build Tools](https://visualstudio.microsoft.com/visual-cpp-build-tools/) with **Desktop development with C++**

### Compile Runtime & Launcher
```powershell
git clone -b tequesta-victory https://github.com/0v3rr/Tequesta.git
Set-Location Tequesta
cargo build --release -p victory -p tequesta-launcher
```

### Package Windows Installer (`Tequesta-Setup-*.exe`)
```powershell
.\scripts\package-release.ps1
```

---

## Reporting Issues

When opening an issue, include your GPU, Windows version (10/11), Tequesta version, and attach **both** logs (paste `%LOCALAPPDATA%` in File Explorer):

1. **Play log:** `%LOCALAPPDATA%\victory\logs\` (newest `*.log`)
2. **Crash log:** `%LOCALAPPDATA%\VIctory\data\7952987A\crashes.log` and the newest `*.crash.log` in `%LOCALAPPDATA%\VIctory\data\7952987A\temp\`

---

## Release Channels

- **Sensitive runtime changes ship first as a pre-release** (`vX.Y.Z-pre`). GitHub marks it as a pre-release, so the launcher's `/releases/latest` does not return it and existing installs stay on the current full release.
- **After positive reports, the same code becomes a full release** (`vX.Y.Z`) and reaches the updater.
- The pre-release stays available as an archive, with the same assets.

## Documentation

* [foxhound Base README](docs/README-foxhound.md)
* [Architecture Overview](docs/architecture.md)
* [DLSS & Frame Generation](docs/dlss.md)
* [Ray Tracing & Light Estimate](docs/fork-ray-tracing.md)
* [Windows Memory Troubleshooting](docs/windows-memory.md)
* [Linux / Proton Notes (Experimental)](docs/linux-proton.md)
* [Asset Policy](docs/asset-policy.md)
* [Performance Findings](docs/findings.md)

---

## Credits & License

Tequesta builds upon the work of:
* **[VIctory-NVIDIA](https://github.com/trustno1-coder/VIctory-NVIDIA)** by trustno1-coder
* **[foxhound](https://github.com/readmet3xt-lab/foxhound)** by readmet3xt-lab
* **[VIctory](https://github.com/Marvisak/VIctory)** by Marvisak and contributors
* **[fxceless/victory-fork](https://github.com/fxceless/victory-fork)**, **[avatarmanz/VIctory-7900XTX](https://github.com/avatarmanz/VIctory-7900XTX)**, **[codec-d/cool_fox](https://github.com/codec-d/cool_fox)**, **[DexNom/VIctory](https://github.com/DexNom/VIctory)**, and **[Belobug/VIctory-Belobug-AMD](https://github.com/Belobug/VIctory-Belobug-AMD)**

Licensed under **GPL-3.0-or-later**. See [LICENSE](LICENSE) and [docs/asset-policy.md](docs/asset-policy.md).
