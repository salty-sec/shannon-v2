package dev.shannon.phone

import android.content.res.Configuration
import android.os.Bundle
import android.view.View
import android.webkit.JavascriptInterface
import android.webkit.WebView
import androidx.activity.OnBackPressedCallback
import androidx.activity.enableEdgeToEdge
import androidx.core.view.ViewCompat
import androidx.core.view.WindowInsetsCompat

/** How much of the page's top and bottom the system's bars and the camera cover, in the page's own pixels. */
class Edges {
  @Volatile private var top = 0f
  @Volatile private var bottom = 0f

  @JavascriptInterface fun top() = top
  @JavascriptInterface fun bottom() = bottom

  fun set(top: Float, bottom: Float) {
    this.top = top
    this.bottom = bottom
  }
}

class MainActivity : TauriActivity() {
  private val edges = Edges()
  private var page: WebView? = null

  override fun onCreate(savedInstanceState: Bundle?) {
    enableEdgeToEdge()
    // Back on the first screen puts the app away rather than ending it, so it can go on watching. Added before
    // Tauri's own, which takes the web view back a screen while there is one to go back to.
    onBackPressedDispatcher.addCallback(this, object : OnBackPressedCallback(true) {
      override fun handleOnBackPressed() {
        moveTaskToBack(true)
      }
    })
    super.onCreate(savedInstanceState)
    // The page goes from edge to edge, behind the system's bars, and is told how much they cover (src/phone/look.ts).
    // Only the sides and the keyboard take room away from it.
    val content = findViewById<View>(android.R.id.content)
    ViewCompat.setOnApplyWindowInsetsListener(content) { view, insets ->
      val bars = insets.getInsets(WindowInsetsCompat.Type.systemBars() or WindowInsetsCompat.Type.displayCutout())
      val keyboard = insets.getInsets(WindowInsetsCompat.Type.ime()).bottom
      view.setPadding(bars.left, 0, bars.right, keyboard)
      val density = resources.displayMetrics.density
      edges.set(bars.top / density, if (keyboard > 0) 0f else bars.bottom / density)
      page?.evaluateJavascript("window.dispatchEvent(new Event('edges'))", null)
      WindowInsetsCompat.CONSUMED
    }
  }

  override fun onWebViewCreate(webView: WebView) {
    page = webView
    webView.addJavascriptInterface(edges, "ShannonEdges")
  }

  /** The app went dark or light while it was open: the page follows by itself, what is behind it must be told. */
  override fun onConfigurationChanged(newConfig: Configuration) {
    super.onConfigurationChanged(newConfig)
    window.setBackgroundDrawableResource(R.color.window)
    enableEdgeToEdge()
  }
}
