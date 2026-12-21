# Print the SHA-256 of an installer so students can compare it with the one published with the download.
#   powershell -ExecutionPolicy Bypass -File scripts\hash-installer.ps1 -Path .\Sotto_0.10.3_x64-setup.exe
param([Parameter(Mandatory = $true)][string]$Path)
$ErrorActionPreference = 'Stop'
if (-not (Test-Path $Path)) { throw "File not found: $Path" }
$h = Get-FileHash -Path $Path -Algorithm SHA256
Write-Host "File   : $($h.Path)"
Write-Host "SHA-256: $($h.Hash)"
