# Changelog

## 0.1.9-beta.3

This beta exposes an opt-in A/B test for the reported startup compute pipeline. It remains off by default; the reports are not yet confirmed fixed.

### Added

- **Startup compute prewarm A/B option** in the launcher’s Graphics settings. Enable it only for comparison testing; it prioritizes creation of the reported compute PSO without making compilation synchronous or changing the per-frame compute budget.

### Testing

- Compare the launcher option OFF and ON on the same startup scene. See `docs/release-0.1.9-beta.3.md` for the test procedure and report collection.
- The separate `0xc0000005` report with `0x8007000E` allocation failures remains under investigation and is not addressed by this option.

## 0.1.8-beta.1

The first beta of the 0.1.8 line. Sensitive runtime changes still ship as a
pre-release first: only positive reports turn this into a full release.

### Added

- **A capture folder for a long run's findings** (`VICTORY_CAPTURE_DIR`): the shaders that do not translate (as the title gave them, and their DXIL when it parses), `shaders.jsonl`, `errors.csv` (the GPU's and the HLE's errors by kind, most frequent first) and `timings.jsonl` (where a frame's time goes, per 30 s window). Nothing is written when the variable is unset.
- **A Stable / Pre-release channel in the launcher** (`Updates & Build`). The stable channel keeps reading GitHub's `/releases/latest`; the pre-release one lists the published releases and takes the newest with an installable zip, drafts excluded. Switching channel is its own relation (the same four numbers under another tag), so returning to stable is offered too.
- **A crash report for the title's own crashes.** An exception of the title that nobody handles (an access violation, a breakpoint a title asserts with) used to leave only `crashes.log`, so the launcher said *"left no crash report"* for every open report. It now writes the same `crash-<stamp>.txt` a panic does: the faulting instruction, the registers, the frames, the GPU lines, the settings and the log's tail.
- **Exit codes are named** in the launcher's fallback and in the copied Markdown summary: `0xC0000005` is an access violation in the title, `0x887A0005` a removed card, `0x887A0006` a hung one, `0x8007000E` the host out of memory, `0x80000003` a failed assertion.

### Fixed

- **DLSS started without `nvngx_dlss.dll` and showed a black screen.** A Streamline folder with `sl.interposer.dll` and no `nvngx_dlss.dll` loads, says DLSS is supported (it asks the card), and then has no DLSS context once the device is made: the title's upscaler was planned for DLSS and draws nothing. DLSS now stays off unless every file it needs is there (`sl.interposer.dll`, `sl.common.dll`, `sl.dlss.dll`, `nvngx_dlss.dll`); the launcher shows `INCOMPLETE` and names what is missing. `Download DLSS` no longer picks the aarch64/arm64ec archives and checks every file, not just the interposer.
- **Crash reports that found no log.** The launcher now starts the runtime with its own `VICTORY_LOG_FILE` (`tequesta-<stamp>-runtime.log`, beside its capture), reads a pipe that is not UTF-8 without dropping the lines after the bad byte, ignores a `crash-*.txt` older than the run, and appends the title's `crashes.log` and `victory-settings.txt` to the report. `crashes.log` is kept below 512 KiB (the oldest half is dropped).

## 0.1.7

### Fixed

- **The triangle clip's collectors are refused again by default.** 0.1.5 moved the dwords their translation adds (the wave-base counter and the meeting table) into the counter UAV, but that UAV is a single buffer for the whole process: the many thread groups of a collector dispatch shared one counter and one table, and a group could spin on a meeting another group had already spent. The reports show the meshlet collector (`CS_CollectTriangles_Meshlets`, `6b82bc7d22016cb5`) bound and its host pipeline made 6–7 seconds before the device was removed (`0x887A0006`) in issues #4 and #5, and before `0x8007000E` in issue #6. The collectors are refused as in 0.1.4.2 (their pipelines are dropped), and any program whose LDS would grow past the host group's 32 KiB is refused instead of being given an invalid group. `VICTORY_COLLECT_TRIANGLES=1` opts the UAV path back in for an experiment; the shader cache key includes the switch, so translations made by 0.1.5/0.1.6 are not served. Details: `docs/collect-triangles.md`.

