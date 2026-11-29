// Native cooking alarms for Android. Copied into the generated Android project
// by scripts/build-android.ps1 (gen/ is regenerated, so the source lives here).
//
// A timer is handed to AlarmManager.setAlarmClock, which fires exactly even in
// Doze. When it fires, AlarmReceiver posts an alarm-category notification on a
// channel whose sound uses the ALARM audio stream, flagged INSISTENT so it keeps
// ringing, with a full-screen intent that lights up the lock screen with
// AlarmActivity. It rings until Stop is pressed (or 10 minutes pass).

package com.mversion.mise.spike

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
import app.tauri.annotation.Command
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
  const val ACTION_FIRE = "com.mversion.mise.spike.ALARM_FIRE"
  const val ACTION_STOP = "com.mversion.mise.spike.ALARM_STOP"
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
        .putExtra(EXTRA_ID, id).putExtra(EXTRA_TITLE, title).putExtra(EXTRA_BODY, body),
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

/** Full-screen alarm shown over the lock screen. */
class AlarmActivity : Activity() {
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

    val id = intent.getIntExtra(MiseAlarm.EXTRA_ID, 0)
    val dp = resources.displayMetrics.density
    fun text(s: String, size: Float, color: Int) = TextView(this).apply {
      text = s
      textSize = size
      setTextColor(color)
      gravity = Gravity.CENTER
      setPadding(0, (8 * dp).toInt(), 0, (8 * dp).toInt())
    }
    fun button(label: String, onClick: () -> Unit) = Button(this).apply {
      text = label
      textSize = 20f
      setOnClickListener { onClick() }
      layoutParams = LinearLayout.LayoutParams(LinearLayout.LayoutParams.MATCH_PARENT, (64 * dp).toInt()).apply {
        topMargin = (16 * dp).toInt()
      }
    }

    setContentView(LinearLayout(this).apply {
      orientation = LinearLayout.VERTICAL
      gravity = Gravity.CENTER
      setBackgroundColor(Color.parseColor("#171513"))
      val pad = (32 * dp).toInt()
      setPadding(pad, pad, pad, pad)
      addView(text("⏰", 64f, Color.WHITE))
      addView(text(intent.getStringExtra(MiseAlarm.EXTRA_TITLE) ?: "Timer finished", 30f, Color.parseColor("#ECE7E0")))
      addView(text(intent.getStringExtra(MiseAlarm.EXTRA_BODY) ?: "", 18f, Color.parseColor("#A39A8F")))
      addView(button("Stop") {
        MiseAlarm.stop(this@AlarmActivity, id)
        finish()
      })
      addView(button("Stop and open recipe") {
        MiseAlarm.stop(this@AlarmActivity, id)
        startActivity(Intent(this@AlarmActivity, MainActivity::class.java).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK))
        finish()
      })
    })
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

@TauriPlugin
class AlarmPlugin(private val activity: Activity) : Plugin(activity) {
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
