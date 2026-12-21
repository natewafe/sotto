# Small checks used by build-student.ps1. Kept apart so
# scripts\build-student.test.ps1 can run them without building anything.

# Where the student build may put its files. Returns the full path, or throws.
# The default is a folder of its own; the repo's own src-tauri\target is refused,
# because the owner's normal build (and his running handy.exe) lives there.
function Resolve-StudentTargetDir {
  param([string]$Requested, [Parameter(Mandatory = $true)][string]$RepoRoot, [string]$Default = '')
  # The default is a short folder of its own. Nathan's machine has C:\b; a
  # GitHub runner does not, so it falls back to a short folder under TEMP.
  if (-not $Default) {
    $Default = if (Test-Path 'C:\b') { 'C:\b\target-stu' } else { Join-Path ([System.IO.Path]::GetTempPath()) 'sotto-target' }
  }
  $dir = if ($Requested) { $Requested } else { $Default }
  $full = [System.IO.Path]::GetFullPath($dir).TrimEnd('\')
  $tauriDir = [System.IO.Path]::GetFullPath((Join-Path $RepoRoot 'src-tauri')).TrimEnd('\')
  if ($full -eq $tauriDir -or $full.StartsWith($tauriDir + '\', [System.StringComparison]::OrdinalIgnoreCase)) {
    throw "CARGO_TARGET_DIR is '$full', inside the source folder. That is where the normal Handy build goes and it would be overwritten. Use a separate folder such as C:\b\target-stu."
  }
  return $full
}

# Reads the generated installer script and checks what ships. Returns a list of
# problems (empty = fine). $RequiredFiles are names that must be installed next
# to the app; each must have a File line whose source exists and is not empty.
function Test-InstallerScript {
  param(
    [Parameter(Mandatory = $true)][string]$NsiText,
    [Parameter(Mandatory = $true)][string[]]$RequiredFiles,
    [string]$ProductName = 'Sotto',
    [string]$BundleId = 'com.nathan.sotto',
    [string]$MainBinary = 'sotto'
  )
  $problems = @()
  if ($NsiText -notmatch ('!define PRODUCTNAME "{0}"' -f [regex]::Escape($ProductName))) { $problems += "PRODUCTNAME is not '$ProductName'" }
  if ($NsiText -notmatch ('!define BUNDLEID "{0}"' -f [regex]::Escape($BundleId))) { $problems += "BUNDLEID is not '$BundleId'" }
  if ($NsiText -notmatch ('!define MAINBINARYNAME "{0}"' -f [regex]::Escape($MainBinary))) { $problems += "MAINBINARYNAME is not '$MainBinary' (the installer could close a real handy.exe)" }
  # File /a "/oname=<dest>" "<source path>"
  $listed = @{}
  foreach ($m in [regex]::Matches($NsiText, 'File\s+(?:/a\s+)?"/oname=(?<dest>[^"]+)"\s+"(?<src>[^"]+)"')) {
    $listed[$m.Groups['dest'].Value] = $m.Groups['src'].Value
  }
  # Handy's own picture files (resources\handy.png, resources\tray_idle.png, ...)
  # must not ship: the student set lives in resources\student.
  foreach ($dest in $listed.Keys) {
    if ($dest -match '^resources\\[^\\]+\.png$') { $problems += "Handy artwork is in the installer: $dest" }
  }
  foreach ($name in $RequiredFiles) {
    if (-not $listed.ContainsKey($name)) { $problems += "not listed in the installer: $name"; continue }
    $src = $listed[$name]
    if (-not (Test-Path -LiteralPath $src)) { $problems += "listed but missing on disk: $name ($src)"; continue }
    if ((Get-Item -LiteralPath $src).Length -le 0) { $problems += "listed but empty: $name ($src)" }
  }
  return $problems
}

# Looks in a built student frontend folder for Handy's logo drawings. Returns
# the files that still hold one (empty = fine). The marker is the first stroke
# of the Handy text logo and of the mascot.
function Test-StudentBundle {
  param([Parameter(Mandatory = $true)][string]$Folder)
  $markers = @('M160.305 286.202', 'M78.705 163.974', 'M79.831 164.022')
  $found = @()
  foreach ($file in Get-ChildItem -LiteralPath $Folder -Recurse -File -Include '*.js', '*.html') {
    $text = Get-Content -LiteralPath $file.FullName -Raw
    foreach ($marker in $markers) {
      if ($text.Contains($marker)) { $found += "$($file.Name) holds Handy's logo drawing"; break }
    }
  }
  return $found
}
