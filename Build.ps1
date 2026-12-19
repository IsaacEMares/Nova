param([switch]$Package)
$ErrorActionPreference = 'Stop'
$work = [IO.Path]::GetFullPath((Join-Path $PSScriptRoot '..\..\work'))
$oldPath=$env:PATH
$oldCargo=$env:CARGO_HOME
$oldRustup=$env:RUSTUP_HOME
$oldTarget=$env:CARGO_TARGET_DIR
Push-Location -LiteralPath $PSScriptRoot
try {
    if ((Test-Path "$work\cargo\bin\cargo.exe") -and (Test-Path "$work\mingw64\bin\as.exe")) {
        $env:CARGO_HOME="$work\cargo"
        $env:RUSTUP_HOME="$work\rustup"
        $env:CARGO_TARGET_DIR="$work\target"
        $env:PATH="$work\cargo\bin;$work\mingw64\bin;$work\rustup\toolchains\stable-x86_64-pc-windows-gnu\lib\rustlib\x86_64-pc-windows-gnu\bin\self-contained;$oldPath"
    }
    cargo test --release --locked
    if ($LASTEXITCODE) {throw 'Tests failed'}
    $folder=if($env:CARGO_TARGET_DIR){$env:CARGO_TARGET_DIR}else{'target'}
    if ($Package) {
        if (-not (rustc -vV | Select-String 'host: x86_64-pc-windows-gnu')) {
            throw 'Packaging requires the x86_64-pc-windows-gnu toolchain'
        }
        $object=Join-Path (Resolve-Path $folder).Path 'Nova-resources.o'
        windres.exe --preprocessor=node --preprocessor-arg=installer/read-resource.cjs -i Nova.rc -O coff -o $object
        if ($LASTEXITCODE) {throw 'Resource compilation failed'}
        cargo rustc --release --locked --bin studio -- -C "link-arg=$object"
        if ($LASTEXITCODE) {throw 'Build failed'}
        & "$PSScriptRoot\installer\Build-Installer.ps1" -BinaryPath "$folder\release\studio.exe"
    } else {
        cargo build --release --locked --bin studio
        if ($LASTEXITCODE) {throw 'Build failed'}
        Get-Item "$folder\release\studio.exe"
    }
} finally {
    Pop-Location
    $env:PATH=$oldPath
    $env:CARGO_HOME=$oldCargo
    $env:RUSTUP_HOME=$oldRustup
    $env:CARGO_TARGET_DIR=$oldTarget
}
