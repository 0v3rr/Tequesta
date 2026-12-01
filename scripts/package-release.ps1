param(
    [string]$Version = "0.1.7",
    [switch]$IncludeDeps
)

$ErrorActionPreference = "Stop"
$RepoRoot = Resolve-Path (Join-Path $PSScriptRoot "..")
Push-Location $RepoRoot
try {
    if ($Version -like "*-dev") {
        $date = Get-Date -Format "yyyyMMdd"
        $sha = (git rev-parse --short HEAD 2>$null).Trim()
        if (-not $sha) { $sha = "nogit" }
        $BuildVersion = "$Version.$date.$sha"
    } else {
        $BuildVersion = $Version
    }

    Write-Host "Packaging Tequesta $BuildVersion..." -ForegroundColor Cyan
    $env:TEQUESTA_BUILD_VERSION =$BuildVersion
    cargo build --release -p victory -p tequesta-launcher

    $DistRoot = Join-Path $RepoRoot "dist"
    $StageDir = Join-Path $DistRoot "Tequesta-win64"
    $ZipPath  = Join-Path $DistRoot "Tequesta-$BuildVersion-portable.zip"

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

        # Microsoft's Direct3D 12 Agility SDK, when a local copy exists: the
        # runtime reads D3D12\D3D12Core.dll beside tequesta-runtime.exe. It is
        # never stored in the repository (docs/asset-policy.md, and
        # scripts/get-d3d12.ps1: Microsoft's licence travels beside the DLL);
        # a missing copy only leaves it out, and the launcher fetches it on
        # Windows 10.
        $d3d12 = @("target\release\D3D12", "target\diag\D3D12") |
            Where-Object { Test-Path (Join-Path $_ "D3D12Core.dll") } |
            Select-Object -First 1
        if ($d3d12) {
            New-Item -ItemType Directory -Path (Join-Path $StageDir "D3D12") -Force | Out-Null
            Copy-Item "$d3d12\D3D12Core.dll" (Join-Path $StageDir "D3D12") -Force
            $lic = Join-Path $d3d12 "microsoft-d3d12-license.txt"
            if (Test-Path $lic) {
                Copy-Item $lic (Join-Path $StageDir "D3D12") -Force
            }
            Write-Host "Included Microsoft's Direct3D 12 runtime (Agility SDK) from $d3d12"
        } else {
            Write-Host "No local D3D12\D3D12Core.dll; the launcher fetches it on Windows 10."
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
        & $iscc "/DMyAppVersion=$BuildVersion" (Join-Path $PSScriptRoot "tequesta-installer.iss")
        if ($LASTEXITCODE -ne 0) { throw "ISCC failed with exit code $LASTEXITCODE" }
        Write-Host "Installer ready: $DistRoot\Tequesta-Setup-$BuildVersion.exe" -ForegroundColor Green
    } else {
        Write-Warning "Inno Setup (ISCC.exe) not found; skipping .exe installer."
    }
} finally {
    Pop-Location
}
