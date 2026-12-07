# Build the Mise Windows installer (NSIS), and optionally offer it to the PCs.
#
#   powershell -File scripts\build-windows.ps1                      # installer only
#   powershell -File scripts\build-windows.ps1 -Install             # and install it here
#   powershell -File scripts\build-windows.ps1 -Publish [-Notes ""] # and publish the update
#
# Every build gets its own version from the UTC build time, as
# year.MMDD.HHmm (e.g. 2026.1129.905 = 29 Nov, 09:05 UTC), so a newer build
# always counts as an update. Each part stays under 65535, the Windows limit.
#
# Updates are signed with the key in %USERPROFILE%\.tauri\mise-updater
# (backed up to \\192.168.68.9\Backups\mise-updater-key). Never commit it.
# The public half is in tauri.conf.json (plugins.updater.pubkey); a build
# signed with another key won't install over this one.
#
# -Publish uploads mise-setup-<version>.exe and latest.json to the Mise server
# (https://recipes.mversion.com/app/windows/latest.json); the app shows an
# Update banner when the server has a higher version. A copy of each release
# also goes to \\192.168.68.9\Backups\mise-releases\windows.
#
# -Public builds the version for everyone else: no server, sync over Wi-Fi
# only, updates from GitHub. It goes to dist-windows\public as
# mise-setup-<version>.exe + latest-windows.json, for publish-github.ps1.
# Without -Public the build syncs with the household server.

param([switch]$Install, [switch]$Publish, [switch]$Public, [string]$Notes = '')
$ErrorActionPreference = 'Stop'
if ($Public -and $Publish) { throw '-Public builds go to GitHub with publish-github.ps1, not -Publish' }

$app = Resolve-Path "$PSScriptRoot\.."
$keyDir = Join-Path $env:USERPROFILE '.tauri\mise-updater'
if (-not (Test-Path "$keyDir\mise-updater.key")) {
  throw 'Updater key missing: restore it from \\192.168.68.9\Backups\mise-updater-key'
}

$env:PATH = "$env:USERPROFILE\.cargo\bin;$env:PATH"
# P: is a network share: keep Rust's build output on the local disk.
$env:CARGO_TARGET_DIR = Join-Path $env:LOCALAPPDATA 'mise-build\target-app'
$env:TAURI_SIGNING_PRIVATE_KEY = "$keyDir\mise-updater.key"
$env:TAURI_SIGNING_PRIVATE_KEY_PASSWORD = (Get-Content "$keyDir\password.txt" -Raw).Trim()
# The household server is built in; public builds have none.
if ($Public) { Remove-Item Env:MISE_SERVER -ErrorAction SilentlyContinue } else { $env:MISE_SERVER = 'https://recipes.mversion.com' }

$now = [DateTime]::UtcNow
$version = '{0}.{1}.{2}' -f $now.Year, ($now.Month * 100 + $now.Day), ($now.Hour * 100 + $now.Minute)
Write-Host "Mise $version$(if ($Public) { ' (public)' })"

# The version goes in through an extra config file, so tauri.conf.json stays as it is.
$tmp = Join-Path $env:TEMP 'mise-windows'
New-Item -ItemType Directory -Force $tmp | Out-Null
$extra = Join-Path $tmp 'version.json'
[IO.File]::WriteAllText($extra, (@{ version = $version } | ConvertTo-Json))

Push-Location $app
try {
  npx tauri build --config $extra
  if ($LASTEXITCODE -ne 0) { throw "tauri build failed ($LASTEXITCODE)" }
} finally {
  Pop-Location
  Remove-Item Env:TAURI_SIGNING_PRIVATE_KEY_PASSWORD
  Remove-Item Env:MISE_SERVER -ErrorAction SilentlyContinue
}

