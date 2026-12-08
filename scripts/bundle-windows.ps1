# Build the Windows package: target/Grubcraft-Windows.zip, holding a
# Grubcraft folder with grubcraft.exe, grubcraft.pdb and "Read me.txt".
# The exe embeds the game data, models and sounds, so it needs no other files.
# Run from anywhere on Windows: ./scripts/bundle-windows.ps1
$ErrorActionPreference = 'Stop'
Set-Location (Join-Path $PSScriptRoot '..')

# The C runtime goes inside the exe (+crt-static). Without it the game needs
# Microsoft's Visual C++ Redistributable (VCRUNTIME140.dll): GitHub's runners
# have it, so CI passed, but a Windows PC without it refuses to start the
# game at all (December 2026). --target keeps the flag off build scripts and
# proc-macros. Added to RUSTFLAGS, not set in .cargo/config.toml, because
# CI's RUSTFLAGS would override the config file.
$target = 'x86_64-pc-windows-msvc'
$rustflags = $env:RUSTFLAGS
try {
    $env:RUSTFLAGS = "$rustflags -C target-feature=+crt-static".Trim()
    cargo build --release -p gc_game --target $target
    if ($LASTEXITCODE -ne 0) { throw 'cargo build failed' }
} finally {
    # Later cargo runs in the same terminal keep their own flags.
    $env:RUSTFLAGS = $rustflags
}
$out = "target/$target/release"
python scripts/check-windows-imports.py "$out/grubcraft.exe"
if ($LASTEXITCODE -ne 0) { throw 'grubcraft.exe needs DLLs a plain Windows PC lacks' }

$stage = 'target/windows-package'
$dir = Join-Path $stage 'Grubcraft'
if (Test-Path $stage) { Remove-Item -Recurse -Force $stage }
New-Item -ItemType Directory -Path $dir | Out-Null

Copy-Item "$out/grubcraft.exe" $dir
# The pdb lets a crash report name the functions on the player's machine.
Copy-Item "$out/grubcraft.pdb" $dir
# Notepad on older Windows wants CRLF line endings.
$text = (Get-Content 'packaging/readme-windows.txt') -join "`r`n"
Set-Content -Path (Join-Path $dir 'Read me.txt') -Value $text -Encoding UTF8

$zip = 'target/Grubcraft-Windows.zip'
if (Test-Path $zip) { Remove-Item -Force $zip }
# Zipping the folder itself keeps "Grubcraft/" as the top level of the zip.
Compress-Archive -Path $dir -DestinationPath $zip
Write-Host "Built $zip"
