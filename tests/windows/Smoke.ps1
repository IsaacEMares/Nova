# Run from PowerShell with the Rust and MinGW toolchain used for the editor.
# The input hooks are compiled only into an isolated test executable.
$ErrorActionPreference = 'Stop'
$root = (Resolve-Path "$PSScriptRoot\..\..").Path
$base = Join-Path ([IO.Path]::GetTempPath()) ('nova-smoke-' + [guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Path $base | Out-Null
Write-Output "Test projects and captures are in $base"
Copy-Item -LiteralPath "$root\src" -Destination $base -Recurse
Copy-Item -LiteralPath "$root\Cargo.lock","$root\harbor.scene" -Destination $base
$manifest = (Get-Content "$root\Cargo.toml" -Raw).Replace('studio"', 'nova_probe"')
Set-Content "$base\Cargo.toml" -Value $manifest -Encoding utf8
$hooks = @{}
foreach ($case in 'stepping','switchyard') {
    $text = Get-Content "$PSScriptRoot\$case.rs.in" -Raw
    $hooks[$case] = $text.Substring($text.IndexOf('{'))
}
$hook = 'fn raw_input_hook(&mut self,ctx:&Context,r:&mut RawInput){if std::env::args().any(|s|s=="--step-test")' + $hooks.stepping + 'else' + $hooks.switchyard + '}'
$ui = Get-Content "$base\src\viewport.rs" -Raw
$target = 'impl eframe::App for App {'
if (!$ui.Contains($target)) {throw 'Update the viewport hook location'}
Set-Content "$base\src\viewport.rs" -Value ($ui.Replace($target, $target + $hook)) -Encoding utf8
$package = Get-Content "$base\src\package.rs" -Raw
Set-Content "$base\src\package.rs" -Value ($package.Replace('fn export_game_at(', 'pub fn export_game_at(')) -Encoding utf8
$build = if ($env:CARGO_TARGET_DIR) {[IO.Path]::GetFullPath($env:CARGO_TARGET_DIR)} else {"$base\target"}
cargo build --release --locked --manifest-path "$base\Cargo.toml" --target-dir $build --bin nova_probe
if ($LASTEXITCODE) { throw 'Could not compile test editor' }

function Invoke-NovaTrial([string]$Exe, [string[]]$Flags) {
    $proc = Start-Process -FilePath $Exe -WorkingDirectory $base -ArgumentList $Flags -WindowStyle Hidden -PassThru
    if (!$proc.WaitForExit(45000)) { throw "Test timed out in $base" }
    $log = [IO.Path]::ChangeExtension($Exe, '.log')
    if (Test-Path -LiteralPath $log) {throw (Get-Content -LiteralPath $log -Raw)}
    if ($proc.ExitCode) { throw "Test exited with $($proc.ExitCode)" }
}
foreach ($case in 'stepping','switchyard') {
    $dir = New-Item -ItemType Directory -Path "$base\$case"
    Copy-Item -LiteralPath "$build\release\nova_probe.exe","$root\Nova.exe" -Destination $dir.FullName
    $flags = @('--relay')
    if ($case -eq 'stepping') { $flags += '--step-test' }
    Invoke-NovaTrial "$dir\nova_probe.exe" $flags
    Get-Content -LiteralPath "$dir\nova_probe.done"
}
Invoke-NovaTrial "$base\switchyard\Exports\Switchyard.exe" @('--snapshot','Switchyard.png')
Get-Item -LiteralPath "$base\Switchyard.png" | Select-Object FullName,Length
