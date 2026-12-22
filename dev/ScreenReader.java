import android.accessibilityservice.AccessibilityServiceInfo;
import android.app.UiAutomation;
import android.graphics.Rect;
import android.view.accessibility.AccessibilityNodeInfo;
import java.io.BufferedReader;
import java.io.InputStreamReader;

/**
 * What a screen reader would find on the phone's screen, for emulator_tour.py.
 *
 * It stays connected to Android's accessibility from start to end, the way TalkBack does. The `uiautomator dump`
 * command connects anew for every look, which hides the faults that only show while a screen reader is on. For every
 * line it reads, it prints one line per thing on the screen (class, bounds, words; tabs between), then "END".
 */
public class ScreenReader {
  static CharSequence words(AccessibilityNodeInfo n) {
    for (CharSequence s : new CharSequence[] {n.getText(), n.getContentDescription(), n.getHintText()})
      if (s != null && s.length() > 0) return s;
    return null;
  }

  static void show(AccessibilityNodeInfo n) {
    if (n == null) return;
    CharSequence words = words(n);
    Rect r = new Rect();
    n.getBoundsInScreen(r);
    if (words != null && n.isVisibleToUser())
      System.out.println(n.getClassName() + "\t" + r.left + " " + r.top + " " + r.right + " " + r.bottom + "\t" + words.toString().replaceAll("\\s+", " "));
    for (int i = 0; i < n.getChildCount(); i++) show(n.getChild(i));
  }

  public static void main(String[] args) throws Exception {
    // The part of Android's own uiautomator command that connects; there is no public way in for a plain program.
    Class<?> wrapper = Class.forName("com.android.uiautomator.core.UiAutomationShellWrapper");
    Object connection = wrapper.getConstructor().newInstance();
    wrapper.getMethod("connect").invoke(connection);
    UiAutomation phone = (UiAutomation) wrapper.getMethod("getUiAutomation").invoke(connection);
    AccessibilityServiceInfo info = phone.getServiceInfo();
    info.flags |= AccessibilityServiceInfo.FLAG_INCLUDE_NOT_IMPORTANT_VIEWS;
    phone.setServiceInfo(info);
    System.out.println("READY");
    BufferedReader in = new BufferedReader(new InputStreamReader(System.in));
    while (in.readLine() != null) {
      try {
        show(phone.getRootInActiveWindow());
      } catch (RuntimeException e) {
        // The screen changed under its feet; the next look sees the new one.
      }
      System.out.println("END");
    }
    System.exit(0);
  }
}
