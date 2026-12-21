# Smoke test for the Windows installer, run on a clean GitHub Windows runner.
#   pwsh scripts/ci/smoke-windows.ps1 -Installer <Sotto-setup.exe> -OutDir <folder>
# Installs silently the way a person would, checks what landed, starts Sotto,
# checks it is still alive after 20 seconds with no crash in its log, then
# uninstalls silently and checks nothing but user data is left. Exits 1 on any
# failure. Screenshot, log and a report go to -OutDir.
param(
  [Parameter(Mandatory = $true)][string]$Installer,
  [Parameter(Mandatory = $true)][string]$OutDir,
  [int]$AliveSeconds = 20
)
$ErrorActionPreference = 'Continue'
New-Item -ItemType Directory -Force $OutDir | Out-Null
$report = Join-Path $OutDir 'smoke.txt'
$script:failures = New-Object System.Collections.Generic.List[string]
function Note($m) { Write-Host "== $m"; Add-Content -Path $report -Value "== $m" }
function Bad($m) { Write-Host "FAIL: $m" -ForegroundColor Red; Add-Content -Path $report -Value "FAIL: $m"; $script:failures.Add($m) }

$installDir = Join-Path $env:LOCALAPPDATA 'Sotto'
if (Test-Path $installDir) { Bad "install folder already exists before the test: $installDir" }

# ---- 1. silent install ------------------------------------------------------
Note "installing $Installer with /S"
$p = Start-Process -FilePath $Installer -ArgumentList '/S' -Wait -PassThru
if ($p.ExitCode -ne 0) { Bad "installer exit code $($p.ExitCode)" }

# ---- 2. what landed ---------------------------------------------------------
$exe = Join-Path $installDir 'sotto.exe'
$expected = @(
  'sotto.exe', 'uninstall.exe',
  'msvcp140.dll', 'vcruntime140.dll', 'vcomp140.dll',
  'transcribe.dll', 'ggml.dll', 'ggml-base.dll', 'ggml-vulkan.dll',
  'LICENSE.txt', 'THIRD-PARTY-NOTICES.txt',
  'resources\llama\llama-server.exe', 'resources\llama\llama-server-impl.dll',
  'resources\llama\llama-common.dll', 'resources\llama\llama.dll',
  'resources\llama\mtmd.dll', 'resources\llama\ggml.dll',
  'resources\llama\ggml-base.dll', 'resources\llama\ggml-vulkan.dll',
  'resources\llama\libomp.dll',
  'resources\models\silero-vad-v6.2-F32.gguf'
)
foreach ($rel in $expected) {
  $f = Join-Path $installDir $rel
  if (-not (Test-Path -LiteralPath $f)) { Bad "missing after install: $rel" }
  elseif ((Get-Item -LiteralPath $f).Length -le 0) { Bad "empty file after install: $rel" }
}
if (-not (Get-ChildItem $installDir -Filter 'ggml-cpu-*.dll' -ErrorAction SilentlyContinue)) { Bad 'no ggml-cpu-*.dll after install' }
Get-ChildItem $installDir -Recurse -File | Select-Object @{n = 'file'; e = { $_.FullName.Substring($installDir.Length + 1) } }, Length |
  Format-Table -AutoSize | Out-String -Width 200 | Set-Content (Join-Path $OutDir 'installed-files.txt')

$startMenu = Join-Path $env:APPDATA 'Microsoft\Windows\Start Menu\Programs'
$lnk = Get-ChildItem $startMenu -Recurse -Filter 'Sotto.lnk' -ErrorAction SilentlyContinue | Select-Object -First 1
if (-not $lnk) { Bad 'no Sotto shortcut in the Start menu' } else {
  $target = (New-Object -ComObject WScript.Shell).CreateShortcut($lnk.FullName).TargetPath
  Note "Start menu shortcut: $($lnk.FullName) -> $target"
  if ($target -ne $exe) { Bad "Start menu shortcut points to '$target', not '$exe'" }
}
$uninst = Get-ItemProperty 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\*' -ErrorAction SilentlyContinue | Where-Object { $_.DisplayName -eq 'Sotto' }
if (-not $uninst) { Bad 'Sotto is not listed in Apps & features (no uninstall entry)' } else { Note "Apps & features entry: Sotto $($uninst.DisplayVersion)" }