## 0.1.6

### Added

- **Crash reports.** A run that panics or ends with an error writes `crash-<date>-<time>.txt` beside its log: the build, the failure, the thread and backtrace, the GPU/driver lines, the `VICTORY_*` settings of the run, and the log's last 256 KiB. When the game ends unexpectedly the launcher asks: **Open a GitHub issue** (the report opens in your browser, prefilled, with `crash` and your profile path redacted - you submit it), **Save report...** (a zip with the report, the log and the settings), **Copy report**, or **Dismiss**. Nothing is sent by itself. `docs/crash-reports.md` has the details, and why it is a prefilled issue rather than a silent upload.

## 0.1.5

### Fixed

- **The launcher offers updates again.** It read versions as three numbers, so `0.1.4.1` and `0.1.4.2` were both `0.1.4`: every release looked like the one already running and *Check Updates* said nothing. Versions are now read as four numbers (`0.1.4.2 > 0.1.4.1`), with a test. This release is numbered **0.1.5** rather than `0.1.4.3` on purpose: the launchers already installed carry the three-number reader, and they can only see a release whose *third* number grew.
- **Mouse and keyboard no longer depend on the launcher passing `bindings.ini`.** The runtime looks for the file itself when `VICTORY_MNK=1` (beside the runtime, then under `%LOCALAPPDATA%\victory`) if the launcher passed none, which is what made F4 vehicle mode and the custom binds silently vanish for some launches. The log now says which file was read, and every F4 press logs `F4: vehicle mode` with the new mode.

### Fidelity

- **The triangle clip's collectors translate** (`vfx_triangleClip:CS_CollectTriangles` and `_Meshlets`): programs of 1024 threads that declare all 32 KiB of LDS now keep the dwords the translation adds (the wave-base counter, the exchange's, the wave-wide form's meeting table) in the counter UAV instead of LDS. Census: 25,687 cached / 202 refused → **25,693 / 196**, and every `no wave32 lowering` line is gone. Their cost is not measured yet (they did not dispatch in the sessions used to test them). Details: `docs/collect-triangles.md`.

### Known Issues / In Progress (unchanged)
- `GS_VoxelizeGeneric_*` (195 containers) still refuse: no geometry stage.
- `VICTORY_PORT_CBV` is scaffolding only, off by default.

## 0.1.4.2

### Fidelity

- **The decal heap's defragmentation runs again** (`vfx_triangleClip:CS_DefragHeap_ComputeRelocations`, `02384a60fda6f2d0`): the triangle-clip heap's relocation table is computed every time the title asks for it, so face and particle decals stop reading stale offsets. It used to take 11.85 ms of the card a frame and was left out; the current wave64 lowering meets without spinning and the pass measured 18.7 fps against 18.0 at 1,000-1,500 draws - a difference the same configuration produced between two runs of the same scene (18.6 against 16.6), so the cost is below the noise, not measurable.
- **The heat haze pass is now a switch, not a removal**: `scattering_transmittance_system:CS_IndirectApplyDiffusionInScattering_HeatHaze` measured 17.1 in the same bucket, also inside that noise, so the default keeps leaving it out as before. `VICTORY_LEAVE_OUT=` (or *Graphics -> Face Relocation & Heat Haze -> ALSO HEAT HAZE*) runs it: it is what removes the motion-vector smearing with DLSS. `BOTH LEFT OUT` restores the previous default exactly.

### Stability

- **Command queue `Suspend` / `Resume` answer `S_OK`** instead of `E_NOTIMPL`, so the title's pause path no longer sees a failed suspend (this was in the refreshed 0.1.4.1 assets; it now has a version number of its own, so existing installs receive it).

