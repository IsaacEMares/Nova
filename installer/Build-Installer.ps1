# Build a per-user MSI from a versioned Windows binary and guide.
# Keep the product code stable for a release. Assign a new one in package.js
# when increasing ProductVersion. The upgrade code identifies the Nova family.
param([string]$BinaryPath)
$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
if (-not $BinaryPath) { $BinaryPath = Join-Path $root 'Nova.exe' }
$binary = Get-Item -LiteralPath $BinaryPath
if ($binary.VersionInfo.ProductVersion -ne '0.4.2') { throw 'This installer requires Nova.exe version 0.4.2' }
$stage = Join-Path $PSScriptRoot ('build-' + [guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Path $stage | Out-Null
Push-Location -LiteralPath $stage
try {
    Copy-Item -LiteralPath $binary.FullName -Destination 'Nova.exe'
    Copy-Item -LiteralPath (Join-Path $root 'README.md') -Destination 'README.md'
    makecab.exe /F (Join-Path $PSScriptRoot 'nova.ddf') *> cabinet.log
    if ($LASTEXITCODE) { throw "Cabinet failed. See $stage\cabinet.log" }
    $packageCode = [guid]::NewGuid().ToString('B').ToUpperInvariant()
    cscript.exe //nologo (Join-Path $PSScriptRoot 'package.js') $packageCode
    if ($LASTEXITCODE) { throw 'Failed to build Nova.msi' }
    Get-Item -LiteralPath 'Nova.msi'
} finally {
    Pop-Location
}



