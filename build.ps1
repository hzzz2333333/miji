$ErrorActionPreference = 'Stop'

$root = Split-Path -Parent $MyInvocation.MyCommand.Path
Set-Location $root
$env:PATH = "$env:USERPROFILE\.cargo\bin;$env:PATH"

cargo build --release --manifest-path src-tauri\Cargo.toml
if ($LASTEXITCODE -ne 0) { throw "cargo build failed" }

New-Item -ItemType Directory -Force -Path (Join-Path $root 'dist') | Out-Null
Copy-Item (Join-Path $root 'src-tauri\target\release\miji.exe') (Join-Path $root 'dist\MiJi.exe') -Force
Write-Host ("OK -> " + (Join-Path $root 'dist\MiJi.exe'))
