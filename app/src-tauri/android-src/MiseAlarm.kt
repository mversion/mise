// Native cooking alarms for Android. Copied into the generated Android project
// by scripts/build-android.ps1 (gen/ is regenerated, so the source lives here).
//
// A timer is handed to AlarmManager.setAlarmClock, which fires exactly even in
// Doze. When it fires, AlarmReceiver posts an alarm-category notification on a
// channel whose sound uses the ALARM audio stream, flagged INSISTENT so it keeps
// ringing, with a full-screen intent that lights up the lock screen with
// AlarmActivity. It rings until Stop is pressed (or 10 minutes pass).

package com.mversion.mise

import android.app.Activity
import android.app.AlarmManager
import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.graphics.Color
import android.media.AudioAttributes
import android.media.RingtoneManager
import android.net.wifi.WifiManager
import android.net.Uri
import android.os.Build
import android.os.Bundle
import android.provider.Settings
import android.view.Gravity
import android.view.WindowManager
import android.widget.Button
import android.widget.LinearLayout
import android.widget.TextView
import androidx.core.app.NotificationCompat
import androidx.core.content.FileProvider
import androidx.core.view.WindowCompat
import app.tauri.PermissionState
import app.tauri.annotation.Command
import app.tauri.annotation.Permission
import app.tauri.annotation.PermissionCallback
import app.tauri.annotation.InvokeArg
import app.tauri.annotation.TauriPlugin
import app.tauri.plugin.Invoke
import app.tauri.plugin.JSObject
import app.tauri.plugin.Plugin

object MiseAlarm {
  const val CHANNEL = "mise-alarm-v1" // channel sound can't change after creation: bump the id to change it
  const val EXTRA_ID = "mise.id"
  const val EXTRA_TITLE = "mise.title"
  const val EXTRA_BODY = "mise.body"
  const val EXTRA_FIRED_AT = "mise.firedAt"
  const val ACTION_FIRE = "com.mversion.mise.ALARM_FIRE"
  const val ACTION_STOP = "com.mversion.mise.ALARM_STOP"
  private const val FLAGS = PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE

  fun ensureChannel(ctx: Context) {
    if (Build.VERSION.SDK_INT < 26) return
    val nm = ctx.getSystemService(NotificationManager::class.java)
    if (nm.getNotificationChannel(CHANNEL) != null) return
    val sound: Uri = RingtoneManager.getDefaultUri(RingtoneManager.TYPE_ALARM)
      ?: RingtoneManager.getDefaultUri(RingtoneManager.TYPE_NOTIFICATION)
    val ch = NotificationChannel(CHANNEL, "Cooking alarms", NotificationManager.IMPORTANCE_HIGH).apply {
      description = "Rings until you stop it when a recipe timer finishes"
      setSound(
        sound,
        AudioAttributes.Builder()
          .setUsage(AudioAttributes.USAGE_ALARM)
          .setContentType(AudioAttributes.CONTENT_TYPE_SONIFICATION)
          .build(),
      )
      enableVibration(true)
      vibrationPattern = longArrayOf(0, 800, 400, 800, 400, 800)
      lockscreenVisibility = Notification.VISIBILITY_PUBLIC
      setBypassDnd(true) // only honoured if the user allows it for this channel
    }
    nm.createNotificationChannel(ch)
  }

  private fun fireIntent(ctx: Context, id: Int, title: String, body: String): PendingIntent =
    PendingIntent.getBroadcast(
      ctx, id,
      Intent(ctx, AlarmReceiver::class.java).setAction(ACTION_FIRE)
        .putExtra(EXTRA_ID, id).putExtra(EXTRA_TITLE, title).putExtra(EXTRA_BODY, body),
      FLAGS,
    )

  fun schedule(ctx: Context, id: Int, at: Long, title: String, body: String) {
    ensureChannel(ctx)
    val am = ctx.getSystemService(AlarmManager::class.java)
    val show = PendingIntent.getActivity(ctx, id, Intent(ctx, MainActivity::class.java), FLAGS)
    am.setAlarmClock(AlarmManager.AlarmClockInfo(at, show), fireIntent(ctx, id, title, body))
  }

  fun cancel(ctx: Context, id: Int) {
    ctx.getSystemService(AlarmManager::class.java).cancel(fireIntent(ctx, id, "", ""))
    stop(ctx, id)
  }

  fun stop(ctx: Context, id: Int) {
    ctx.getSystemService(NotificationManager::class.java).cancel(id)
  }

