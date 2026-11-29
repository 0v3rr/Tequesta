param(
    [switch]$IncludeDeps
)

$ErrorActionPreference = "Stop"
$RepoRoot = Resolve-Path (Join-Path $PSScriptRoot "..")
Push-Location $RepoRoot
try {
    Write-Host "Building victory runtime and Tequesta launcher..." -ForegroundColor Cyan
    cargo build --release -p victory -p tequesta-launcher

    $DistRoot = Join-Path $RepoRoot "dist"
    $StageDir = Join-Path $DistRoot "Tequesta-win64"
    $ZipPath  = Join-Path $DistRoot "Tequesta-win64.zip"

    if (Test-Path $StageDir) { Remove-Item $StageDir -Recurse -Force }
    if (Test-Path $ZipPath)  { Remove-Item $ZipPath -Force }
    New-Item -ItemType Directory -Path (Join-Path $StageDir "deps") -Force | Out-Null

    Copy-Item "target\release\Tequesta.exe" (Join-Path $StageDir "Tequesta.exe") -Force
    Copy-Item "target\release\victory.exe"  (Join-Path $StageDir "tequesta-runtime.exe") -Force
    if (Test-Path "LICENSE") {
        Copy-Item "LICENSE" (Join-Path $StageDir "LICENSE") -Force
    }

    if ($IncludeDeps) {
        $sl = "nvidia-sdk\Streamline\bin\x64"
        if (Test-Path $sl) {
            New-Item -ItemType Directory -Path (Join-Path $StageDir "deps\streamline") -Force | Out-Null
            Copy-Item "$sl\*.dll" (Join-Path $StageDir "deps\streamline") -Force
        }
        $fx = "amd-sdk\FidelityFX\bin"
        if (Test-Path $fx) {
            New-Item -ItemType Directory -Path (Join-Path $StageDir "deps\fidelityfx") -Force | Out-Null
            Copy-Item "$fx\amd_fidelityfx*.dll" (Join-Path $StageDir "deps\fidelityfx") -Force
        }
    }

    Compress-Archive -Path "$StageDir\*" -DestinationPath $ZipPath -Force
    Write-Host "Release ready: $ZipPath" -ForegroundColor Green
} finally {
    Pop-Location
}
