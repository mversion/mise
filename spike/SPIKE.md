# Phase 0 spike: Mise

A throwaway app that answers one question before we build the real thing: **can Tauri 2 do the four risky parts on your Android phone and on Windows?**

| # | Test | Pass when |
|---|---|---|
| 1 | **Paste from OneNote** (Paste tab) | Copy the focaccia page in OneNote and paste it into the box. You get Dough / Garlic sauce / a third component with the right ingredients, and steps with ▶ timer buttons, 180 °C and 230 °C, and ×4–5 on the folds |
| 2 | **Timers** (Timers tab) | A 1- or 2-minute timer alerts on time **with the phone locked**, and again **after swiping the app away**. On Windows it notifies while the app is minimised |
| 3 | **YouTube** (Video tab) | The focaccia video plays inside the app, and "Jump to 1:30" works. Note which variant works (youtube.com or youtube-nocookie). If both show "Error 153", we need the wrapper page |
| 4 | **Google sign-in** (Sign-in tab) | Shows "Signed in as …" with your Gmail address, on the phone and on Windows |

Also worth noting: whether **Keep awake** works on the phone (Timers tab).

## Running it

**Windows:** `src-tauri\target\debug\spike.exe` (debug build), or from this folder:

```powershell
npm run tauri dev
```

**Android:** the project is on P: (the QNAP share), which Tauri's Android tooling can't build from, so `scripts\build-android.ps1` mirrors it to `%LOCALAPPDATA%\mise-build` and builds there. The APK is copied back to `dist-android\mise-spike-debug.apk`.

```powershell
powershell -File scripts\build-android.ps1
```

To install it on the phone: copy the APK across and open it (allow "install unknown apps" for your file manager when asked), or connect with USB or wireless debugging and run the script with `-Install`.

## Google sign-in setup (one-off, in your Google account)

In [Google Cloud Console](https://console.cloud.google.com/):

1. Create a project, e.g. **Mise**.
2. **APIs & Services → OAuth consent screen**: External, app name "Mise", your email as support contact. Leave it in **Testing** and add your Gmail and your wife's as **test users**. Scopes: only `openid`, `email` and `profile` (no Google review needed for these).
3. **Credentials → Create credentials → OAuth client ID**, three times:
   - **Web application**, name "Mise web". Add `http://localhost` under *Authorized redirect URIs*. Copy its **client ID** and **client secret**. This client ID goes in the app on both platforms; the secret is only for Windows.
   - **Android**, name "Mise Android debug". Package name `com.mversion.mise.spike`, SHA-1 `F4:51:0A:C8:A1:F9:F2:DA:B8:AF:6E:4C:08:13:97:46:51:D1:9A:6B` (this PC's debug key in `%USERPROFILE%\.android\debug.keystore`). You never paste this client's ID anywhere; Google uses it to recognise the app.
   - (Later, for the real app: another Android client with the release key's SHA-1.)
4. In the app's Sign-in tab, paste the **Web** client ID (and on Windows the secret) and press *Sign in with Google*.

Typical errors: "activity is cancelled by the user" means the Android client ID was pasted instead of the Web one. Error 28444 or "Developer console is not set up correctly" means the consent screen, test user, or Android client (package + SHA-1) is missing or wrong.

## Results

| Test | Windows | Android | Notes |
|---|---|---|---|
| Paste from OneNote | sample ✓ (67 ms debug) | sample ✓ (8.7 ms, Pixel 9 Pro XL, Android 17) | real OneNote paste still to try |
| Timer, screen locked | n/a | ✓ rings (native alarm) | the stock notification plugin only gave a silent-ish message, so Android uses our own Kotlin alarm (`src-tauri/android-src/MiseAlarm.kt`). Alarm screen needs a proper design |
| Timer, app swiped away | | ✓ | |
| YouTube inline | | ✓ | |
| Jump to timestamp | | | |
| Google sign-in | | | |
| Keep awake | | | |
