package dev.shannon.phone

import android.Manifest
import android.app.Activity
import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.app.UiModeManager
import android.content.ActivityNotFoundException
import android.content.ContentValues
import android.content.Context
import android.content.Intent
import android.net.Uri
import android.os.Build
import android.provider.MediaStore
import android.view.HapticFeedbackConstants
import android.webkit.MimeTypeMap
import android.webkit.WebView
import androidx.appcompat.app.AppCompatActivity
import androidx.core.app.NotificationCompat
import androidx.lifecycle.Lifecycle
import app.tauri.PermissionState
import app.tauri.annotation.Command
import app.tauri.annotation.InvokeArg
import app.tauri.annotation.Permission
import app.tauri.annotation.PermissionCallback
import app.tauri.annotation.TauriPlugin
import app.tauri.plugin.Invoke
import app.tauri.plugin.JSObject
import app.tauri.plugin.Plugin
import java.io.File
import kotlin.concurrent.thread

@InvokeArg
class SaveArgs {
  lateinit var file: String
  lateinit var name: String
}

@InvokeArg
class OpenArgs {
  lateinit var uri: String
  lateinit var name: String
  var share: Boolean = false
}

@InvokeArg
class NewsArgs {
  lateinit var tag: String
  lateinit var title: String
  lateinit var text: String
  lateinit var route: String
}

@InvokeArg
class LinkArgs {
  lateinit var url: String
}

@InvokeArg
class WhatArgs {
  lateinit var what: String
}

@InvokeArg
class WatchArgs {
  lateinit var text: String
}

/** What the phone app needs from Android (device.rs calls these): Downloads, opening files, and notifications. */
@TauriPlugin(permissions = [Permission(strings = [Manifest.permission.POST_NOTIFICATIONS], alias = "notifications")])
class PhonePlugin(private val activity: Activity) : Plugin(activity) {
  /** The screen a tapped notification asked for, until the page takes it. */
  private var route: String? = null
  private val onScreen: Boolean
    get() = (activity as AppCompatActivity).lifecycle.currentState.isAtLeast(Lifecycle.State.STARTED)

  override fun load(webView: WebView) {
    Notices.prepare(activity)
    route = activity.intent?.getStringExtra(Notices.ROUTE)
  }

  override fun onNewIntent(intent: Intent) {
    intent.getStringExtra(Notices.ROUTE)?.let { route = it }
  }

  @Command
  fun route(invoke: Invoke) {
    invoke.resolve(JSObject().apply { put("route", route) })
    route = null
  }

  @Command
  fun name(invoke: Invoke) {
    invoke.resolve(JSObject().apply { put("name", Build.MODEL ?: "Android phone") })
  }

  /** Copy a file the app downloaded into the phone's Downloads. Android gives it another name if this one is taken. */
  @Command
  fun save(invoke: Invoke) {
    val args = invoke.parseArgs(SaveArgs::class.java)
    thread {
      val resolver = activity.contentResolver
      var uri: Uri? = null
      try {
        val values = ContentValues().apply {
          put(MediaStore.Downloads.DISPLAY_NAME, args.name)
          put(MediaStore.Downloads.MIME_TYPE, typeOf(args.name))
          put(MediaStore.Downloads.IS_PENDING, 1)
        }
        uri = resolver.insert(MediaStore.Downloads.EXTERNAL_CONTENT_URI, values)
          ?: throw IllegalStateException("Android gave no place for it")
        resolver.openOutputStream(uri).use { out ->
          File(args.file).inputStream().use { it.copyTo(out!!) }
        }
        resolver.update(uri, ContentValues().apply { put(MediaStore.Downloads.IS_PENDING, 0) }, null, null)
        invoke.resolve(JSObject().apply { put("uri", uri.toString()) })
      } catch (e: Exception) {
        uri?.let { resolver.delete(it, null, null) }
        invoke.reject("Couldn't save it to Downloads: ${e.message}")
      }
    }
  }

