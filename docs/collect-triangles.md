# The triangle clip's collector: meeting table in the counter UAV

## Off by default (0.1.7-pre)

The counter UAV (`SLOT_MEET`) is **one buffer for the whole process**: its dwords past the
three tallies hold the wave-base counter and the meeting table of a single group. A collector
dispatch has many thread groups, and they all share those dwords, so one group's zeroing,
exchange or meeting overwrites another's. A group can then wait on a meeting that another
group has already spent: the card spins until Windows removes it (`0x887A0006`).

The reports show it directly. In `issue #4` the meshlet collector
(`CS_CollectTriangles_Meshlets`, `6b82bc7d22016cb5`) is bound for the first time at
`07:49:12.399`, its host pipeline is made at `07:49:12.416`, and the device is removed at
`07:49:19.448` - 7.0 s later. The same report repeats it at `08:41:26.578` → crash 6.5 s
later. `issue #6` translates and makes the same pipeline at `10:44:13`/`10:44:16`, then runs
out of command-list memory (`0x8007000E`) at `10:44:58`.

Until the table is allocated per group, the collectors are refused again as in 0.1.4.2:
`VICTORY_COLLECT_TRIANGLES=1` opts the UAV path back in for an experiment, and the shader
cache key includes that switch (`host_settings`), so old translations are not served.

The two programs left refused on a 32-lane host are the triangle clip's collectors
(`vfx_triangleClip:CS_CollectTriangles_cb481f38`, `#6832a9da15c2e584`, and
`CS_CollectTriangles_Meshlets_cb481f38`, `#6b82bc7d22016cb5`): groups of 1024
threads, console wave64, and a declared 32 KiB of LDS - all of it.

## What blocked them

1. **The wave-base counter** (`lower::wave_base`). A host need not hand a thread
   group's waves consecutive thread ids, so each 32-lane host wave takes the next
   run from a counter, which the lowering put in one LDS dword past the program's
   own. With all 32 KiB declared there is none. **Fixed** (2026-11-29): the
   translation's own dwords (the counter first among them) go to the counter UAV
   (`SLOT_MEET`) whenever the program's own LDS is all of the host group's; the
   counter is zeroed by every thread in the entry exactly as the LDS one was, then
   the same `waveActiveOp` / `wavePrefixOp` / `atomicBinOp` / `waveReadLaneFirst`
   sequence. Inert for every program that translates today: only one that declares
   all 32 KiB can reach it.

2. **The meeting table of the wave-wide form** (`with_pair_meetings`). Widening a
   wave64 program's per-lane branches to be taken wave-wide needs the two host
   waves of each console wave to meet, and a group barrier cannot do that (other
   console waves of the group took the other way). So each console wave gets 9
   LDS dwords - one counter, then two exchange buffers of four - 16 console
   waves here, **144 dwords**, and there is none to spare.

## The design

Move the meeting table, when it does not fit in LDS, into the counter UAV the
shader already may use: `shader::SLOT_MEET`, a 4 KiB buffer of the host's, one
for the process, bound at every dispatch of a shader that names it
(`draw.rs`, `host::bind_defrag_counter`) and zeroed by the host when it is
first bound (it is a `CopyBufferRegion` from a zeroed upload buffer).

Layout of the buffer, in dwords:

| dword | use |
|---|---|
| 0, 1, 2 | the meetings' tallies (meetings, polls, wait atomics) - `lds_tally` / `flush_meet_totals` today, read by `host::log_defrag_counters` at exit |
| 3 .. | every dword the translation adds when LDS is full, in allocation order: the exchange dwords, the wave-base counter (`halves`/`ticket`), then the meeting table (`pairs` = the first free dword) - one meeting counter per console wave, then the exchange buffers, eight dwords per console wave |

In LDS mode the table is dword `pairs` = the program's own LDS size; in UAV mode
`pairs` is one of the dwords past the tallies, so every index the lowering computes
(`pairs + wave`, `pairs + waves + wave*8`) is unchanged and only the accessor
differs:

- `table_load(block, at)` - `rawBufferLoad.f32` (op 139, mask 1, alignment 4,
  bitcast as the memory directory entries are) at byte `at*4`, else the LDS load;
- `table_store(block, at, value)` - `rawBufferStore.i32` (op 140, mask 1), else
  the LDS store;
- `table_add(block, at, value)` - `atomicBinOp.i32` (op 78, atomic operation 0),
  which gives the old value, else the LDS `rmw.add`.

The heights of it:

- `lower::Lower` gains `table_uav: bool`.
- The setup places every dword it adds (`place()`: the exchange's, the
  wave-base counter, `pairs`' table) past the program's LDS, or - when the
  program's own LDS is already the whole 32 KiB - from `MEET_TABLE_DWORD` in the
  UAV, so `s.lds_dwords` never grows past the host's.
- Every access to those dwords goes through the three accessors: `wave_base`
  (its zeroing, its atomic), `meet()` (the count and the spin's load),
  `exchange_dword`, `exchange_pairs` and `exchange_halves`.
- The face-relocation path (`with_half_meets`, whose meeting table is LDS)
  refuses a program in UAV mode: there would be nowhere for its slots.
- `host::bind_defrag_counter`: the buffer grows from 16 bytes to 4 KiB (the
  upload and readback with it). The readback still takes the first three dwords.
- Group barriers already carry the UAV fence (`meeting_mode()` includes 8), so a
  zero, an exchange or a meeting orders the table's global memory.

## What it costs

A meeting becomes a device-memory atomic spin instead of an LDS one: the defrag's
meetings are free today precisely because they are LDS (34 per group,
`iterations_per_meeting` 1.00). The collector is dispatched for its own grid, so
the cost is the pass's, not the frame's; it still has to be measured in the
played configuration before it becomes a default.

Two dispatches of the same program that overlapped would take each other's
allocations. They write what a later pass reads, so the title's own UAV barriers
keep them apart, as on the console.

## Verification

1. `cargo test -p victory-shader --lib` (395 pass today).
2. `VICTORY_WAVE_WHY=1 victory translate shaders.rpf --warm <the two hashes>`:
   no `WAVE64-LDS`, and both translate and validate.
3. `victory shaders shaders.rpf --jobs 12`: **25,693 cached, 196 refused** (was
   25,687 / 202), every `no wave32 lowering` line gone.
4. A run: the NVIDIA driver created the meshlet collector's pipeline
   (`host pipeline shaders=[compute 6b82bc7d22016cb5]`) with the UAV root and
   the 8,192-dword LDS group, no error, no device removal, no hang; frame rate
   unchanged (18.6 against 16.6 fps at 1,000-1,500 draws, two arms that - it
   turned out - ran the same work, so that is the noise, not the pass).

## Still open

Neither collector dispatched in the two 4-minute sessions (their pipelines were
preloaded, never bound: no `first bind` line for either hash). Their cost - the
device-memory meeting spin - is therefore unmeasured. Left out is still possible
with `VICTORY_LEAVE_OUT=6832a9da15c2e584,6b82bc7d22016cb5` for an A/B in a
session that reaches heavy clipped VFX.
