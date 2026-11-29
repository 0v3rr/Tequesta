$version = "0.1.2"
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
    $ZipPath  = Join-Path $DistRoot "Tequesta-$version-portable.zip"

    if (Test-Path $StageDir) { Remove-Item $StageDir -Recurse -Force }
    if (Test-Path $ZipPath)  { Remove-Item $ZipPath -Force }
    New-Item -ItemType Directory -Path (Join-Path $StageDir "deps") -Force | Out-Null

    Copy-Item "target\release\Tequesta.exe" (Join-Path $StageDir "Tequesta.exe") -Force
    Copy-Item "target\release\victory.exe"  (Join-Path $StageDir "tequesta-runtime.exe") -Force
    if (Test-Path "LICENSE") {
        Copy-Item "LICENSE" (Join-Path $StageDir "LICENSE") -Force
    }
    if (Test-Path "bindings.ini") {
        Copy-Item "bindings.ini" (Join-Path $StageDir "bindings.ini") -Force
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
    Write-Host "Portable zip ready: $ZipPath" -ForegroundColor Green

    $iscc = @(
        "${env:ProgramFiles(x86)}\Inno Setup 6\ISCC.exe",
        "$env:ProgramFiles\Inno Setup 6\ISCC.exe",
        "$env:LOCALAPPDATA\Programs\Inno Setup 6\ISCC.exe"
    ) | Where-Object { Test-Path $_ } | Select-Object -First 1

    if ($iscc) {
        Write-Host "Building Windows installer (.exe)..." -ForegroundColor Cyan
        & $iscc (Join-Path $PSScriptRoot "tequesta-installer.iss")
        if ($LASTEXITCODE -ne 0) { throw "ISCC failed with exit code $LASTEXITCODE" }
        Write-Host "Installer ready in $DistRoot" -ForegroundColor Green
    } else {
        Write-Warning "Inno Setup (ISCC.exe) not found; skipping .exe installer."
    }
} finally {
    Pop-Location
}
