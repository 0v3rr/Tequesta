# Tequesta v0.1.7-pre

**Pre-release for testing the 0.1.5 collector regression fix.** The launcher's
`/releases/latest` does not return pre-releases, so 0.1.6 installs stay on 0.1.6 until this
is marked as a full release.

## What changed

- **The triangle clip's collectors are refused again by default.**
  `vfx_triangleClip:CS_CollectTriangles` and `CS_CollectTriangles_Meshlets` were translated
  for the first time in 0.1.5. Their translation adds a wave-base counter and a meeting table;
  with their own LDS already at the host group's 32 KiB, 0.1.5 put those dwords in the counter
  UAV. That UAV is **one buffer for the whole process**: every thread group of a collector
  dispatch shares the same counter and table, so one group's zeroing, exchange or meeting
  overwrites another's, and a group can spin on a meeting another group has already spent.
  The card is then removed by Windows (`0x887A0006`).
- The reports show it directly: the meshlet collector (`6b82bc7d22016cb5`) is bound for the
  first time, its host pipeline is made, and the device is removed 6–7 seconds later
  (issue #4, twice). Issue #6 translates and makes the same pipeline, then runs out of
  command-list memory (`0x8007000E`).
- Any program whose LDS would grow past the host group's 32 KiB is now refused instead of
  being given an invalid group.
- `VICTORY_COLLECT_TRIANGLES=1` opts the UAV path back in for an experiment. The shader cache
  key includes the switch, so translations made by 0.1.5/0.1.6 are not served.

## How to test

1. Install this pre-release over 0.1.6 (same paths).
2. Run the scene that used to crash: issue #4 (Lucia hits the policeman in the first
   cinematic) and issue #5 (2–3 minutes of play).
3. If it still fails, attach both logs (`%LOCALAPPDATA%\victory\logs\` and
   `%LOCALAPPDATA%\VIctory\data\7952987A\crashes.log`).

## Still separate

The other reports (`0xC0000005` writing to address 0, `0x80000003`) are not the collector
regression and still need their own logs.

Details: `docs/collect-triangles.md` and `CHANGELOG.md`.