$bundle = Join-Path $env:CARGO_TARGET_DIR 'release\bundle\nsis'
$setup = Get-ChildItem $bundle -Filter "*_${version}_x64-setup.exe" | Select-Object -First 1
if (-not $setup) { throw "no installer for $version in $bundle" }
$sig = "$($setup.FullName).sig"
if (-not (Test-Path $sig)) { throw 'the installer was not signed' }

$out = Join-Path $app $(if ($Public) { 'dist-windows\public' } else { 'dist-windows' })
New-Item -ItemType Directory -Force $out | Out-Null
Copy-Item $setup.FullName (Join-Path $out 'Mise-setup.exe') -Force
Write-Host "Installer: $out\Mise-setup.exe"

if ($Public) {
  # Release files for GitHub (publish-github.ps1 uploads them).
  Get-ChildItem $out -Filter 'mise-setup-*.exe' | Remove-Item
  $file = "mise-setup-$version.exe"
  Copy-Item $setup.FullName (Join-Path $out $file) -Force
  $meta = [ordered]@{
    version   = $version
    notes     = $Notes
    pub_date  = $now.ToString('yyyy-MM-ddTHH:mm:ssZ')
    platforms = [ordered]@{
      'windows-x86_64' = [ordered]@{
        signature = (Get-Content $sig -Raw).Trim()
        url       = "https://github.com/mversion/mise/releases/latest/download/$file"
      }
    }
  }
  [IO.File]::WriteAllText((Join-Path $out 'latest-windows.json'), ($meta | ConvertTo-Json -Depth 5))
  Write-Host "Release files: $out\$file, latest-windows.json"
}

if ($Publish) {
  $file = "mise-setup-$version.exe"
  Copy-Item $setup.FullName (Join-Path $tmp $file) -Force
  $meta = [ordered]@{
    version   = $version
    notes     = $Notes
    pub_date  = $now.ToString('yyyy-MM-ddTHH:mm:ssZ')
    platforms = [ordered]@{
      'windows-x86_64' = [ordered]@{
        signature = (Get-Content $sig -Raw).Trim()
        url       = "https://recipes.mversion.com/app/windows/$file"
      }
    }
  }
  [IO.File]::WriteAllText((Join-Path $tmp 'latest.json'), ($meta | ConvertTo-Json -Depth 5))

  # Server: installer first, latest.json last, keep the newest 5 installers.
  $key = "$env:USERPROFILE\.ssh\id_ed25519_proxmox"
  $pve = 'root@192.168.68.11'
  $dir = '/mnt/docker-volumes/mise/app/windows'
  scp -q -i $key (Join-Path $tmp $file) (Join-Path $tmp 'latest.json') "${pve}:/tmp/"
  if ($LASTEXITCODE -ne 0) { throw 'copying the release to pve-hp failed' }
  ssh -i $key $pve "pct exec 102 -- mkdir -p $dir && pct push 102 /tmp/$file $dir/$file && pct push 102 /tmp/latest.json $dir/latest.json.new && pct exec 102 -- mv $dir/latest.json.new $dir/latest.json && pct exec 102 -- sh -c 'cd $dir && ls -1t mise-setup-*.exe | tail -n +6 | xargs -r rm --' && rm /tmp/$file /tmp/latest.json"
  if ($LASTEXITCODE -ne 0) { throw 'publishing to the server failed' }

  # NAS copy of every release.
  $nas = '\\192.168.68.9\Backups\mise-releases\windows'
  try {
    New-Item -ItemType Directory -Force $nas | Out-Null
    Copy-Item (Join-Path $tmp $file) $nas -Force
    Copy-Item (Join-Path $tmp 'latest.json') (Join-Path $nas "mise-$version.json") -Force
  } catch { Write-Warning "NAS copy failed: $_" }
  Write-Host "Published $file"
}
Remove-Item $tmp -Recurse -Force

if ($Install) {
  # /P: passive (progress bar only). Installs for this user, no admin needed.
  Start-Process (Join-Path $out 'Mise-setup.exe') -ArgumentList '/P' -Wait
}
