package dev.shannon.reader;

import android.accessibilityservice.AccessibilityService;
import android.content.BroadcastReceiver;
import android.content.Context;
import android.content.Intent;
import android.content.IntentFilter;
import android.graphics.Rect;
import android.view.accessibility.AccessibilityEvent;
import android.view.accessibility.AccessibilityNodeInfo;
import android.view.accessibility.AccessibilityWindowInfo;

/**
 * A screen reader for emulator_tour.py: an accessibility service like TalkBack, on from start to end, that answers a
 * broadcast with what it finds on the screen (class, bounds and words of each thing) where TalkBack would speak it.
 *
 * Android's `uiautomator` command isn't a service. It connects anew for every look, and apps treat it differently.
 */
public class Reader extends AccessibilityService {
  private static CharSequence words(AccessibilityNodeInfo n) {
    for (CharSequence s : new CharSequence[] {n.getText(), n.getContentDescription(), n.getHintText()})
      if (s != null && s.length() > 0) return s;
    return null;
  }

  private static void read(AccessibilityNodeInfo n, StringBuilder out) {
    if (n == null) return;
    CharSequence words = words(n);
    Rect r = new Rect();
    n.getBoundsInScreen(r);
    if (words != null && n.isVisibleToUser())
      out.append("\n@\t").append(n.getClassName()).append('\t').append(r.left).append(' ').append(r.top).append(' ').append(r.right).append(' ').append(r.bottom)
          .append('\t').append(words.toString().replaceAll("\\s+", " "));
    for (int i = 0; i < n.getChildCount(); i++) read(n.getChild(i), out);
  }

  private final BroadcastReceiver asked = new BroadcastReceiver() {
    @Override public void onReceive(Context c, Intent i) {
      StringBuilder out = new StringBuilder();
      AccessibilityNodeInfo screen = getRootInActiveWindow();
      // Between two windows, such as when Android's own question comes up, none is the active one.
      if (screen == null)
        for (AccessibilityWindowInfo w : getWindows()) if (screen == null && w.getType() != AccessibilityWindowInfo.TYPE_INPUT_METHOD) screen = w.getRoot();
      read(screen, out);
      setResult(1, out.append("\n@END").toString(), null);
    }
  };

  @Override protected void onServiceConnected() {
    registerReceiver(asked, new IntentFilter("dev.shannon.reader.LOOK"), Context.RECEIVER_EXPORTED);
  }

  @Override public void onAccessibilityEvent(AccessibilityEvent e) {}
  @Override public void onInterrupt() {}
}
