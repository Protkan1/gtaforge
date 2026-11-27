<#
.SYNOPSIS
  Publishes the C# RpfEngine as a self-contained single-file exe and places it
  where Tauri expects its sidecar (externalBin): src-tauri/binaries/RpfEngine-<triple>.exe

.PARAMETER Configuration
  Release (default) or Debug.
#>
param(
    [ValidateSet('Release', 'Debug')]
    [string]$Configuration = 'Release'
)

$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
$project = Join-Path $root 'engine\RpfEngine\RpfEngine.csproj'
$publishDir = Join-Path $root 'target\engine-publish'
$binDir = Join-Path $root 'apps\desktop\src-tauri\binaries'

$triple = (& rustc -vV | Select-String '^host: (.+)$').Matches[0].Groups[1].Value
if (-not $triple) { throw 'Could not determine Rust host triple (is rustc on PATH?)' }

Write-Host "Publishing RpfEngine ($Configuration, win-x64) ..."
& dotnet publish $project -c $Configuration -r win-x64 --self-contained true `
    -p:PublishSingleFile=true -o $publishDir --nologo
if ($LASTEXITCODE -ne 0) { throw "dotnet publish failed ($LASTEXITCODE)" }

New-Item -ItemType Directory -Force $binDir | Out-Null
$dest = Join-Path $binDir "RpfEngine-$triple.exe"
Copy-Item (Join-Path $publishDir 'RpfEngine.exe') $dest -Force
$size = [math]::Round((Get-Item $dest).Length / 1MB, 1)
Write-Host "Sidecar ready: $dest ($size MB)"
