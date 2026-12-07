# Build the Mise Android APK from a local mirror.
# The project lives on P: (a network share), which Tauri's Android tooling
# can't use, so the source is mirrored to a local folder and built there.
#
#   powershell -File scripts\build-android.ps1                    # debug APK
#   powershell -File scripts\build-android.ps1 -Release           # signed release APK
#   powershell -File scripts\build-android.ps1 -Release -Install  # and adb install
#   powershell -File scripts\build-android.ps1 -Release -Publish  # and offer it to the phones
#
# Release builds are signed with the key in %USERPROFILE%\.android\mise-release
# (backed up to \\192.168.68.9\Backups\mise-release-key). Never commit it.
#
# -Publish copies the APK and latest.json to the Mise server
# (https://recipes.mversion.com/app/android/latest.json); the app shows an
# "Update" banner when it sees a higher version code. A copy of each release
# also goes to \\192.168.68.9\Backups\mise-releases.

#
# -Public (with -Release) builds the version for everyone else: no server,
# sync over Wi-Fi only, updates from GitHub. It goes to dist-android\public
# as mise-<code>.apk + latest-android.json, for publish-github.ps1.

param([switch]$Install, [switch]$Release, [switch]$Publish, [switch]$Public)
if ($Publish -and -not $Release) { throw '-Publish needs -Release' }
if ($Public -and -not $Release) { throw '-Public needs -Release' }
if ($Public -and $Publish) { throw '-Public builds go to GitHub with publish-github.ps1, not -Publish' }
# The household server is built in; public builds have none.
if ($Public) { Remove-Item Env:MISE_SERVER -ErrorAction SilentlyContinue } else { $env:MISE_SERVER = 'https://recipes.mversion.com' }
$ErrorActionPreference = 'Stop'

$src   = Resolve-Path "$PSScriptRoot\..\.."          # recipe-app
$dest  = Join-Path $env:LOCALAPPDATA 'mise-build\recipe-app'
$sdk   = Join-Path $env:LOCALAPPDATA 'Android\Sdk'

$env:JAVA_HOME    = 'C:\Program Files\Android\Android Studio\jbr'
$env:ANDROID_HOME = $sdk
$env:NDK_HOME     = Get-ChildItem "$sdk\ndk" | Sort-Object Name | Select-Object -Last 1 -ExpandProperty FullName
$env:PATH         = "$env:USERPROFILE\.cargo\bin;$env:PATH"
# Separate from the desktop build's target folder.
$env:CARGO_TARGET_DIR = Join-Path $env:LOCALAPPDATA 'mise-build\target-android'

