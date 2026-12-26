# Build the Windows package: target/Grubcraft-Windows.zip, holding a
# Grubcraft folder with grubcraft.exe, grubcraft.pdb, Microsoft's DXC shader
# compiler (dxcompiler.dll, dxil.dll), the art files (art) and "Read me.txt".
# The exe embeds the game data and sounds.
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
$updates = $env:GRUBCRAFT_UPDATES
try {
    $env:RUSTFLAGS = "$rustflags -C target-feature=+crt-static".Trim()
    # The zip players download updates itself (gc_game/src/updater.rs): a
    # published version (a v* tag) to the next one, any other build to the
    # newest build of main. Development builds never do. The update rehearsal
    # sets its own.
    if (-not $updates) {
        $env:GRUBCRAFT_UPDATES = if ("$env:GITHUB_REF".StartsWith('refs/tags/')) { 'versions' } else { 'latest' }
    }
    # Look for the art files beside the exe only (crates/gc_art/src/files.rs).
    $env:GRUBCRAFT_BUNDLED = '1'
    cargo build --release -p gc_game --target $target
    if ($LASTEXITCODE -ne 0) { throw 'cargo build failed' }
} finally {
    # Later cargo runs in the same terminal keep their own flags.
    $env:RUSTFLAGS = $rustflags
    $env:GRUBCRAFT_UPDATES = $updates
    $env:GRUBCRAFT_BUNDLED = $null
}
$out = "target/$target/release"
python scripts/check-windows-imports.py "$out/grubcraft.exe"
if ($LASTEXITCODE -ne 0) { throw 'grubcraft.exe needs DLLs a plain Windows PC lacks' }

$stage = 'target/windows-package'
$dir = Join-Path $stage 'Grubcraft'
if (Test-Path $stage) { Remove-Item -Recurse -Force $stage }
New-Item -ItemType Directory -Path $dir | Out-Null

Copy-Item "$out/grubcraft.exe" $dir
# Microsoft's DXC shader compiler beside the exe, for Direct3D 12 (wgpu's
# built-in FXC is far slower: docs/10-architecture.md, Windows). Pinned by
# version and checksum.
$dxcZip = 'target/dxc_2025_05_24.zip'
if (-not (Test-Path $dxcZip)) {
    Invoke-WebRequest 'https://github.com/microsoft/DirectXShaderCompiler/releases/download/v1.8.2505/dxc_2025_05_24.zip' -OutFile $dxcZip
}
if ((Get-FileHash $dxcZip -Algorithm SHA256).Hash -ne '81380F3ECA156D902D6404FD6DF9F4B0886F576FF3E18B2CC10D3075FFC9D119') {
    Remove-Item $dxcZip
    throw 'the DXC download does not match its checksum'
}
$dxc = 'target/dxc'
if (Test-Path $dxc) { Remove-Item -Recurse -Force $dxc }
Expand-Archive $dxcZip -DestinationPath $dxc
Copy-Item "$dxc/bin/x64/dxcompiler.dll", "$dxc/bin/x64/dxil.dll" $dir
# Its licence files go with it (CREDITS.md).
New-Item -ItemType Directory -Path (Join-Path $dir 'licences/dxc') | Out-Null
Get-ChildItem $dxc -File | Copy-Item -Destination (Join-Path $dir 'licences/dxc')
# The pdb lets a crash report name the functions on the player's machine.
Copy-Item "$out/grubcraft.pdb" $dir
# Notepad on older Windows wants CRLF line endings.
$text = (Get-Content 'packaging/readme-windows.txt') -join "`r`n"
Set-Content -Path (Join-Path $dir 'Read me.txt') -Value $text -Encoding UTF8

$zip = 'target/Grubcraft-Windows.zip'
if (Test-Path $zip) { Remove-Item -Force $zip }
# What an update downloads: the same less its art files, which the updater
# leaves where they are (gc_platform/src/update.rs).
$small = 'target/Grubcraft-Windows-without-art.zip'
if (Test-Path $small) { Remove-Item -Force $small }
python scripts/art-files.py fetch
if ($LASTEXITCODE -ne 0) { throw 'the art files could not be fetched' }
if ((Get-Item assets/art.list).Length -gt 0) {
    Compress-Archive -Path $dir -DestinationPath $small
    Copy-Item -Recurse assets/art (Join-Path $dir 'art')
}
# Zipping the folder itself keeps "Grubcraft/" as the top level of the zip.
Compress-Archive -Path $dir -DestinationPath $zip
Write-Host "Built $zip"
