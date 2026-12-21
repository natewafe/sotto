# Build the Sotto student installer (Windows, NSIS, unsigned).
#
#   powershell -ExecutionPolicy Bypass -File scripts\build-student.ps1
#
# Safe to run from your everyday terminal: the student settings are turned on
# for this script only and put back at the end (even if the build fails), so a
# later normal build in the same window is NOT a student build.
#
# Build files go to a folder of their own (default <TEMP>\sotto-target; keep it
# SHORT, Windows paths over 260 characters break). To pick another:
#   $env:CARGO_TARGET_DIR = 'C:\somewhere\short'
# The script refuses any folder inside src-tauri, where the normal build lives.
#
# What it does, in order:
#   1. checks the tools are there and stops with a clear message if not
#   2. finds the Microsoft C++ runtime folders with vswhere (same way CI does)
#      and sets HANDY_VC_REDIST_DIRS so build.rs copies the runtime DLLs in
#   3. turns on the student edition (SOTTO_STUDENT_EDITION for Rust,
#      VITE_STUDENT_EDITION for the frontend)
#   4. runs `tauri build` with src-tauri\tauri.student.conf.json (the student
#      frontend goes to dist-student, not the normal dist)
#   5. reads the installer script tauri just generated and checks the app's
#      DLLs, the name and the identifier are in it; prints the installer path,
#      size and SHA-256
#
# Signed updates: when TAURI_SIGNING_PRIVATE_KEY (and its password) are set, as
# they are in the release workflow, the build also writes the signed update
# package next to the installer. Without them the build still works and just
# skips that file (a normal local build needs no key).
#
# Extra Tauri config (JSON text or a file path) can be merged on top with
# -ExtraConfig. scripts\prove-update.ps1 uses it for its local update test.
param([string[]]$ExtraConfig = @())
$ErrorActionPreference = 'Stop'
$repo = Split-Path -Parent $PSScriptRoot
$tauriDir = Join-Path $repo 'src-tauri'
$started = Get-Date
. (Join-Path $PSScriptRoot 'build-student-lib.ps1')

function Fail($msg) { throw $msg }

# Everything this script sets, so it can be put back.
$touched = 'SOTTO_STUDENT_EDITION', 'VITE_STUDENT_EDITION', 'HANDY_VC_REDIST_DIRS', 'CARGO_TARGET_DIR', 'RUSTFLAGS'
$saved = @{}
foreach ($n in $touched) { $saved[$n] = [Environment]::GetEnvironmentVariable($n, 'Process') }
$savedLocation = Get-Location
$failed = $false

