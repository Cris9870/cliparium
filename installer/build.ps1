# Builds the app and its installer: target\release\Cliparium-Setup.exe
# Needs NSIS 3. Run it from PowerShell (not Git Bash: OpenSSL needs the Windows Perl).
param([string]$Makensis)
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot
$candidates = @(
    $Makensis
    (Get-Command makensis -ErrorAction SilentlyContinue).Source
    "${env:ProgramFiles(x86)}\NSIS\makensis.exe"
) + @(Get-ChildItem "$env:LOCALAPPDATA\tauri\NSIS*\makensis.exe" -ErrorAction SilentlyContinue | ForEach-Object FullName)
$nsis = $candidates | Where-Object { $_ -and (Test-Path $_) } | Select-Object -First 1
if (-not $nsis) { throw 'Falta NSIS 3 (makensis.exe). Indica su ruta con -Makensis.' }

Push-Location $root
try {
    # Error messages inside the exe name source files; without this they would show the
    # folders, and so the user name, of whoever builds it.
    $cargoHome = if ($env:CARGO_HOME) { $env:CARGO_HOME } else { "$env:USERPROFILE\.cargo" }
    $flags = "['--remap-path-prefix=$cargoHome=cargo', '--remap-path-prefix=$root=cliparium']"
    cargo build --release --locked --config "target.x86_64-pc-windows-msvc.rustflags=$flags"
    if ($LASTEXITCODE) { throw 'La compilacion ha fallado.' }
    $version = (Select-String -Path Cargo.toml -Pattern '^version = "(.+)"').Matches[0].Groups[1].Value
    $output = "$root\target\release\Cliparium-Setup.exe"
    & $nsis /V2 /INPUTCHARSET UTF8 "/DVERSION=$version" "/DEXE=$root\target\release\cliparium.exe" "/DOUTPUT=$output" installer\cliparium.nsi
    if ($LASTEXITCODE) { throw 'El instalador ha fallado.' }
    Get-Item $output | Select-Object FullName, Length
} finally { Pop-Location }
