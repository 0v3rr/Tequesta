# Changelog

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
