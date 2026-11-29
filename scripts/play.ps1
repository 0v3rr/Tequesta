# Starts the title with the settings this fork is played with (README.md, "How to run it").
#   scripts\play.ps1 -Exe <path of your own copy's executable>
# -Safe         without the newer, faster ways (the first thing to try when something is wrong)
# -RayTracing   the title's own ray-traced indirect light: lit interiors, about a third slower
# -Build        target\release (what the launcher runs) or target\diag (diagnostics build)
# -More         other settings: -More @{VICTORY_PANEL='1'}
# Run it from a normal window, not as administrator: the driver then keeps its shader cache elsewhere.
#
# The table below MIRRORS `crates/tequesta-launcher/src/launch.rs` (`build_launch_env`), which is
# what the launcher (`Tequesta.exe`) hands the runtime. It used to be a stale copy: on 2026-11-29 a
# run of this script measured 6.0 fps where the same binary through the launcher made 19.1 fps at
# the same 1 000-1 500 draws/frame, because it lacked `VICTORY_WC_NO_BACK` (28 MB/frame copied back
# instead of 0.6 MB). Keep the two in step; when they disagree, the launcher is right.
param(
    [Parameter(Mandatory)][string]$Exe,
    [switch]$Safe,
    [switch]$RayTracing,
    [ValidateSet('diag', 'release')][string]$Build = 'release',
    [hashtable]$More = @{}
)

# launch.rs `build_launch_env`: the baseline every start gets.
$settings = [ordered]@{
    VICTORY_THIN = '1'; VICTORY_JOIN_PARTS = '8'; VICTORY_RELAY = '2'
    VICTORY_RELAY_COPY = '1'; VICTORY_WIDE_BACK = '1'; VICTORY_CARD_REHASH_RUNS = '1'
    VICTORY_JOIN_COPIES = '1'; VICTORY_CARD_STEPS = '2'; VICTORY_CARD_AWAKE = '1'
    VICTORY_CARD_BUFFERS_MIN_KB = '64'; VICTORY_INDIRECT_WINDOW = '1'
    VICTORY_INDIRECT_BATCH = '2'; VICTORY_UPLOAD_AHEAD = '1'; VICTORY_SHOW_AFTER = '1'
    VICTORY_MAP_THREADS = '1'; VICTORY_WC_NO_BACK = '1'; VICTORY_WC_NO_BACK_MIN_KB = '1024'
    VICTORY_SOFT_VIEWS = 'copies'; VICTORY_TEXTURE_POOL = '1'; VICTORY_RIPE_BLOCKS = '0'
    VICTORY_TEXTURE_NO_WAIT = '1'; VICTORY_TEXTURE_CATCHUP = '0'; VICTORY_TEXTURE_STAGE_MS = '32'
    VICTORY_LEVELS_ON_DEMAND = '0'; VICTORY_PRELUDE_UPLOADS = '1'
    VICTORY_SHOW_NEW_LATER = '1'; VICTORY_POOL_SMALL = '0'; VICTORY_TABLED_REREAD = '1'
    VICTORY_QUEUE_HOST_TEXTURES = '0'; VICTORY_HEAP_SYNC_FIRST = '1'
    VICTORY_SYNC_IN_PLACE = '1'; VICTORY_SPANS_QUICK = '1'; VICTORY_SYNC_FINE = '1'
    VICTORY_HEAP_SYNC_AT_SUBMIT = '1'; VICTORY_AMBIENT = '0.8'; VICTORY_AMBIENT_AIR = '1.5'
    VICTORY_AMBIENT_SPECULAR = '1'; VICTORY_EARLY_DEPTH = '1'
    VICTORY_LEAVE_OUT = '02384a60fda6f2d0,731a39171b568298'; VICTORY_PIPELINE_BOOK = '1'
    VICTORY_PIPELINE_LOWEST = '0'; VICTORY_PIPELINE_WORKERS = '12'
    VICTORY_PIPELINE_SLOW = '0'; VICTORY_SLOT_EVICT = '1'; VICTORY_ALLOCATOR_TRIM = '1'
    VICTORY_BUDGET_PACK = '1'
}

