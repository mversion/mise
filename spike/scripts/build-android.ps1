# Build the spike APK from a local mirror.
# The project lives on P: (a network share), which Tauri's Android tooling
# can't use, so the source is mirrored to a local folder and built there.
#
#   powershell -File scripts\build-android.ps1           # debug APK
#   powershell -File scripts\build-android.ps1 -Install  # and adb install

param([switch]$Install)
$ErrorActionPreference = 'Stop'

$src   = Resolve-Path "$PSScriptRoot\..\.."          # recipe-app
$dest  = Join-Path $env:LOCALAPPDATA 'mise-build\recipe-app'
$sdk   = Join-Path $env:LOCALAPPDATA 'Android\Sdk'

$env:JAVA_HOME    = 'C:\Program Files\Android\Android Studio\jbr'
$env:ANDROID_HOME = $sdk
$env:NDK_HOME     = Get-ChildItem "$sdk\ndk" | Sort-Object Name | Select-Object -Last 1 -ExpandProperty FullName
$env:PATH         = "$env:USERPROFILE\.cargo\bin;$env:PATH"

Write-Host "Mirroring $src -> $dest"
robocopy $src $dest /MIR /NFL /NDL /NJH /NJS /NP `
  /XD node_modules target gen .svelte-kit build .git | Out-Null
if ($LASTEXITCODE -ge 8) { throw "robocopy failed ($LASTEXITCODE)" }

Push-Location "$dest\spike"
try {
  npm install --no-audit --no-fund | Out-Null

  if (-not (Test-Path 'src-tauri\gen\android')) {
    npx tauri android init --ci
  }

  # Native alarm plugin (Kotlin) lives outside gen/, which is regenerated.
  $javaDir = 'src-tauri\gen\android\app\src\main\java\com\mversion\mise\spike'
  Copy-Item 'src-tauri\android-src\*.kt' $javaDir -Force

  # Manifest: exact alarms + full-screen alarm permission, and the alarm
  # receiver and lock-screen activity. Each block is added once.
  $manifest = 'src-tauri\gen\android\app\src\main\AndroidManifest.xml'
  $xml = Get-Content $manifest -Raw
  if ($xml -notmatch 'USE_EXACT_ALARM') {
    $perms = @'
    <uses-permission android:name="android.permission.USE_EXACT_ALARM" />
    <uses-permission android:name="android.permission.SCHEDULE_EXACT_ALARM" android:maxSdkVersion="32" />
    <uses-permission android:name="android.permission.ACCESS_NETWORK_STATE" />
'@
    $xml = $xml -replace '(<manifest[^>]*>)', "`$1`n$perms"
  }
  if ($xml -notmatch 'USE_FULL_SCREEN_INTENT') {
    $perms = @'
    <uses-permission android:name="android.permission.USE_FULL_SCREEN_INTENT" />
    <uses-permission android:name="android.permission.VIBRATE" />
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

  npx tauri android build --debug --apk --target aarch64
  $apk = Get-ChildItem 'src-tauri\gen\android\app\build\outputs\apk' -Recurse -Filter *.apk |
         Sort-Object LastWriteTime | Select-Object -Last 1
  $out = Join-Path $src 'spike\dist-android'
  New-Item -ItemType Directory -Force $out | Out-Null
  Copy-Item $apk.FullName (Join-Path $out 'mise-spike-debug.apk') -Force
  Write-Host "APK: $out\mise-spike-debug.apk"

  if ($Install) {
    & "$sdk\platform-tools\adb.exe" install -r (Join-Path $out 'mise-spike-debug.apk')
  }
} finally {
  Pop-Location
}