## 0.1.4.1

### Input

- **Xbox / XInput pads are no longer ignored.** Two causes, both fixed:
  - **Custom Key Bindings turned XInput off**: with `VICTORY_MNK=1` the
    runtime skipped every XInput slot, so a real pad was dropped. XInput is
    now always read.
  - **The launcher passed `bindings.ini` even with the option off**, so the
    runtime read keyboard binds anyway. It is now passed only when CUSTOM
    KEY BINDINGS is ON.
- **New `VICTORY_KEYBOARD` switch** (F1: `KEYBOARD DEVICE` ->
  `OFF (GAMEPAD ONLY)`): the keyboard is no device, feeds no stand-in pad and
  reads no binds — gamepad only.
- **Pads the system API misses are now detected too.** Many pads are exposed
  only by Microsoft GameInput's XInput provider, which was opt-in behind
  `VICTORY_GAMEPAD_SHIM=1`; the system `XInput1_4.dll` returned "not
  connected" for them. The provider is now tried first by default
  (`VICTORY_GAMEPAD_SHIM=0` opts out), with the system XInput DLLs as
  fallbacks.

### Stability

- **Command queue `Suspend` / `Resume` (0xb8 / 0xc0) answer `S_OK`** instead
  of `E_NOTIMPL`. The title no longer sees a failed suspend, so the console's
  pause path is a no-op rather than an error.

### Performance

- **Dirty ranges of host copies in the card's memory go behind an `Arc`
  (zero-clone `card_dirty`, from the NVIDIA fork's #1094).** Measured +9%
  at 1,000-1,500 draws/frame in the played configuration.
- **Page epochs: a lock-free mirror of the write journal's per-page write
  times (from #1094).** A frame's thousands of refresh checks no longer
  walk the journal's `BTreeMap` or contend its read lock with the title's
  writes; the prepare step dropped ~3.7 ms.

### Fidelity

- **The decal heap's defragmentation runs again** (`vfx_triangleClip:CS_DefragHeap_ComputeRelocations`, `02384a60fda6f2d0`): the triangle-clip heap's relocation table is computed, so face and particle decals stop using stale offsets. It was left out when it took 11.85 ms of the card a frame; the current wave64 lowering meets without spinning (`meetings_per_group` 34, `iterations_per_meeting` 1.00) and it measured **18.7 fps against 18.0** at 1,000-1,500 draws (one run each, same config, 2026-11-29), so it is on by default.
- **The heat haze pass stays opt-in** (`scattering_transmittance_system:CS_IndirectApplyDiffusionInScattering_HeatHaze`, `731a39171b568298`): it measured **17.1 fps against 18.0** in the same bucket, so `VICTORY_LEAVE_OUT=731a39171b568298` (the default) leaves it out and an empty value runs it. It is the pass that removes the DLSS motion-vector smearing.
- **Ten more temporal resolve variants translate with 32-lane waves**
  (`sr_denoising`: opaque, frame statistics, opaque2, alpha, water, and
  their companions). Screen-space reflections are denoised in every mode,
  not just the three passes of 0.1.3. Census: 212 -> 198 refused.
- **Four of five `shadowmask:CS_TraceShadowRays_Full_*` programs translate**:
  a descriptor picked from the heap by a computed index now reads its guest
  address at run time (`SLOT_VIEW_ADDRESSES`). Ray-traced shadows (with the
  structure builder) no longer drop those passes.

### Tooling

- `scripts/play.ps1` now mirrors the launcher's settings (`build_launch_env`)
  instead of carrying a stale copy; measurements made through it had lacked
  `VICTORY_WC_NO_BACK` and were ~3x slower than what is played.

### Experiments (off by default)

- Renderer port 5 (`VICTORY_PORT_CBV=1`) scaffolding: constant buffers read
  in place. Not functional yet; off by default.
