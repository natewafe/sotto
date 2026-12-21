# Proves in-app updating end to end on this machine, without publishing anything.
#
#   powershell -ExecutionPolicy Bypass -File scripts\prove-update.ps1 -Stage build
#       builds app A (0.11.0) and app B (0.11.1) with a TEST update address and a
#       throwaway signing key, and writes latest.json for B.
#   powershell -ExecutionPolicy Bypass -File scripts\prove-update.ps1 -Stage serve
#       serves latest.json and B's installer on http://127.0.0.1:$Port (Ctrl+C to stop).
#
# The test address is NOT in any release config. It is merged in only here, as a
# --config on the command line, and it needs the insecure-transport switch that
# the release workflow refuses to build with (release.yml checks for it). The
# test key is a throwaway made under -Work; it is not the real update key.
param(
  [ValidateSet('build', 'serve')][string]$Stage = 'build',
  [string]$Work = (Join-Path $env:TEMP 'sotto-update-test'),
  [int]$Port = 18765,
  [string[]]$Which = @('A', 'B'),
  [string]$VersionA = '0.11.0',
  [string]$VersionB = '0.11.1'
)
$ErrorActionPreference = 'Stop'
if (-not $env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR = Join-Path $env:TEMP 'sotto-target-update' }
$env:CARGO_BUILD_JOBS = '6'
$repo = Split-Path -Parent $PSScriptRoot
New-Item -ItemType Directory -Force $Work | Out-Null
$keyFile = Join-Path $Work 'test.key'
$keyPass = 'sotto-test-only'
$outA = Join-Path $Work 'A'; $outB = Join-Path $Work 'B'; $serve = Join-Path $Work 'serve'

if ($Stage -eq 'serve') {
  Set-Location $serve
  Write-Host "Serving $serve on http://127.0.0.1:$Port (loopback only)"
  python -I -m http.server $Port --bind 127.0.0.1
  exit
}

# ---- throwaway key ------------------------------------------------------------
if (-not (Test-Path $keyFile)) {
  Push-Location $repo
  bunx tauri signer generate -w $keyFile -p $keyPass --ci | Out-Null
  Pop-Location
}
$pub = (Get-Content -Raw "$keyFile.pub").Trim()

function New-Overlay($version, $path) {
  $o = [ordered]@{
    version = $version
    plugins = [ordered]@{ updater = [ordered]@{
      pubkey = $pub
      endpoints = @("http://127.0.0.1:$Port/latest.json")
      dangerousInsecureTransportProtocol = $true
      windows = @{ installMode = 'passive' }
    } }
    bundle = @{ createUpdaterArtifacts = $true }
  }
  [IO.File]::WriteAllText($path, ($o | ConvertTo-Json -Depth 6), (New-Object Text.UTF8Encoding $false))
}

$env:TAURI_SIGNING_PRIVATE_KEY = (Get-Content -Raw $keyFile).Trim()
$env:TAURI_SIGNING_PRIVATE_KEY_PASSWORD = $keyPass
foreach ($pair in @(@('A', $VersionA, $outA), @('B', $VersionB, $outB))) {
  if ($Which -notcontains $pair[0]) { continue }
  $ver = $pair[1]; $out = $pair[2]
  New-Item -ItemType Directory -Force $out | Out-Null
  $overlay = Join-Path $Work "overlay-$ver.json"
  New-Overlay $ver $overlay
  Write-Host "`n===== building $ver ====="
  & (Join-Path $PSScriptRoot 'build-student.ps1') -ExtraConfig $overlay
  if ($LASTEXITCODE -ne 0) { throw "build of $ver failed" }
  $dir = Join-Path $env:CARGO_TARGET_DIR 'release\bundle\nsis'
  $exe = Get-ChildItem $dir -Filter "*_${ver}_*-setup.exe" | Sort-Object LastWriteTime -Descending | Select-Object -First 1
  if (-not $exe) { throw "no installer for $ver in $dir" }
  Copy-Item $exe.FullName $out -Force
  Copy-Item "$($exe.FullName).sig" $out -Force
}

# ---- latest.json for B ----------------------------------------------------------
New-Item -ItemType Directory -Force $serve | Out-Null
$bExe = Get-ChildItem $outB -Filter '*-setup.exe' | Select-Object -First 1
Copy-Item $bExe.FullName $serve -Force
$manifest = [ordered]@{
  version = $VersionB
  notes = 'local test'
  pub_date = (Get-Date).ToUniversalTime().ToString('yyyy-MM-ddTHH:mm:ssZ')
  platforms = [ordered]@{ 'windows-x86_64' = [ordered]@{
    signature = (Get-Content -Raw "$($bExe.FullName).sig").Trim()
    url = "http://127.0.0.1:$Port/$($bExe.Name)"
  } }
}
[IO.File]::WriteAllText((Join-Path $serve 'latest.json'), ($manifest | ConvertTo-Json -Depth 6), (New-Object Text.UTF8Encoding $false))
Write-Host "`nDone. A: $outA   B: $outB   serve folder: $serve"