  fun ring(ctx: Context, id: Int, title: String, body: String) {
    ensureChannel(ctx)
    val full = PendingIntent.getActivity(
      ctx, id,
      Intent(ctx, AlarmActivity::class.java)
        .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_ACTIVITY_NO_USER_ACTION)
        .putExtra(EXTRA_ID, id).putExtra(EXTRA_TITLE, title).putExtra(EXTRA_BODY, body)
        .putExtra(EXTRA_FIRED_AT, System.currentTimeMillis()),
      FLAGS,
    )
    val stopIntent = PendingIntent.getBroadcast(
      ctx, id,
      Intent(ctx, AlarmReceiver::class.java).setAction(ACTION_STOP).putExtra(EXTRA_ID, id),
      FLAGS,
    )
    val n = NotificationCompat.Builder(ctx, CHANNEL)
      .setSmallIcon(android.R.drawable.ic_lock_idle_alarm)
      .setContentTitle(title)
      .setContentText(body)
      .setCategory(NotificationCompat.CATEGORY_ALARM)
      .setPriority(NotificationCompat.PRIORITY_MAX)
      .setVisibility(NotificationCompat.VISIBILITY_PUBLIC)
      .setOngoing(true)
      .setAutoCancel(false)
      .setTimeoutAfter(10 * 60 * 1000L)
      .setFullScreenIntent(full, true)
      .setContentIntent(full)
      .addAction(0, "Stop", stopIntent)
      .build()
    n.flags = n.flags or Notification.FLAG_INSISTENT // loop the sound until dismissed
    ctx.getSystemService(NotificationManager::class.java).notify(id, n)
  }
}

class AlarmReceiver : BroadcastReceiver() {
  override fun onReceive(ctx: Context, intent: Intent) {
    val id = intent.getIntExtra(MiseAlarm.EXTRA_ID, 0)
    when (intent.action) {
      MiseAlarm.ACTION_FIRE -> MiseAlarm.ring(
        ctx, id,
        intent.getStringExtra(MiseAlarm.EXTRA_TITLE) ?: "Timer finished",
        intent.getStringExtra(MiseAlarm.EXTRA_BODY) ?: "",
      )
      MiseAlarm.ACTION_STOP -> MiseAlarm.stop(ctx, id)
    }
  }
}

/**
 * Full-screen alarm over the lock screen, in cook mode's look: dark, a
 * pulsing ringing clock, the timer's name big, and one large Stop button
 * within thumb reach, with "+1 min" and "Open recipe" under it.
 */
class AlarmActivity : Activity() {
  private val handler = android.os.Handler(android.os.Looper.getMainLooper())
  private var tick: Runnable? = null

  override fun onCreate(savedInstanceState: Bundle?) {
    super.onCreate(savedInstanceState)
    if (Build.VERSION.SDK_INT >= 27) {
      setShowWhenLocked(true)
      setTurnScreenOn(true)
    } else {
      @Suppress("DEPRECATION")
      window.addFlags(WindowManager.LayoutParams.FLAG_SHOW_WHEN_LOCKED or WindowManager.LayoutParams.FLAG_TURN_SCREEN_ON)
    }
    window.addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON)
    WindowCompat.setDecorFitsSystemWindows(window, false)
    WindowCompat.getInsetsController(window, window.decorView).apply {
      isAppearanceLightStatusBars = false
      isAppearanceLightNavigationBars = false
    }

    val id = intent.getIntExtra(MiseAlarm.EXTRA_ID, 0)
    val title = intent.getStringExtra(MiseAlarm.EXTRA_TITLE) ?: "Timer finished"
    val body = intent.getStringExtra(MiseAlarm.EXTRA_BODY) ?: ""
    val firedAt = intent.getLongExtra(MiseAlarm.EXTRA_FIRED_AT, System.currentTimeMillis())
    val dp = resources.displayMetrics.density
    fun px(v: Int) = (v * dp).toInt()

    val ink = Color.parseColor("#F1F2F0")
    val muted = Color.parseColor("#9AA1A8")
    val accent = Color.parseColor("#FF6B4A")
    val bold = android.graphics.Typeface.create("sans-serif", android.graphics.Typeface.BOLD)

    fun label(s: String, sp: Float, color: Int, face: android.graphics.Typeface? = null, spacing: Float = 0f) =
      TextView(this).apply {
        text = s
        textSize = sp
        setTextColor(color)
        gravity = Gravity.CENTER
        letterSpacing = spacing
        if (face != null) typeface = face
      }

