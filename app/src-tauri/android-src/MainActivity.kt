// Replaces the generated MainActivity (copied in by scripts/build-android.ps1).
package com.mversion.mise

import android.graphics.Color
import android.os.Bundle
import android.webkit.WebView
import androidx.activity.SystemBarStyle
import androidx.activity.enableEdgeToEdge

class MainActivity : TauriActivity() {
  override fun onCreate(savedInstanceState: Bundle?) {
    // Draw under the system bars, with dark icons: the app is light except
    // cook mode, which flips them via AlarmPlugin.systemBars.
    enableEdgeToEdge(
      statusBarStyle = SystemBarStyle.light(Color.TRANSPARENT, Color.TRANSPARENT),
      navigationBarStyle = SystemBarStyle.light(Color.TRANSPARENT, Color.TRANSPARENT),
    )
    super.onCreate(savedInstanceState)
  }

  override fun onWebViewCreate(webView: WebView) {
    // The app sets its own phone text sizes; don't let the system font scale
    // blow text up past the boxes it sits in.
    webView.settings.textZoom = 100
  }
}