# The user's own settings (the F1 menu's file), applied over the baseline, as launch.rs does.
# An empty value unsets the variable; `VICTORY_MENU_*` are the launcher's own and are not passed.
$settingsFile = Join-Path $PSScriptRoot '..\victory-settings.txt'
$menu = @{}
if (Test-Path $settingsFile) {
    foreach ($line in Get-Content $settingsFile) {
        $t = $line.Trim()
        if ($t -eq '' -or $t.StartsWith('#')) { continue }
        $i = $t.IndexOf('=')
        if ($i -lt 1) { continue }
        $k = $t.Substring(0, $i); $v = $t.Substring($i + 1)
        if ($k.StartsWith('VICTORY_MENU_')) { $menu[$k] = $v; continue }
        $settings[$k] = $v
    }
}

# What launch.rs derives from the F1 menu.
$console  = if ($menu['VICTORY_MENU_CONSOLE'] -eq 'series-s') { 'series-s' } else { 'series-x' }
$res      = switch ($menu['VICTORY_MENU_RES']) { '1080to1440' { '1080to1440' } '4k' { '4k' } default { '1440' } }
$sRes     = switch ($menu['VICTORY_MENU_S_RES']) { '1080' { '1080' } '720' { '720' } '626' { '626' } '540' { '540' } '360' { '360' } default { '540' } }
$dlss     = switch ($menu['VICTORY_MENU_DLSS']) { 'off' { 'off' } 'dlaa' { 'dlaa' } 'quality' { 'quality' } 'balanced' { 'balanced' } 'performance' { 'performance' } 'ultraperformance' { 'ultraperformance' } default { 'quality' } }
$fpsWanted = 1000
if ($menu['VICTORY_MENU_FPS'] -match '^\d+$') { $n = [int]$menu['VICTORY_MENU_FPS']; if ($n -ge 1 -and $n -le 1000) { $fpsWanted = $n } }

$settings['VICTORY_MENU_PRESET']  = if ($menu['VICTORY_MENU_PRESET']) { $menu['VICTORY_MENU_PRESET'] } else { 'balanced-rtx' }
$settings['VICTORY_MENU_CONSOLE'] = $console
$settings['VICTORY_MENU_RES']     = $res
$settings['VICTORY_MENU_S_RES']   = $sRes
if ($console -eq 'series-x') {
    if ($res -eq '1440') { $settings['VICTORY_NATIVE_1440P'] = '1' }
    elseif ($res -eq '1080to1440') { $settings['VICTORY_RENDER_1080P'] = '1' }
}
if ($dlss -ne 'off') {
    $sl = Join-Path $env:LOCALAPPDATA 'VIctory\nvidia-sdk\Streamline\bin\x64'
    if (Test-Path $sl) {
        $settings['VICTORY_DLSS'] = '1'
        $settings['VICTORY_DLSS_MODE'] = $dlss
        $settings['VICTORY_STREAMLINE_DIR'] = $sl
    }
}
if ($fpsWanted -ge 1000) {
    $settings['VICTORY_FRAME_INTERVAL_MS'] = '0'
    $settings['VICTORY_TITLE_FPS'] = '59'
} else {
    $settings['VICTORY_FRAME_INTERVAL_MS'] = '{0:F3}' -f (1000.0 / $fpsWanted)
}

if ($Safe) {
    $settings.Remove('VICTORY_UNDER_WIDE')
    $settings.Remove('VICTORY_LAND_ECHO')
}
if ($RayTracing) { $settings['VICTORY_BVH_BUILDER'] = '1' }
foreach ($k in $More.Keys) { $settings[$k] = $More[$k] }

$victory = Join-Path $PSScriptRoot "..\target\$Build\victory.exe"
if (-not (Test-Path $victory)) { Write-Host "No $victory. Build it first (README.md)."; exit 1 }
if (-not (Test-Path $Exe)) { Write-Host "No $Exe."; exit 1 }
# (Other settings left over in this window go; where your files are stays.)
$paths = 'VICTORY_CONFIG', 'VICTORY_GAME_DIR', 'VICTORY_CACHE_DIR', 'VICTORY_DATA_DIR'
Get-ChildItem Env:VICTORY_* | Where-Object { $_.Name -notin $paths } | ForEach-Object { Remove-Item "Env:$($_.Name)" }
foreach ($k in $settings.Keys) {
    if ($settings[$k] -eq '') { Remove-Item "Env:$k" -ErrorAction SilentlyContinue }
    else { Set-Item "Env:$k" $settings[$k] }
}
$Exe = (Resolve-Path $Exe).Path
Push-Location (Join-Path $PSScriptRoot '..')   # victory.toml is looked for here
try { & $victory run $Exe --console $console --execute } finally { Pop-Location }
exit $LASTEXITCODE