    fun pill(text: String, bg: Int, fg: Int, heightDp: Int, sp: Float, onClick: () -> Unit) = TextView(this).apply {
      this.text = text
      textSize = sp
      typeface = bold
      setTextColor(fg)
      gravity = Gravity.CENTER
      isClickable = true
      isFocusable = true
      val shape = android.graphics.drawable.GradientDrawable().apply {
        cornerRadius = 22 * dp
        setColor(bg)
      }
      background = android.graphics.drawable.RippleDrawable(
        android.content.res.ColorStateList.valueOf(Color.argb(60, 255, 255, 255)), shape, null,
      )
      minHeight = px(heightDp)
      setOnClickListener { onClick() }
    }

    val elapsed = label("Just now", 15f, Color.parseColor("#7C838A"))
    fun updateElapsed() {
      val s = ((System.currentTimeMillis() - firedAt) / 1000).coerceAtLeast(0)
      elapsed.text = when {
        s < 10 -> "Just now"
        s < 60 -> "${s}s ago"
        else -> "${s / 60} min ${s % 60}s ago"
      }
    }

    val root = LinearLayout(this).apply {
      orientation = LinearLayout.VERTICAL
      gravity = Gravity.CENTER_HORIZONTAL
      setBackgroundColor(Color.parseColor("#111315"))
    }
    val pad = px(24)
    androidx.core.view.ViewCompat.setOnApplyWindowInsetsListener(root) { v, insets ->
      val bars = insets.getInsets(androidx.core.view.WindowInsetsCompat.Type.systemBars())
      v.setPadding(pad, bars.top + pad, pad, bars.bottom + pad)
      insets
    }
    fun spacer() = android.view.View(this).apply {
      layoutParams = LinearLayout.LayoutParams(0, 0, 1f)
    }
    fun full(v: android.view.View, top: Int = 0, height: Int = LinearLayout.LayoutParams.WRAP_CONTENT) =
      v.apply { layoutParams = LinearLayout.LayoutParams(LinearLayout.LayoutParams.MATCH_PARENT, height).apply { topMargin = px(top) } }

    root.addView(spacer())
    root.addView(label("TIMER DONE", 14f, Color.parseColor("#FF8A6E"), bold, 0.14f))
    root.addView(PulseClockView(this, accent).apply {
      layoutParams = LinearLayout.LayoutParams(px(240), px(240)).apply { topMargin = px(8) }
    })
    root.addView(full(label(title, 34f, ink, bold, -0.02f).apply { maxLines = 3 }, top = 8))
    if (body.isNotEmpty()) root.addView(full(label(body, 18f, muted), top = 10))
    root.addView(full(elapsed, top = 14))
    root.addView(spacer())

    val stop = pill("Stop", accent, Color.parseColor("#16181B"), 76, 24f) {
      MiseAlarm.stop(this, id)
      finish()
    }
    root.addView(full(stop, height = px(76)))

    val row = LinearLayout(this).apply { orientation = LinearLayout.HORIZONTAL }
    val soft = Color.parseColor("#23272B")
    val snooze = pill("+1 min", soft, ink, 60, 18f) {
      MiseAlarm.stop(this, id)
      MiseAlarm.schedule(this, id, System.currentTimeMillis() + 60_000, title, body)
      finish()
    }
    val open = pill("Open recipe", soft, ink, 60, 18f) {
      MiseAlarm.stop(this, id)
      startActivity(Intent(this, MainActivity::class.java).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK))
      finish()
    }
    row.addView(snooze, LinearLayout.LayoutParams(0, px(60), 1f).apply { marginEnd = px(6) })
    row.addView(open, LinearLayout.LayoutParams(0, px(60), 1f).apply { marginStart = px(6) })
    root.addView(full(row, top = 12))

    setContentView(root)
    tick = object : Runnable {
      override fun run() {
        updateElapsed()
        handler.postDelayed(this, 1000)
      }
    }.also { it.run() }
  }

  override fun onDestroy() {
    tick?.let { handler.removeCallbacks(it) }
    super.onDestroy()
  }
}

