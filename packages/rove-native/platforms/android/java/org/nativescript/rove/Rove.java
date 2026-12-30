package org.nativescript.rove;

import android.os.Handler;
import android.os.Looper;

public final class Rove {
  public interface Callback {
    void onAnswer(String answer);
  }

  static {
    System.loadLibrary("rove_bridge");
  }

  private static final Handler MAIN = new Handler(Looper.getMainLooper());

  private Rove() {}

  public static native String answer(String request);

  private static native void nativeRequest(String request, Callback callback);

  /** Calls the callback once, on the main thread. */
  public static void request(String request, final Callback callback) {
    nativeRequest(request, answer -> MAIN.post(() -> callback.onAnswer(answer)));
  }
}
