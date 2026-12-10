# Build the Windows package: target/Grubcraft-Windows.zip, holding a
# Grubcraft folder with grubcraft.exe, grubcraft.pdb, Microsoft's DXC shader
# compiler (dxcompiler.dll, dxil.dll) and "Read me.txt". The exe embeds the
# game data, models and sounds.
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
# Microsoft's DXC shader compiler beside the exe: Direct3D 12 builds the
# game's pipelines with it in seconds, where the built-in FXC left the window
# black for two minutes (December 2026). Pinned by version and checksum.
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
# Only shown: if DXC will not load on a PC, the game still has Vulkan and
# then Direct3D 12 with FXC (gc_render::backend_order).
python scripts/check-windows-imports.py (Join-Path $dir 'dxcompiler.dll')
$global:LASTEXITCODE = 0
# Its licence files go with it (CREDITS.md).
New-Item -ItemType Directory -Path (Join-Path $dir 'licences/dxc') | Out-Null
Get-ChildItem $dxc -File | Where-Object Name -NotLike '*.zip' | Copy-Item -Destination (Join-Path $dir 'licences/dxc')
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
