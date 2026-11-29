# Renderer port 5: constant buffers read in place (`VICTORY_PORT_CBV`)

Status: **scaffolding only, off by default, not working.** This file records
what was tried on 2026-11-29, why each attempt failed, and what a working
port needs. Read this before touching `port_cbv` again.

## What it is for

A table's constant buffer view (CBV) is, on the console, anything the title
put at a 16-byte-aligned address. D3D12 asks a CBV to be at 256. So the host
copied every CBV's bytes out of title memory into its own upload buffer at
each submission (`crate::host::HostList::defer_constants`, called from the
draw's table walk, `crates/victory-gpu/src/draw.rs`, the `View::Constant`
arm): about 23,000 CBVs a frame and ~9 MB, plus the steps of the submitting
thread.

Renderer port 5 replaces the copy with a **raw buffer view of the bytes
where the title wrote them**: the translated shader reads a constant buffer
as raw bytes (a table's through the raw twin of its slot; a root one as a
root SRV). A raw view starts on 16 bytes, a root SRV on 4, so an in-place CBV
on the title's 16-byte grid fits. It is the same idea as the NVIDIA fork's
`port_cbv.rs` (`VICTORY_PORT_CBV`, "renderer port 5").

It **depends on renderer port 1** (`VICTORY_PORT_CONSTANTS=1`,
`crates/victory-gpu/src/port.rs`): the title's graphics heap must be opened
in place on the card, so the bytes the shader reads at a draw are the ones
the title wrote before it submitted. Without port 1 the shadow behind a CBV
is a copy that lags, and reading it raw gives stale constants.

## What is in place (safe, off by default)

- `crates/victory-shader/src/emit/shader.rs`: `constants_raw()` reads
  `VICTORY_PORT_CBV == "1"` (off unless set); the value joins the shader
  cache key (`build.rs` scans `VICTORY_*` string literals).
- `crates/victory-shader/src/emit/lower.rs`: `constants_raw(site, src)`,
  called before the CBV read. For a table CBV through a table or the heap it
  returns `handle(site, src, false, (11, 0))` (a raw view of the twin); for a
  root CBV it returns `root_srv_handle(rp.slot)`.
- `crates/victory-gpu/src/port_cbv.rs`: `on()`, `raw_ok(gpu)` (16-byte
  grid), statistics, `log()`. `mod port_cbv` in `lib.rs`.
- `crates/victory-gpu/src/descriptor/host.rs`: `constant_at` now nulls the
  CBV slot when its address is off the 256 grid instead of making an invalid
  CBV (this only triggers under the port; the normal path always passes a
  256-aligned scratch or placed address).

The **host-side hooks that make it actually read in place are removed** (see
below). Enabling `VICTORY_PORT_CBV=1` today changes the shaders but not the
bindings; do not enable it.

## What was tried, and how each failed

All attempts were with `VICTORY_PORT_CONSTANTS=1 + VICTORY_PORT_CBV=1` (port
1 alone runs the title correctly; that was checked separately).

1. **Table CBV made with `make_at` + the original `make_twinned`.** The twin
   was a **CBV** (a constant buffer view), which a raw read cannot use: the
   shader read a CBV's bytes as a raw SRV → black screen. (`make_twinned`'s
   `View::Constant` arm always made a CBV for the twin.)

2. **Twin as a raw buffer SRV of the shadow's bytes** (`cbv_raw_twin`), still
   via `make_at` on the table slot. Black screen: `make_at` is for a dynamic
   slot, and the table slot's twin/kept bookkeeping did not match what the
   shader indexes.

3. **`constant_at` with the in-place shadow** (`shadow.in_place()`), skipping
   `defer_constants`. **Device removed** (`DXGI_ERROR_INVALID_CALL`): `constant_at`
   makes a CBV at the slot, and the in-place address is 16-aligned, not 256 —
   `CreateConstantBufferView` with a non-256 `BufferLocation` is invalid.

4. **Attempt 3 plus nulling the CBV slot off the 256 grid** (and removing a
   root CBV→SRV flip that was wrong: the translated shader already lists the
   port CBV among its root SRVs). No crash, but **black screen**: the shader
   reads the raw twin, and the twin's bytes do not resolve to the title's.

The pattern: the crash was the invalid CBV; the black screen is the **twin
resolution** — the raw view the shader reads does not point at the CBV's
bytes.

## What a working port needs (spec for the next session)

Resolve these, in order, and test each in gameplay (a menu-only run proves
nothing):

1. **The shader's twin index.** `lower::raw_twin` (`emit/lower.rs`, ~9644)
   must return the twin slot (the slot past `victory_shader::emit::raw_views()`)
   for a table CBV read with `(11, 0)`. Check it does when `raw_views() != 0`
   (descriptor heaps keep raw twins by default, `descriptor/host.rs`,
   `raw_twins()`); if it returns the slot itself, the shader reads whatever is
   at the slot — which the port nulls off the 256 grid — and every CBV reads
   zeros.

2. **The twin's bytes.** `descriptor::host::constant_at` already makes the
   twin a raw SRV of `buffer` at `gpu`
   (`FirstElement = (gpu - buffer.GetGPUVirtualAddress()) / 4`). For an
   in-place shadow, pass `shadow.buffer` and `shadow.gpu(address)` and check
   `shadow.gpu` really is `buffer.GetGPUVirtualAddress() + (address - start)`;
   if it is the title's console address rather than the host VA, the
   subtraction gives the wrong `FirstElement`.

3. **No stale bytes.** Only skip `defer_constants` for a shadow that is in
   place (`shadow.in_place()`); a copy must still be refreshed, or the shader
   reads what the copy held a frame ago.

4. **The CBV slot.** Under the port, no shader reads the slot as a CBV, so
   nulling it off the 256 grid is fine — but only if (1) holds.

5. **Root CBVs.** Do not flip `draw.rs`'s root loop to bind `root_cbvs` as
   root SRVs: the translated shader lists a port CBV among `root_srvs`
   (`Shader::root_srvs`, `shader.rs`/`host.rs`), so the `srv = true` half
   already binds it, and forcing `root_cbvs` to SRV binds real CBVs wrong
   (invalid).

6. **Measure** against the played configuration (see `AGENTS.md` §5): the
   gain is ~9 MB/frame of copies and the submitting-thread steps; it must not
   change what the frame looks like.

## How to test one change

- Build release, then run with the launcher's environment plus
  `VICTORY_PORT_CONSTANTS=1 VICTORY_PORT_CBV=1`.
- Enter gameplay (draws > 1,000). The checks, in order: no device removed
  (the log would say `host GPU device removed`), not black, then correct
  colours/geometry (wrong constants show as wrong matrices or lighting).
- Compare fps by draw bucket against a run without the two switches, with
  `scripts\compare.ps1` (steady state only).

## Why it is worth keeping the scaffolding

The shader side (reading a CBV as raw bytes, cache-keyed) is correct and
inert while off. The rest is the host twin, which is where the work is. Do
not remove `constants_raw`/`port_cbv.rs`; do not ship it on.
