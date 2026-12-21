# Builds latest.json and SHA256SUMS.txt for a release from the finished files.
#   pwsh scripts/ci/make-release-files.ps1 -Version 0.11.0 -Dir <folder with the assets>
#
# The folder must hold, under these fixed names (so download links never change):
#   Sotto-windows-x64-setup.exe        + .sig   (the installer, also the update)
#   Sotto-mac-apple-silicon.dmg        Sotto-mac-apple-silicon.app.tar.gz + .sig
#   Sotto-mac-intel.dmg                Sotto-mac-intel.app.tar.gz + .sig
# `.sig` files are the signatures Tauri wrote with the update key. Writes
# latest.json (what installed copies of Sotto read) and SHA256SUMS.txt next to them.
param(
  [Parameter(Mandatory = $true)][string]$Version,
  [Parameter(Mandatory = $true)][string]$Dir,
  [string]$Repo = 'natewafe/sotto'
)
$ErrorActionPreference = 'Stop'
if ($Version -notmatch '^\d+\.\d+\.\d+(-[0-9A-Za-z.]+)?$') { throw "Not a version: $Version" }
$base = "https://github.com/$Repo/releases/download/v$Version"

# platform key -> the file that is downloaded when updating
$platforms = [ordered]@{
  'windows-x86_64'  = 'Sotto-windows-x64-setup.exe'
  'darwin-aarch64'  = 'Sotto-mac-apple-silicon.app.tar.gz'
  'darwin-x86_64'   = 'Sotto-mac-intel.app.tar.gz'
}
$downloads = @('Sotto-windows-x64-setup.exe', 'Sotto-mac-apple-silicon.dmg', 'Sotto-mac-intel.dmg')

$entries = [ordered]@{}
foreach ($key in $platforms.Keys) {
  $file = $platforms[$key]
  $path = Join-Path $Dir $file
  $sigPath = "$path.sig"
  if (-not (Test-Path $path)) { throw "Missing $file in $Dir" }
  if (-not (Test-Path $sigPath)) { throw "Missing $file.sig in $Dir" }
  $sig = (Get-Content -Raw $sigPath).Trim()
  if ($sig.Length -lt 40) { throw "$file.sig looks empty" }
  $entries[$key] = [ordered]@{ signature = $sig; url = "$base/$file" }
}
foreach ($f in $downloads) { if (-not (Test-Path (Join-Path $Dir $f))) { throw "Missing $f in $Dir" } }

$manifest = [ordered]@{
  version   = $Version
  notes     = "Sotto $Version. Full list of changes: https://github.com/$Repo/releases/tag/v$Version"
  pub_date  = (Get-Date).ToUniversalTime().ToString('yyyy-MM-ddTHH:mm:ssZ')
  platforms = $entries
}
$json = $manifest | ConvertTo-Json -Depth 6
[IO.File]::WriteAllText((Join-Path $Dir 'latest.json'), $json + "`n", (New-Object Text.UTF8Encoding $false))

# SHA256SUMS.txt: every file people can download (not the .sig files, which
# are tiny and only read by the app).
$lines = Get-ChildItem $Dir -File | Where-Object { $_.Name -ne 'SHA256SUMS.txt' -and $_.Extension -ne '.sig' } |
  Sort-Object Name | ForEach-Object { '{0}  {1}' -f (Get-FileHash $_.FullName -Algorithm SHA256).Hash.ToLower(), $_.Name }
[IO.File]::WriteAllText((Join-Path $Dir 'SHA256SUMS.txt'), (($lines -join "`n") + "`n"), (New-Object Text.UTF8Encoding $false))
Write-Host "latest.json for v$Version and SHA256SUMS.txt written to $Dir"
$lines | ForEach-Object { Write-Host "  $_" }