Write-Host "Mirroring $src -> $dest"
robocopy $src $dest /MIR /NFL /NDL /NJH /NJS /NP `
  /XD node_modules target gen .svelte-kit build .git dist-android dist-windows | Out-Null
if ($LASTEXITCODE -ge 8) { throw "robocopy failed ($LASTEXITCODE)" }

Push-Location "$dest\app"
try {
  npm install --no-audit --no-fund | Out-Null

  if (-not (Test-Path 'src-tauri\gen\android')) {
    npx tauri android init --ci
  }

  # Our Android code lives outside gen/, which is regenerated: the alarm
  # plugin, MainActivity (system bars, text zoom) and the shrinker rules.
  $javaDir = 'src-tauri\gen\android\app\src\main\java\com\mversion\mise'
  Copy-Item 'src-tauri\android-src\*.kt' $javaDir -Force
  Copy-Item 'src-tauri\android-src\mise.pro' 'src-tauri\gen\android\app\mise.pro' -Force

  # Launcher icons: adaptive foreground + gradient background, made from
  # icons/source-1024.png (see icons/android). gen/ keeps Tauri's defaults.
  $res = 'src-tauri\gen\android\app\src\main\res'
  Copy-Item 'src-tauri\icons\android\*' $res -Recurse -Force

  # Manifest: exact alarms + full-screen alarm permission, and the alarm
  # receiver and lock-screen activity. Each block is added once.
  $manifest = 'src-tauri\gen\android\app\src\main\AndroidManifest.xml'
  $xml = Get-Content $manifest -Raw
  if ($xml -notmatch 'USE_EXACT_ALARM') {
    $perms = @'
    <uses-permission android:name="android.permission.USE_EXACT_ALARM" />
    <uses-permission android:name="android.permission.SCHEDULE_EXACT_ALARM" android:maxSdkVersion="32" />
    <uses-permission android:name="android.permission.ACCESS_NETWORK_STATE" />
    <uses-permission android:name="android.permission.USE_FULL_SCREEN_INTENT" />
    <uses-permission android:name="android.permission.VIBRATE" />
'@
    $xml = $xml -replace '(<manifest[^>]*>)', "`$1`n$perms"
  }
  if ($xml -notmatch 'REQUEST_INSTALL_PACKAGES') {
    $perms = @'
    <uses-permission android:name="android.permission.REQUEST_INSTALL_PACKAGES" />
'@
    $xml = $xml -replace '(<manifest[^>]*>)', "`$1`n$perms"
  }
  if ($xml -notmatch 'CHANGE_WIFI_MULTICAST_STATE') {
    # Wi-Fi sync: find and talk to the household's other devices.
    $perms = @'
    <uses-permission android:name="android.permission.ACCESS_WIFI_STATE" />
    <uses-permission android:name="android.permission.CHANGE_WIFI_MULTICAST_STATE" />
    <uses-permission android:name="android.permission.ACCESS_LOCAL_NETWORK" />
'@
    $xml = $xml -replace '(<manifest[^>]*>)', "`$1`n$perms"
  }
  if ($xml -notmatch 'AlarmReceiver') {
    $components = @'
        <receiver android:name=".AlarmReceiver" android:exported="false" />
        <activity
            android:name=".AlarmActivity"
            android:exported="false"
            android:showWhenLocked="true"
            android:turnScreenOn="true"
            android:excludeFromRecents="true"
            android:launchMode="singleInstance"
            android:taskAffinity=""
            android:theme="@android:style/Theme.DeviceDefault.NoActionBar" />
'@
    $xml = $xml -replace '(\s*</application>)', "`n$components`$1"
  }
  Set-Content $manifest $xml -NoNewline

  # Release signing: settings come from the user profile, never the repo.
  $gradle = 'src-tauri\gen\android\app\build.gradle.kts'
  $g = Get-Content $gradle -Raw
  if ($g -notmatch 'mise-release') {
    $signing = @'
    signingConfigs {
        create("release") {
            val props = Properties()
            val f = File(System.getProperty("user.home"), ".android/mise-release/keystore.properties")
            if (f.exists()) f.inputStream().use { props.load(it) }
            storeFile = props.getProperty("storeFile")?.let { File(it) }
            storePassword = props.getProperty("storePassword")
            keyAlias = props.getProperty("keyAlias")
            keyPassword = props.getProperty("keyPassword")
        }
    }
    buildTypes {

'@
    $g = $g -replace '(?m)^    buildTypes \{\r?\n', $signing
    $g = $g -replace 'getByName\("release"\) \{', "getByName(`"release`") {`n            signingConfig = signingConfigs.getByName(`"release`")"
    Set-Content $gradle $g -NoNewline
  }

  # Every build gets a higher version code (minutes since 2026-01-01), so a
  # new APK always counts as an update. Set on the mirror only.
  $epoch = New-Object DateTime 2026, 1, 1, 0, 0, 0, ([DateTimeKind]::Utc)
  $versionCode = [int][Math]::Floor(([DateTime]::UtcNow - $epoch).TotalMinutes)
  $confPath = 'src-tauri\tauri.conf.json'
  $conf = Get-Content $confPath -Raw | ConvertFrom-Json
  if (-not $conf.bundle.PSObject.Properties['android']) {
    $conf.bundle | Add-Member -NotePropertyName android -NotePropertyValue ([pscustomobject]@{})
  }
  $conf.bundle.android | Add-Member -NotePropertyName versionCode -NotePropertyValue $versionCode -Force
  # Same version name as the Windows build: year.MMDD.HHmm, UTC build time.
  $now = [DateTime]::UtcNow
  $conf.version = '{0}.{1}.{2}' -f $now.Year, ($now.Month * 100 + $now.Day), ($now.Hour * 100 + $now.Minute)
  [IO.File]::WriteAllText((Resolve-Path $confPath), ($conf | ConvertTo-Json -Depth 32))
  $versionName = $conf.version
  Write-Host "Version $versionName (code $versionCode)"

  if ($Release) {
    if (-not (Test-Path "$env:USERPROFILE\.android\mise-release\keystore.properties")) {
      throw 'Release key missing: restore it from \\192.168.68.9\Backups\mise-release-key'
    }
    npx tauri android build --apk --target aarch64
    $flavour = 'release'
    $name = 'mise.apk'
  } else {
    npx tauri android build --debug --apk --target aarch64
    $flavour = 'debug'
    $name = 'mise-debug.apk'
  }
  if ($LASTEXITCODE -ne 0) { throw "tauri android build failed ($LASTEXITCODE)" }

  $apk = Get-ChildItem 'src-tauri\gen\android\app\build\outputs\apk' -Recurse -Filter *.apk |
         Where-Object { $_.Directory.Name -eq $flavour } |
         Sort-Object LastWriteTime | Select-Object -Last 1
  if (-not $apk) { throw "no $flavour APK found" }
  $out = Join-Path $src $(if ($Public) { 'app\dist-android\public' } else { 'app\dist-android' })
  New-Item -ItemType Directory -Force $out | Out-Null
  Copy-Item $apk.FullName (Join-Path $out $name) -Force
  Write-Host "APK: $out\$name"

  if ($Public) {
    # Release files for GitHub (publish-github.ps1 uploads them).
    Get-ChildItem $out -Filter 'mise-*.apk' | Where-Object Name -ne $name | Remove-Item
    $file = "mise-$versionCode.apk"
    Copy-Item $apk.FullName (Join-Path $out $file) -Force
    $meta = [ordered]@{
      version_code = $versionCode
      version_name = $versionName
      file         = $file
      sha256       = (Get-FileHash (Join-Path $out $file) -Algorithm SHA256).Hash.ToLower()
      size         = (Get-Item (Join-Path $out $file)).Length
      built        = (Get-Date -Format 'd MMM yyyy HH:mm')
    }
    [IO.File]::WriteAllText((Join-Path $out 'latest-android.json'), ($meta | ConvertTo-Json))
    Write-Host "Release files: $out\$file, latest-android.json"
  }

  if ($Publish) {
    $apkPath = Join-Path $out $name
    $file = "mise-$versionCode.apk"
    $meta = [ordered]@{
      version_code = $versionCode
      version_name = $versionName
      file         = $file
      sha256       = (Get-FileHash $apkPath -Algorithm SHA256).Hash.ToLower()
      size         = (Get-Item $apkPath).Length
      built        = (Get-Date -Format 'd MMM yyyy HH:mm')
    }
    $tmp = Join-Path $env:TEMP 'mise-publish'
    New-Item -ItemType Directory -Force $tmp | Out-Null
    Copy-Item $apkPath (Join-Path $tmp $file) -Force
    [IO.File]::WriteAllText((Join-Path $tmp 'latest.json'), ($meta | ConvertTo-Json))

    # Server: APK first, latest.json last, keep the newest 5 APKs.
    $key = "$env:USERPROFILE\.ssh\id_ed25519_proxmox"
    $pve = 'root@192.168.68.11'
    $dir = '/mnt/docker-volumes/mise/app/android'
    scp -q -i $key (Join-Path $tmp $file) (Join-Path $tmp 'latest.json') "${pve}:/tmp/"
    if ($LASTEXITCODE -ne 0) { throw 'copying the release to pve-hp failed' }
    ssh -i $key $pve "pct exec 102 -- mkdir -p $dir && pct push 102 /tmp/$file $dir/$file && pct push 102 /tmp/latest.json $dir/latest.json.new && pct exec 102 -- mv $dir/latest.json.new $dir/latest.json && pct exec 102 -- sh -c 'cd $dir && ls -1t mise-*.apk | tail -n +6 | xargs -r rm --' && rm /tmp/$file /tmp/latest.json"
    if ($LASTEXITCODE -ne 0) { throw 'publishing to the server failed' }

    # NAS copy of every release.
    $nas = '\\192.168.68.9\Backups\mise-releases'
    try {
      New-Item -ItemType Directory -Force $nas | Out-Null
      Copy-Item (Join-Path $tmp $file) $nas -Force
      Copy-Item (Join-Path $tmp 'latest.json') (Join-Path $nas "mise-$versionCode.json") -Force
    } catch { Write-Warning "NAS copy failed: $_" }
    Remove-Item $tmp -Recurse -Force
    Write-Host "Published $file ($versionName, code $versionCode)"
  }

  if ($Install) {
    # Wireless debugging can list one phone twice (IP and mDNS name): use the first.
    $adb = "$sdk\platform-tools\adb.exe"
    $line = & $adb devices | Select-String "`tdevice$" | Select-Object -First 1
    if (-not $line) { throw 'No phone connected over adb' }
    $serial = $line.ToString().Split("`t")[0]
    & $adb -s $serial install -r (Join-Path $out $name)
  }
} finally {
  Pop-Location
}