/** A ringing clock: rings pulse outwards and the clock wiggles like a bell. */
class PulseClockView(ctx: Context, private val accent: Int) : android.view.View(ctx) {
  private val fill = android.graphics.Paint(android.graphics.Paint.ANTI_ALIAS_FLAG).apply { color = accent }
  private val ring = android.graphics.Paint(android.graphics.Paint.ANTI_ALIAS_FLAG).apply { color = accent }
  private val hand = android.graphics.Paint(android.graphics.Paint.ANTI_ALIAS_FLAG).apply {
    color = Color.parseColor("#16181B")
    style = android.graphics.Paint.Style.STROKE
    strokeCap = android.graphics.Paint.Cap.ROUND
  }
  private val start = android.os.SystemClock.uptimeMillis()

  override fun onDraw(canvas: android.graphics.Canvas) {
    super.onDraw(canvas)
    val cx = width / 2f
    val cy = height / 2f
    val r = minOf(width, height) * 0.25f
    val maxR = minOf(width, height) * 0.5f
    val t = (android.os.SystemClock.uptimeMillis() - start) / 1800f

    for (i in 0 until 3) {
      val p = ((t + i / 3f) % 1f)
      ring.alpha = ((1f - p) * 70).toInt()
      canvas.drawCircle(cx, cy, r + (maxR - r) * p, ring)
    }

    // Wiggle for the first 0.6 s of every 1.8 s, like a bell ringing.
    val phase = t % 1f
    val angle = if (phase < 0.33f) (kotlin.math.sin(phase * 3f * 2f * Math.PI * 3).toFloat() * 9f * (1f - phase * 3f)) else 0f
    canvas.save()
    canvas.rotate(angle, cx, cy)
    canvas.drawCircle(cx, cy, r, fill)
    hand.strokeWidth = r * 0.12f
    canvas.drawLine(cx, cy, cx, cy - r * 0.52f, hand)
    canvas.drawLine(cx, cy, cx + r * 0.36f, cy + r * 0.12f, hand)
    canvas.drawCircle(cx, cy, r * 0.07f, hand)
    canvas.restore()

    postInvalidateOnAnimation()
  }
}

@InvokeArg
class AlarmArgs {
  var id: Int = 0
  var at: Long = 0
  var title: String = ""
  var body: String = ""
}

@InvokeArg
class AlarmIdArgs {
  var id: Int = 0
}

@InvokeArg
class ApkArgs {
  var path: String = ""
}

@InvokeArg
class BarsArgs {
  var dark: Boolean = false
}

@InvokeArg
class OnArgs {
  var on: Boolean = false
}

@InvokeArg
class ShareArgs {
  var path: String = ""
  var title: String = ""
}

@TauriPlugin(
  permissions = [
    Permission(strings = ["android.permission.ACCESS_LOCAL_NETWORK"], alias = "localNetwork"),
  ]
)
class AlarmPlugin(private val activity: Activity) : Plugin(activity) {
  private var multicastLock: WifiManager.MulticastLock? = null

  // ---- Wi-Fi sync

  /** Android 17+ asks before an app may talk to devices on the local network. */
  @Command
  fun localNetwork(invoke: Invoke) {
    if (Build.VERSION.SDK_INT < 37 || getPermissionState("localNetwork") == PermissionState.GRANTED) {
      val ret = JSObject()
      ret.put("granted", true)
      invoke.resolve(ret)
      return
    }
    requestPermissionForAlias("localNetwork", invoke, "localNetworkCallback")
  }

  @PermissionCallback
  private fun localNetworkCallback(invoke: Invoke) {
    val ret = JSObject()
    ret.put("granted", getPermissionState("localNetwork") == PermissionState.GRANTED)
    invoke.resolve(ret)
  }

  /** Phones drop Wi-Fi broadcasts to save power; hold this while Mise looks for the other devices. */
  @Command
  fun multicast(invoke: Invoke) {
    val a = invoke.parseArgs(OnArgs::class.java)
    try {
      if (a.on) {
        if (multicastLock == null) {
          val wm = activity.applicationContext.getSystemService(Context.WIFI_SERVICE) as WifiManager
          multicastLock = wm.createMulticastLock("mise-sync").apply {
            setReferenceCounted(false)
            acquire()
          }
        }
      } else {
        multicastLock?.release()
        multicastLock = null
      }
      invoke.resolve()
    } catch (e: Exception) {
      invoke.reject(e.toString())
    }
  }