  @Command
  fun open(invoke: Invoke) {
    val args = invoke.parseArgs(OpenArgs::class.java)
    val uri = Uri.parse(args.uri)
    if (uri.scheme != "content") return invoke.reject("That file isn't in Downloads.")
    val type = typeOf(args.name)
    val intent = if (args.share) {
      Intent.createChooser(Intent(Intent.ACTION_SEND).setType(type).putExtra(Intent.EXTRA_STREAM, uri).addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION), args.name)
    } else {
      Intent(Intent.ACTION_VIEW).setDataAndType(uri, type).addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
    }
    try {
      activity.startActivity(intent)
      invoke.resolve()
    } catch (e: ActivityNotFoundException) {
      invoke.reject("No app on this phone opens this kind of file. You can still share it.")
    }
  }

  @Command
  fun link(invoke: Invoke) {
    try {
      activity.startActivity(Intent(Intent.ACTION_VIEW, Uri.parse(invoke.parseArgs(LinkArgs::class.java).url)))
      invoke.resolve()
    } catch (e: ActivityNotFoundException) {
      invoke.reject("No app on this phone opens web pages.")
    }
  }

  /** Dark or light for this app alone, or as the phone is set. Android remembers it, also for the opening screen. */
  @Command
  fun theme(invoke: Invoke) {
    if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) {
      val mode = when (invoke.parseArgs(WhatArgs::class.java).what) {
        "dark" -> UiModeManager.MODE_NIGHT_YES
        "light" -> UiModeManager.MODE_NIGHT_NO
        else -> UiModeManager.MODE_NIGHT_AUTO
      }
      activity.getSystemService(UiModeManager::class.java).setApplicationNightMode(mode)
    }
    invoke.resolve()
  }

  /** A tick under the finger, as strong as the phone's own touch feedback is set. */
  @Command
  fun feel(invoke: Invoke) {
    val what = if (invoke.parseArgs(WhatArgs::class.java).what == "done") HapticFeedbackConstants.CONFIRM else HapticFeedbackConstants.CLOCK_TICK
    activity.runOnUiThread { activity.window.decorView.performHapticFeedback(what) }
    invoke.resolve()
  }

  private fun typeOf(name: String): String {
    val ending = name.substringAfterLast('.', "").lowercase()
    return MimeTypeMap.getSingleton().getMimeTypeFromExtension(ending)
      // Text that Android has no type for still opens in a text viewer.
      ?: if (ending in setOf("md", "log", "toml", "yaml", "yml", "rs", "py", "ts", "tsx", "dart", "kt", "sh", "patch", "diff")) "text/plain" else "application/octet-stream"
  }

  @Command
  fun notify(invoke: Invoke) {
    val n = invoke.parseArgs(NewsArgs::class.java)
    // The page already shows it when the app is on the screen.
    if (!onScreen) Notices.news(activity, n)
    invoke.resolve()
  }

  /** The person turned watching on: ask for notifications first, since that is what it is for. */
  @Command
  fun startWatching(invoke: Invoke) {
    if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU && getPermissionState("notifications") != PermissionState.GRANTED) {
      requestPermissionForAlias("notifications", invoke, "asked")
    } else {
      begin(invoke)
    }
  }

  @PermissionCallback
  fun asked(invoke: Invoke) {
    if (getPermissionState("notifications") == PermissionState.GRANTED) begin(invoke)
    else invoke.reject("Shannon isn't allowed to notify you. You can allow it in Android's settings, under Apps, Shannon.")
  }

  private fun begin(invoke: Invoke) {
    try {
      WatchService.start(activity, invoke.parseArgs(WatchArgs::class.java).text)
      invoke.resolve()
    } catch (e: Exception) {
      invoke.reject("Android didn't allow it: ${e.message}")
    }
  }

  /** What the quiet notification says now; starts the service again if the app was started anew. */
  @Command
  fun watching(invoke: Invoke) {
    val text = invoke.parseArgs(WatchArgs::class.java).text
    if (WatchService.running) Notices.manager(activity).notify(Notices.WATCHING_ID, Notices.watching(activity, text))
    else if (onScreen) return begin(invoke)
    invoke.resolve()
  }

  @Command
  fun stopWatching(invoke: Invoke) {
    activity.stopService(Intent(activity, WatchService::class.java))
    invoke.resolve()
  }
}

/** The app's notifications: a quiet one while it watches, and one for each thing worth knowing. */
object Notices {
  const val ROUTE = "route"
  const val WATCHING_ID = 1
  private const val WATCHING = "watching"
  private const val NEWS = "news"

  fun manager(context: Context): NotificationManager = context.getSystemService(NotificationManager::class.java)

  fun prepare(context: Context) {
    val m = manager(context)
    m.createNotificationChannel(NotificationChannel(WATCHING, "Watching your computer", NotificationManager.IMPORTANCE_LOW).apply {
      description = "Shows while Shannon stays connected with the app closed."
      setShowBadge(false)
    })
    m.createNotificationChannel(NotificationChannel(NEWS, "Agents", NotificationManager.IMPORTANCE_HIGH).apply {
      description = "Questions, finished work and new files."
    })
  }

  private fun opening(context: Context, route: String): PendingIntent {
    val intent = Intent(context, MainActivity::class.java)
      // Its own action, so that two notifications don't share one intent.
      .setAction("dev.shannon.phone.OPEN $route")
      .putExtra(ROUTE, route)
      .addFlags(Intent.FLAG_ACTIVITY_SINGLE_TOP)
    return PendingIntent.getActivity(context, 0, intent, PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT)
  }

  fun watching(context: Context, text: String): Notification =
    NotificationCompat.Builder(context, WATCHING)
      .setSmallIcon(R.drawable.ic_shannon)
      .setContentTitle(text)
      .setContentIntent(opening(context, "#/"))
      .setOngoing(true)
      .setSilent(true)
      .setShowWhen(false)
      .build()

  fun news(context: Context, n: NewsArgs) {
    val notification = NotificationCompat.Builder(context, NEWS)
      .setSmallIcon(R.drawable.ic_shannon)
      .setColor(context.getColor(R.color.accent))
      .setContentTitle(n.title)
      .setContentText(n.text)
      .setStyle(NotificationCompat.BigTextStyle().bigText(n.text))
      .setContentIntent(opening(context, n.route))
      .setAutoCancel(true)
      .build()
    manager(context).notify(n.tag, 2, notification)
  }
}
