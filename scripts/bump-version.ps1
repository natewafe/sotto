# Set the Sotto version everywhere it is read, so the files never disagree.
#
#   powershell -ExecutionPolicy Bypass -File scripts\bump-version.ps1 0.11.0
#   powershell -ExecutionPolicy Bypass -File scripts\bump-version.ps1          (just checks)
#
# Files: package.json, src-tauri\tauri.conf.json, src-tauri\Cargo.toml and the
# "handy" entry in src-tauri\Cargo.lock. With no argument it only checks that
# they match and exits 1 if not. A release tag must be v<this version>.
param([string]$Version)
$ErrorActionPreference = 'Stop'
$repo = Split-Path -Parent $PSScriptRoot
$pkg = Join-Path $repo 'package.json'
$conf = Join-Path $repo 'src-tauri\tauri.conf.json'
$cargo = Join-Path $repo 'src-tauri\Cargo.toml'
$lock = Join-Path $repo 'src-tauri\Cargo.lock'

$verRe = '\d+\.\d+\.\d+(-[0-9A-Za-z.]+)?'
# (file, regex whose group 1 is everything before the version, group 3 after)
$targets = @(
  @{ File = $pkg;   Re = '(?m)^(\s*"version":\s*")(' + $verRe + ')(")' },
  @{ File = $conf;  Re = '(?m)^(\s*"version":\s*")(' + $verRe + ')(")' },
  @{ File = $cargo; Re = '(?m)\A([\s\S]*?\nversion\s*=\s*")(' + $verRe + ')(")' },
  @{ File = $lock;  Re = '(\[\[package\]\]\r?\nname = "handy"\r?\nversion = ")(' + $verRe + ')(")' }
)

function Read-Version($t) {
  $m = [regex]::Match([IO.File]::ReadAllText($t.File), $t.Re)
  if (-not $m.Success) { throw "No version found in $($t.File)" }
  return $m.Groups[2].Value
}

if (-not $Version) {
  $found = $targets | ForEach-Object { [pscustomobject]@{ File = $_.File; Version = Read-Version $_ } }
  $found | Format-Table -AutoSize | Out-String | Write-Host
  if (($found.Version | Sort-Object -Unique).Count -ne 1) { Write-Host 'Versions disagree.' -ForegroundColor Red; exit 1 }
  Write-Host "All files say $($found[0].Version)."
  exit 0
}

if ($Version -notmatch ('^' + $verRe + '$')) { throw "Not a version like 1.2.3: $Version" }
foreach ($t in $targets) {
  $text = [IO.File]::ReadAllText($t.File)
  $new = [regex]::Replace($text, $t.Re, { param($m) $m.Groups[1].Value + $Version + $m.Groups[$m.Groups.Count - 1].Value }, 1)
  if ($new -ne $text) { [IO.File]::WriteAllText($t.File, $new, (New-Object Text.UTF8Encoding $false)) }
  Write-Host ("{0,-10} {1}" -f $Version, $t.File)
}
& $PSCommandPath   # re-check
