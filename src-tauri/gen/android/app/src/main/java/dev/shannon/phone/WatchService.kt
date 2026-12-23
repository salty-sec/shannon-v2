package dev.shannon.phone

import android.app.Service
import android.content.Context
import android.content.Intent
import android.content.pm.ServiceInfo
import android.os.IBinder

/**
 * Keeps the app's process going, and so its connection to the computer at home, while the app is off the screen. The
 * connection itself is Rust's (phone.rs). Android requires the notification it shows. Swiping the app away ends both.
 */
class WatchService : Service() {
  override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
    startForeground(
      Notices.WATCHING_ID,
      Notices.watching(this, intent?.getStringExtra(TEXT) ?: "Connected"),
      ServiceInfo.FOREGROUND_SERVICE_TYPE_CONNECTED_DEVICE,
    )
    running = true
    return START_NOT_STICKY
  }

  override fun onTaskRemoved(rootIntent: Intent?) {
    stopSelf()
  }

  override fun onDestroy() {
    running = false
    super.onDestroy()
  }

  override fun onBind(intent: Intent?): IBinder? = null

  companion object {
    private const val TEXT = "text"

    @Volatile
    var running = false
      private set

    fun start(context: Context, text: String) {
      context.startForegroundService(Intent(context, WatchService::class.java).putExtra(TEXT, text))
    }
  }
}
