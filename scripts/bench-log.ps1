param(
    [Parameter(Mandatory = $true, Position = 0)]
    [string]$LogA,
    [Parameter(Position = 1)]
    [string]$LogB,
    [int]$MinDraws = 500
)

function Parse-RuntimeLog {
    param([string]$Path, [int]$MinDraws)
    if (-not (Test-Path $Path)) { throw "Fichier introuvable : $Path" }

    $fps = @(); $frameMs = @(); $prepMs = @(); $copiesMs = @(); $gpuMs = @(); $landMs = @()
    $gpuBusy = @(); $heapSyncMs = @(); $submitMs = @(); $refreshesMs = @()
    $p50 = @(); $p95 = @(); $p99 = @()
    $heldBack = 0; $refusedLimit = 0; $oomWarns = 0

    $inGame = $false
    foreach ($line in [System.IO.File]::ReadLines((Resolve-Path $Path).Path)) {
        if ($line -match '(\d+\.\d+) fps, (\d+\.\d+) ms/frame \((\d+\.\d+) preparing: copies (\d+\.\d+) ms .*?; (\d+\.\d+) on the GPU; (\d+\.\d+) copying back.*?\), (\d+) draws/frame') {
            $draws = [int]$Matches[7]
            if ($draws -ge $MinDraws) {
                $inGame = $true
                $fps     += [double]$Matches[1]
                $frameMs += [double]$Matches[2]
                $prepMs  += [double]$Matches[3]
                $copiesMs += [double]$Matches[4]
                $gpuMs   += [double]$Matches[5]
                $landMs  += [double]$Matches[6]
            } else {
                $inGame = $false
            }
            continue
        }
        if ($line -match 'refused by an explicit byte limit' -and $line -match '(\d+) refused by an explicit byte limit') {
            $refusedLimit += [int]$Matches[1]
        }
        if ($line -match '(\d+) held back for room') {
            $heldBack += [int]$Matches[1]
        }
        if ($line -match '0x8007000E|out of VRAM|DXGI_ERROR_DEVICE_REMOVED') {
            $oomWarns++
        }
        if (-not $inGame) { continue }

        if ($line -match 'frame times: \d+ frames, median (\d+\.\d+) ms, p95 (\d+\.\d+), p99 (\d+\.\d+)') {
            $p50 += [double]$Matches[1]; $p95 += [double]$Matches[2]; $p99 += [double]$Matches[3]
        } elseif ($line -match 'the card about (\d+)% busy') {
            $gpuBusy += [double]$Matches[1]
        } elseif ($line -match 'descriptor records the title copied.*?(\d+\.\d+) ms \((\d+\.\d+) ms waited for\)') {
            $heapSyncMs += [double]$Matches[1]
        } elseif ($line -match 'preparing per frame, the submitting thread: (\d+\.\d+) ms in its submissions:.*?refreshes (\d+\.\d+) in') {
            $submitMs += [double]$Matches[1]; $refreshesMs += [double]$Matches[2]
        }
    }

    function Avg($arr) {
        if ($arr.Count -eq 0) { return 0.0 }
        return [math]::Round(($arr | Measure-Object -Average).Average, 2)
    }

    [pscustomobject]@{
        File         = (Split-Path $Path -Leaf)
        Samples      = $fps.Count
        FPS          = Avg $fps
        FrameMs      = Avg $frameMs
        MedianMs     = Avg $p50
        P95Ms        = Avg $p95
        P99Ms        = Avg $p99
        GpuBusyPct   = Avg $gpuBusy
        PreparingMs  = Avg $prepMs
        SubmitMs     = Avg $submitMs
        RefreshesMs  = Avg $refreshesMs
        CopiesMs     = Avg $copiesMs
        HeapSyncMs   = Avg $heapSyncMs
        GpuWaitMs    = Avg $gpuMs
        LandMs       = Avg $landMs
        HeldBackTex  = $heldBack
        RefusedTex   = $refusedLimit
        VramOomWarns = $oomWarns
    }
}

$a = Parse-RuntimeLog -Path $LogA -MinDraws $MinDraws
if (-not $LogB) {
    $a | Format-List
    exit 0
}

$b = Parse-RuntimeLog -Path $LogB -MinDraws $MinDraws
$metrics = @("Samples","FPS","FrameMs","MedianMs","P95Ms","P99Ms","GpuBusyPct","PreparingMs","SubmitMs","RefreshesMs","CopiesMs","HeapSyncMs","GpuWaitMs","LandMs","HeldBackTex","RefusedTex","VramOomWarns")

$rows = foreach ($m in $metrics) {
    $va = $a.$m; $vb = $b.$m
    $delta = if ($m -eq "Samples") { "" } else {
        $d = [math]::Round(($vb - $va), 2)
        if ($d -gt 0) { "+$d" } else { "$d" }
    }
    [pscustomobject]@{ Metric = $m; Baseline_A = $va; Test_B = $vb; Delta = $delta }
}

Write-Host "A: $($a.File)  vs  B: $($b.File)`n"
$rows | Format-Table -AutoSize