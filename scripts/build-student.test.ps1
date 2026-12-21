# Checks for build-student.ps1's helpers. Builds nothing.
#   powershell -ExecutionPolicy Bypass -File scripts\build-student.test.ps1
$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'build-student-lib.ps1')
$fails = 0
function Check($ok, $what) { if ($ok) { Write-Host "PASS  $what" } else { Write-Host "FAIL  $what"; $script:fails++ } }
function Throws($block) { try { & $block | Out-Null; return $false } catch { return $true } }

$repo = Join-Path $env:TEMP 'sotto-test-repo'

# -- target folder rules
Check (Throws { Resolve-StudentTargetDir -Requested (Join-Path $repo 'src-tauri\target') -RepoRoot $repo }) 'refuses <repo>\src-tauri\target'
Check (Throws { Resolve-StudentTargetDir -Requested (Join-Path $repo 'src-tauri') -RepoRoot $repo }) 'refuses <repo>\src-tauri'
Check (Throws { Resolve-StudentTargetDir -Requested (Join-Path $repo 'src-tauri\..\src-tauri\target') -RepoRoot $repo }) 'refuses a path that only looks different'
Check ((Resolve-StudentTargetDir -Requested 'C:\b\target-x' -RepoRoot $repo) -eq 'C:\b\target-x') 'accepts a separate folder'
Check ((Resolve-StudentTargetDir -Requested '' -RepoRoot $repo -Default 'C:\b\target-d') -eq 'C:\b\target-d') 'unset means the separate default'

# -- installer script checks
$dir = Join-Path $env:TEMP 'sotto-test-nsi'
New-Item -ItemType Directory -Force $dir | Out-Null
Set-Content (Join-Path $dir 'a.dll') 'x'
Set-Content (Join-Path $dir 'empty.dll') -Value '' -NoNewline
$good = @"
!define PRODUCTNAME "Sotto"
!define MAINBINARYNAME "sotto"
!define BUNDLEID "com.nathan.sotto"
    File /a "/oname=a.dll" "$dir\a.dll"
"@
Check ((Test-InstallerScript -NsiText $good -RequiredFiles @('a.dll')).Count -eq 0) 'a correct installer script passes'
Check ((Test-InstallerScript -NsiText $good -RequiredFiles @('b.dll')) -match 'not listed') 'a DLL missing from the script is caught'
$gone = $good -replace 'a\.dll"$', 'zzz.dll"'
Check ((Test-InstallerScript -NsiText ($good + "`n    File /a `"/oname=c.dll`" `"$dir\nope.dll`"") -RequiredFiles @('c.dll')) -match 'missing on disk') 'a listed DLL that is not on disk is caught'
Check ((Test-InstallerScript -NsiText ($good + "`n    File /a `"/oname=e.dll`" `"$dir\empty.dll`"") -RequiredFiles @('e.dll')) -match 'empty') 'an empty DLL is caught'
$handy = $good -replace 'MAINBINARYNAME "sotto"', 'MAINBINARYNAME "handy"'
Check ((Test-InstallerScript -NsiText $handy -RequiredFiles @('a.dll')) -match 'MAINBINARYNAME') 'main binary named handy is caught'
$badId = $good -replace 'com.nathan.sotto', 'com.pais.handy'
Check ((Test-InstallerScript -NsiText $badId -RequiredFiles @('a.dll')) -match 'BUNDLEID') 'the owner identifier is caught'
$withArt = $good + "`n    File /a `"/oname=resources\handy.png`" `"$dir\a.dll`""
Check ((Test-InstallerScript -NsiText $withArt -RequiredFiles @('a.dll')) -match 'Handy artwork') 'a Handy picture file in the installer is caught'
$studentArt = $good + "`n    File /a `"/oname=resources\student\tray_idle.png`" `"$dir\a.dll`""
Check ((Test-InstallerScript -NsiText $studentArt -RequiredFiles @('a.dll')).Count -eq 0) 'the student picture files are allowed'
$bundle = Join-Path $dir 'bundle'; New-Item -ItemType Directory -Path $bundle | Out-Null
Set-Content -LiteralPath (Join-Path $bundle 'main.js') -Value 'const a=1;'
Check ((Test-StudentBundle -Folder $bundle).Count -eq 0) 'a bundle without Handy logo drawings passes'
Set-Content -LiteralPath (Join-Path $bundle 'main.js') -Value 'd:"M160.305 286.202c-2.75"'
Check ((Test-StudentBundle -Folder $bundle) -match 'main.js') 'a bundle with the Handy text logo is caught'

# -- the script puts the terminal back (run it to a stop at step 1, in a child shell)
$script = Join-Path $PSScriptRoot 'build-student.ps1'
$realRepo = Split-Path -Parent $PSScriptRoot
$probe = "`$env:CARGO_TARGET_DIR='$($realRepo)\src-tauri\target'; `$before=(Get-Location).Path; & '$script' | Out-Null; " +
  "'{0}|{1}|{2}|{3}' -f `$env:SOTTO_STUDENT_EDITION, `$env:VITE_STUDENT_EDITION, ((Get-Location).Path -eq `$before), `$env:CARGO_TARGET_DIR"
$out = (powershell -NoProfile -ExecutionPolicy Bypass -Command $probe) | Select-Object -Last 1
Check ($out -like '||True|*') "after a stopped build the student flags are gone and the folder is unchanged ($out)"

Remove-Item -Recurse -Force $dir
if ($fails) { Write-Host "$fails FAILED"; exit 1 } else { Write-Host 'ALL PASSED' }