  /** Send a recipe file (written to the cache folder) through the share sheet. */
  @Command
  fun shareFile(invoke: Invoke) {
    val a = invoke.parseArgs(ShareArgs::class.java)
    try {
      val uri = FileProvider.getUriForFile(activity, "${activity.packageName}.fileprovider", java.io.File(a.path))
      val send = Intent(Intent.ACTION_SEND)
        .setType("application/octet-stream")
        .putExtra(Intent.EXTRA_STREAM, uri)
        .putExtra(Intent.EXTRA_SUBJECT, a.title)
        .putExtra(Intent.EXTRA_TEXT, "${a.title}: open it in Mise (Add recipe, then Open a recipe file).")
        .addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
      activity.startActivity(Intent.createChooser(send, "Send ${a.title}"))
      invoke.resolve()
    } catch (e: Exception) {
      invoke.reject(e.toString())
    }
  }

  @Command
  fun schedule(invoke: Invoke) {
    val a = invoke.parseArgs(AlarmArgs::class.java)
    try {
      MiseAlarm.schedule(activity, a.id, a.at, a.title, a.body)
      invoke.resolve()
    } catch (e: Exception) {
      invoke.reject(e.toString())
    }
  }

  @Command
  fun cancel(invoke: Invoke) {
    val a = invoke.parseArgs(AlarmIdArgs::class.java)
    MiseAlarm.cancel(activity, a.id)
    invoke.resolve()
  }

  @Command
  fun status(invoke: Invoke) {
    val am = activity.getSystemService(AlarmManager::class.java)
    val nm = activity.getSystemService(NotificationManager::class.java)
    val ret = JSObject()
    ret.put("exactAlarms", if (Build.VERSION.SDK_INT >= 31) am.canScheduleExactAlarms() else true)
    ret.put("fullScreen", if (Build.VERSION.SDK_INT >= 34) nm.canUseFullScreenIntent() else true)
    ret.put("notifications", nm.areNotificationsEnabled())
    invoke.resolve(ret)
  }

  // ---- App updates (also lives on this plugin, so there's one native bridge)

  /** The installed version, to compare with the server's latest.json. */
  @Command
  fun appInfo(invoke: Invoke) {
    val info = activity.packageManager.getPackageInfo(activity.packageName, 0)
    val code = if (Build.VERSION.SDK_INT >= 28) info.longVersionCode else @Suppress("DEPRECATION") info.versionCode.toLong()
    val ret = JSObject()
    ret.put("versionCode", code)
    ret.put("versionName", info.versionName ?: "")
    ret.put("canInstall", if (Build.VERSION.SDK_INT >= 26) activity.packageManager.canRequestPackageInstalls() else true)
    invoke.resolve(ret)
  }

  /** Android's per-app "Install unknown apps" switch, needed once. */
  @Command
  fun openInstallSettings(invoke: Invoke) {
    if (Build.VERSION.SDK_INT >= 26) {
      activity.startActivity(
        Intent(Settings.ACTION_MANAGE_UNKNOWN_APP_SOURCES, Uri.parse("package:${activity.packageName}"))
      )
    }
    invoke.resolve()
  }

  /** Hand a downloaded, verified APK (in the app's cache folder) to Android's installer. */
  @Command
  fun installApk(invoke: Invoke) {
    val a = invoke.parseArgs(ApkArgs::class.java)
    try {
      val file = java.io.File(a.path)
      val uri = FileProvider.getUriForFile(activity, "${activity.packageName}.fileprovider", file)
      val intent = Intent(Intent.ACTION_VIEW)
        .setDataAndType(uri, "application/vnd.android.package-archive")
        .addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION or Intent.FLAG_ACTIVITY_NEW_TASK)
      activity.startActivity(intent)
      invoke.resolve()
    } catch (e: Exception) {
      invoke.reject(e.toString())
    }
  }

  /** Light icons over a dark screen (cook mode), dark icons everywhere else. */
  @Command
  fun systemBars(invoke: Invoke) {
    val a = invoke.parseArgs(BarsArgs::class.java)
    activity.runOnUiThread {
      val c = WindowCompat.getInsetsController(activity.window, activity.window.decorView)
      c.isAppearanceLightStatusBars = !a.dark
      c.isAppearanceLightNavigationBars = !a.dark
    }
    invoke.resolve()
  }

  @Command
  fun openFullScreenSettings(invoke: Invoke) {
    val intent = if (Build.VERSION.SDK_INT >= 34) {
      Intent(Settings.ACTION_MANAGE_APP_USE_FULL_SCREEN_INTENT, Uri.parse("package:${activity.packageName}"))
    } else {
      Intent(Settings.ACTION_APP_NOTIFICATION_SETTINGS).putExtra(Settings.EXTRA_APP_PACKAGE, activity.packageName)
    }
    activity.startActivity(intent)
    invoke.resolve()
  }
}