# ---- 3. launch --------------------------------------------------------------
$app = $null
if (Test-Path $exe) {
  Note 'launching'
  $app = Start-Process -FilePath $exe -PassThru -RedirectStandardOutput (Join-Path $OutDir 'stdout.log') -RedirectStandardError (Join-Path $OutDir 'stderr.log')
  $waited = 0
  while ($waited -lt $AliveSeconds) {
    Start-Sleep -Seconds 5; $waited += 5
    if ($app.HasExited) { Bad "Sotto exited after $waited s (exit code $($app.ExitCode))"; break }
  }
  if (-not $app.HasExited) { Note "still alive after $AliveSeconds s (pid $($app.Id))" }
  try {
    Add-Type -AssemblyName System.Windows.Forms, System.Drawing
    $b = [System.Windows.Forms.SystemInformation]::VirtualScreen
    $bmp = New-Object System.Drawing.Bitmap $b.Width, $b.Height
    $g = [System.Drawing.Graphics]::FromImage($bmp); $g.CopyFromScreen($b.Location, [System.Drawing.Point]::Empty, $b.Size)
    $bmp.Save((Join-Path $OutDir 'screen-after-launch.png')); $g.Dispose(); $bmp.Dispose()
  } catch { Note "screenshot failed: $($_.Exception.Message)" }
  # llama-server must not be running until AI cleanup is turned on.
  Get-Process -Name 'llama-server' -ErrorAction SilentlyContinue | ForEach-Object { Note "llama-server running (pid $($_.Id))" }
}

# ---- 4. the app's own log: no crash -----------------------------------------
Start-Sleep -Seconds 2
$logRoots = @((Join-Path $env:APPDATA 'com.nathan.sotto'), (Join-Path $env:LOCALAPPDATA 'com.nathan.sotto')) | Where-Object { Test-Path $_ }
$logFiles = @($logRoots | ForEach-Object { Get-ChildItem $_ -Recurse -Filter '*.log' -ErrorAction SilentlyContinue })
$logFiles += Get-ChildItem $OutDir -Filter '*.log' -ErrorAction SilentlyContinue
$logFiles | ForEach-Object { Copy-Item $_.FullName (Join-Path $OutDir ("app-" + $_.Name)) -Force -ErrorAction SilentlyContinue }
if (-not ($logFiles | Where-Object { $_.FullName -notlike "$OutDir*" })) { Note 'no app log file found (not an error by itself)' }
foreach ($lf in $logFiles) {
  $hit = Select-String -Path $lf.FullName -Pattern 'panicked at|PANIC|thread .* panicked|stack overflow|fatal runtime error' -ErrorAction SilentlyContinue | Select-Object -First 3
  foreach ($h in $hit) { Bad "crash text in $($lf.Name): $($h.Line)" }
}
if ($app -and -not $app.HasExited) {
  # Close it politely, then make sure it is gone.
  $null = $app.CloseMainWindow(); Start-Sleep -Seconds 3
  Get-Process -Name 'sotto' -ErrorAction SilentlyContinue | Where-Object { $_.Path -eq $exe } | Stop-Process -Force -ErrorAction SilentlyContinue
  Get-Process -Name 'llama-server' -ErrorAction SilentlyContinue | Where-Object { $_.Path -like "$installDir*" } | Stop-Process -Force -ErrorAction SilentlyContinue
  Start-Sleep -Seconds 2
}

# ---- 5. silent uninstall ----------------------------------------------------
Note 'uninstalling with /S'
$un = Join-Path $installDir 'uninstall.exe'
if (Test-Path $un) {
  Start-Process -FilePath $un -ArgumentList '/S' -Wait | Out-Null
  # The uninstaller hands off to a temporary copy of itself, so wait for it.
  $deadline = (Get-Date).AddSeconds(90)
  while ((Test-Path $installDir) -and (Get-Date) -lt $deadline) { Start-Sleep -Seconds 3 }
} else { Bad 'uninstall.exe is missing' }
if (Test-Path $installDir) {
  $left = Get-ChildItem $installDir -Recurse -ErrorAction SilentlyContinue | Select-Object -First 15 -ExpandProperty FullName
  Bad ("install folder still exists after uninstall: " + ($left -join '; '))
}
if (Get-ChildItem $startMenu -Recurse -Filter 'Sotto.lnk' -ErrorAction SilentlyContinue) { Bad 'Start menu shortcut is still there after uninstall' }
if (Get-ItemProperty 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\*' -ErrorAction SilentlyContinue | Where-Object { $_.DisplayName -eq 'Sotto' }) { Bad 'uninstall entry is still in the registry' }

if ($script:failures.Count) {
  Write-Host "`nSMOKE TEST FAILED ($($script:failures.Count)):" -ForegroundColor Red
  $script:failures | ForEach-Object { Write-Host " - $_" }
  exit 1
}
Write-Host "`nSMOKE TEST PASSED" -ForegroundColor Green
Add-Content -Path $report -Value 'PASSED'
