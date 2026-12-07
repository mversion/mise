# Publish the public builds as a GitHub release (github.com/mversion/mise).
#
#   powershell -File scripts\build-windows.ps1 -Public
#   powershell -File scripts\build-android.ps1 -Release -Public
#   powershell -File scripts\publish-github.ps1 -Notes "What changed"
#
# Uploads everything in dist-windows\public and dist-android\public: the
# installer, the APK and their latest-windows.json / latest-android.json.
# Public copies of Mise check
# https://github.com/mversion/mise/releases/latest/download/latest-<platform>.json,
# so every release carries both platforms (an older build if only one was
# rebuilt). The repository has to be public for those links to work.

param([string]$Notes = '')
$ErrorActionPreference = 'Stop'

$app = Resolve-Path "$PSScriptRoot\.."
$files = @()
$versions = @()

$win = Join-Path $app 'dist-windows\public'
if (Test-Path (Join-Path $win 'latest-windows.json')) {
  $meta = Get-Content (Join-Path $win 'latest-windows.json') -Raw | ConvertFrom-Json
  $files += Join-Path $win 'latest-windows.json'
  $files += Join-Path $win "mise-setup-$($meta.version).exe"
  $versions += $meta.version
}
$android = Join-Path $app 'dist-android\public'
if (Test-Path (Join-Path $android 'latest-android.json')) {
  $meta = Get-Content (Join-Path $android 'latest-android.json') -Raw | ConvertFrom-Json
  $files += Join-Path $android 'latest-android.json'
  $files += Join-Path $android $meta.file
  $versions += $meta.version_name
}
if (-not $files) { throw 'Nothing to publish: build with -Public first.' }
foreach ($f in $files) { if (-not (Test-Path $f)) { throw "Missing $f" } }

$version = $versions | Sort-Object { [version]$_ } | Select-Object -Last 1
$tag = "v$version"
$body = @"
$Notes

**Windows:** download ``mise-setup-*.exe`` and run it (installs for you, no admin needed).
**Android:** download ``mise-*.apk`` on the phone and open it (allow installing from your browser when asked).

After that Mise updates itself. To sync between devices, open **Sync** in the app and pair them over your Wi-Fi.
"@
$notesFile = Join-Path $env:TEMP 'mise-release-notes.md'
[IO.File]::WriteAllText($notesFile, $body.Trim())
gh release create $tag --repo mversion/mise --title "Mise $version" --notes-file $notesFile @files
if ($LASTEXITCODE -ne 0) { throw 'gh release create failed' }
Remove-Item $notesFile
Write-Host "Published $tag"
