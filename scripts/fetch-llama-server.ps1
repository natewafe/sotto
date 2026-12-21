# Puts llama.cpp's llama-server into src-tauri/resources/llama/ so the build
# ships it inside the app (local AI cleanup, see managers/llm_server.rs).
#
# Pinned release and checksum; nothing is run from the download until the
# SHA-256 matches. Only the files llama-server needs are copied (22 files,
# about 57 MB): the Vulkan backend plus every CPU variant, so a computer
# without a usable graphics card falls back to the processor.
#
# Usage (from the repo root):  powershell -File scripts/fetch-llama-server.ps1
# A build without this folder still works; AI cleanup then says it is not
# included in this copy.

$ErrorActionPreference = 'Stop'

$Tag = 'b13492'
$Asset = "llama-$Tag-bin-win-vulkan-x64.zip"
$Url = "https://github.com/ggml-org/llama.cpp/releases/download/$Tag/$Asset"
$Sha256 = '9c198f78a3b2c2ec118690dcc85ec54fb82e98022f91d4514fbfbcae71670a81'

$Root = Split-Path -Parent $PSScriptRoot
$Dest = Join-Path $Root 'src-tauri\resources\llama'
$Work = Join-Path ([System.IO.Path]::GetTempPath()) "sotto-llama-$Tag"
$Zip = Join-Path $Work $Asset

$Needed = @(
  'llama-server.exe', 'llama-server-impl.dll', 'llama-common.dll', 'llama.dll',
  'mtmd.dll', 'ggml.dll', 'ggml-base.dll', 'ggml-vulkan.dll', 'libomp.dll',
  'LICENSE-LLVM-OpenMP'
)

New-Item -ItemType Directory -Force $Work | Out-Null
if (-not (Test-Path $Zip) -or (Get-FileHash $Zip -Algorithm SHA256).Hash.ToLower() -ne $Sha256) {
  Write-Host "Downloading $Url"
  Invoke-WebRequest -Uri $Url -OutFile $Zip -UseBasicParsing
}
$Actual = (Get-FileHash $Zip -Algorithm SHA256).Hash.ToLower()
if ($Actual -ne $Sha256) {
  Remove-Item $Zip -Force
  throw "Checksum mismatch for $Asset (got $Actual). Nothing was installed."
}

$Unpacked = Join-Path $Work 'unpacked'
if (Test-Path $Unpacked) { Remove-Item $Unpacked -Recurse -Force }
Expand-Archive -Path $Zip -DestinationPath $Unpacked

if (Test-Path $Dest) { Remove-Item $Dest -Recurse -Force }
New-Item -ItemType Directory -Force $Dest | Out-Null
$Files = @($Needed) + @(Get-ChildItem $Unpacked -Filter 'ggml-cpu-*.dll' | ForEach-Object Name)
foreach ($File in $Files) {
  Copy-Item (Join-Path $Unpacked $File) (Join-Path $Dest $File)
}
Set-Content -Path (Join-Path $Dest 'VERSION.txt') -Value "llama.cpp $Tag ($Asset, sha256 $Sha256)" -Encoding utf8
Write-Host "llama-server $Tag ready in $Dest ($($Files.Count) files)"