try {
  # ---- 1. tools ------------------------------------------------------------
  foreach ($tool in 'bun', 'cargo', 'cmake') {
    if (-not (Get-Command $tool -ErrorAction SilentlyContinue)) { Fail "'$tool' is not on PATH. See BUILD.md." }
  }
  if (-not $env:VULKAN_SDK -or -not (Test-Path $env:VULKAN_SDK)) {
    Fail 'VULKAN_SDK is not set (install the LunarG Vulkan SDK and open a new terminal). See BUILD.md.'
  }
  $env:CARGO_TARGET_DIR = Resolve-StudentTargetDir -Requested $env:CARGO_TARGET_DIR -RepoRoot $repo
  $targetDir = $env:CARGO_TARGET_DIR
  Write-Host "CARGO_TARGET_DIR = $targetDir"

  # ---- 2. Microsoft C++ runtime (copied from build.yml in the CI workflow) --
  $vswhere = "${env:ProgramFiles(x86)}\Microsoft Visual Studio\Installer\vswhere.exe"
  if (-not (Test-Path $vswhere)) { Fail "vswhere.exe not found at $vswhere (install Visual Studio Build Tools 2022 with the C++ workload)." }
  $vsRoot = & $vswhere -latest -products * -property installationPath
  if (-not $vsRoot) { Fail 'vswhere found no Visual Studio installation.' }
  $versionFile = Join-Path $vsRoot 'VC\Auxiliary\Build\Microsoft.VCRedistVersion.default.txt'
  if (-not (Test-Path $versionFile)) { Fail "VC redist version file not found: $versionFile" }
  $redistVersion = (Get-Content $versionFile).Trim()
  $archDir = Join-Path $vsRoot "VC\Redist\MSVC\$redistVersion\x64"
  if (-not (Test-Path $archDir)) { Fail "VC++ redist folder not found: $archDir" }
  $crt = Get-ChildItem $archDir -Directory -Filter 'Microsoft.VC*.CRT' | Sort-Object Name | Select-Object -Last 1
  if (-not $crt -or -not (Test-Path (Join-Path $crt.FullName 'msvcp140.dll'))) { Fail "VC++ CRT folder missing or incomplete under $archDir" }
  $omp = Get-ChildItem $archDir -Directory -Filter 'Microsoft.VC*.OpenMP' | Sort-Object Name | Select-Object -Last 1
  if (-not $omp -or -not (Test-Path (Join-Path $omp.FullName 'vcomp140.dll'))) { Fail "VC++ OpenMP folder missing or incomplete under $archDir" }
  $env:HANDY_VC_REDIST_DIRS = "$($crt.FullName);$($omp.FullName)"
  Write-Host "HANDY_VC_REDIST_DIRS = $env:HANDY_VC_REDIST_DIRS"

  # Rust writes the build machine's folder names (your Windows user name, the
  # cargo folder) into the program for error messages. Replace them with neutral
  # names. This removes most of them from sotto.exe (933 -> 149 in a test); the C++ DLLs
  # (ggml, transcribe) still carry some, which needs a fix in their own build. Later
  # --remap-path-prefix wins. Paths with spaces would break this line.
  $cargoHome = if ($env:CARGO_HOME) { $env:CARGO_HOME } else { Join-Path $env:USERPROFILE '.cargo' }
  $rustupHome = if ($env:RUSTUP_HOME) { $env:RUSTUP_HOME } else { Join-Path $env:USERPROFILE '.rustup' }
  $env:RUSTFLAGS = (@($env:RUSTFLAGS,
    "--remap-path-prefix=$($env:USERPROFILE)=user",
    "--remap-path-prefix=$cargoHome=cargo",
    "--remap-path-prefix=$rustupHome=rustup",
    "--remap-path-prefix=$repo=src") | Where-Object { $_ }) -join ' '

  # ---- 3. student edition (undone in `finally`) ----------------------------
  $env:SOTTO_STUDENT_EDITION = '1'
  $env:VITE_STUDENT_EDITION = '1'

  # ---- 4. build ------------------------------------------------------------
  Set-Location $repo
  # llama-server (local AI cleanup) ships inside the installer. The fetch script
  # checks a pinned SHA-256, and does nothing slow if the files are already there.
  if (-not (Test-Path (Join-Path $tauriDir 'resources\llama\llama-server.exe'))) {
    Write-Host 'llama-server is missing; fetching the pinned release...'
    & (Join-Path $PSScriptRoot 'fetch-llama-server.ps1')
    if (-not (Test-Path (Join-Path $tauriDir 'resources\llama\llama-server.exe'))) { Fail 'llama-server is still missing after the fetch.' }
  }
  if (-not (Test-Path (Join-Path $repo 'node_modules'))) {
    bun install --frozen-lockfile
    if ($LASTEXITCODE -ne 0) { Fail "bun install failed (exit $LASTEXITCODE)" }
  }
  $configArgs = @('--config', 'src-tauri/tauri.student.conf.json')
  $signing = [bool]($env:TAURI_SIGNING_PRIVATE_KEY -or $env:TAURI_SIGNING_PRIVATE_KEY_PATH)
  if (-not $signing) {
    Write-Host 'No TAURI_SIGNING_PRIVATE_KEY: building the installer without the signed update package.'
    # A file, not inline JSON: Windows PowerShell 5.1 strips the quotes from
    # JSON passed to a native program, and tauri then refuses it.
    $noUpdater = Join-Path $targetDir 'sotto-no-updater.conf.json'
    Set-Content -Path $noUpdater -Value '{"bundle":{"createUpdaterArtifacts":false}}' -Encoding ascii
    $configArgs += @('--config', $noUpdater)
  }
  foreach ($extra in $ExtraConfig) { $configArgs += @('--config', $extra) }
  bun run tauri build @configArgs
  if ($LASTEXITCODE -ne 0) { Fail "tauri build failed (exit $LASTEXITCODE)" }

  # ---- 5. checks and report ------------------------------------------------
  # The installer script tauri generated THIS run is what ships, so that is what
  # is checked (not the reusable transcribe-libs staging folder, which can hold
  # files from older builds).
  $nsi = Get-ChildItem (Join-Path $targetDir 'release\nsis') -Recurse -Filter 'installer.nsi' -ErrorAction SilentlyContinue |
    Where-Object { $_.LastWriteTime -ge $started } | Select-Object -First 1
  if (-not $nsi) { Fail 'No installer.nsi was generated by this run (an old one may be left over).' }
  $required = @('msvcp140.dll', 'vcruntime140.dll', 'vcomp140.dll', 'transcribe.dll', 'ggml.dll', 'ggml-base.dll', 'ggml-vulkan.dll')
  # Local AI cleanup: llama-server and every DLL it loads.
  $required += 'llama-server.exe', 'llama-server-impl.dll', 'llama-common.dll', 'llama.dll', 'mtmd.dll', 'ggml.dll', 'ggml-base.dll', 'ggml-vulkan.dll', 'libomp.dll' | ForEach-Object { "resources\llama\$_" }
  $nsiText = Get-Content $nsi.FullName -Raw
  $problems = @(Test-InstallerScript -NsiText $nsiText -RequiredFiles $required)
  $problems += @(Test-StudentBundle -Folder (Join-Path $repo 'dist-student'))
  if (-not [regex]::IsMatch($nsiText, 'oname=ggml-cpu-[^"]+\.dll')) { $problems += 'no ggml-cpu-*.dll in the installer' }
  if ($problems.Count) { Fail ("The installer would not be right:`n  - " + ($problems -join "`n  - ")) }

  $installers = Get-ChildItem (Join-Path $targetDir 'release\bundle\nsis') -Filter '*.exe' |
    Where-Object { $_.LastWriteTime -ge $started } | Sort-Object LastWriteTime -Descending
  if (-not $installers) { Fail 'No installer .exe was written by this run.' }
  $installer = $installers[0]
  if ($signing -and -not (Test-Path ($installer.FullName + '.sig'))) { Fail "The signed update file $($installer.Name).sig was not written." }
  $hash = (Get-FileHash $installer.FullName -Algorithm SHA256).Hash
  $elapsed = (Get-Date) - $started
  Write-Host ''
  Write-Host "Installer : $($installer.FullName)"
  Write-Host ("Size      : {0:N1} MB ({1} bytes)" -f ($installer.Length / 1MB), $installer.Length)
  Write-Host "SHA-256   : $hash"
  Write-Host ("Build time: {0:hh\:mm\:ss}" -f $elapsed)
  Write-Host 'Share the SHA-256 with students so they can check the file (scripts\hash-installer.ps1).'
}
catch {
  Write-Host "BUILD STOPPED: $($_.Exception.Message)" -ForegroundColor Red
  $failed = $true
}
finally {
  # Put the terminal back the way it was: no student flags, same folder.
  foreach ($n in $touched) { [Environment]::SetEnvironmentVariable($n, $saved[$n], 'Process') }
  Set-Location $savedLocation
}
if ($failed) { exit 1 }
