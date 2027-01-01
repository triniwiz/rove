import { Application, knownFolders, Utils, type AndroidActivityBackPressedEventData, type View } from '@nativescript/core';
import { setZeroPlayoutDelay } from '@triniwiz/nativescript-webrtc';
import { appWindow } from './appWindow';

export const isMac = __APPLE__ && NSProcessInfo.processInfo.macCatalystApp;
export const showsWebPages = __APPLE__ || __ANDROID__ || (__LINUX__ && typeof webkit_web_view_new === 'function');
export const hasTouchScreen = __ANDROID__ || __HARMONYOS__ || (__APPLE__ && !isMac);

/** The app's private directory. On a Mac, the documents folder is the user's own. */
export function dataDirectory(): string {
  if (isMac) {
    const support = NSSearchPathForDirectoriesInDomains(
      NSSearchPathDirectory.ApplicationSupportDirectory,
      NSSearchPathDomainMask.UserDomainMask,
      true,
    ).firstObject;
    return `${support}/${NSBundle.mainBundle.bundleIdentifier}`;
  }
  return knownFolders.documents().path;
}

export function copyText(text: string) {
  if (__APPLE__) {
    // Core's helper gives it a type that Mac apps don't paste.
    UIPasteboard.generalPasteboard.string = text;
  } else {
    Utils.copyToClipboard(text);
  }
}

const SESSION_BUS = 2;
const SCREEN_SAVER = 'org.freedesktop.ScreenSaver';

function callScreenSaver(method: string, parameters: any) {
  const bus = g_bus_get_sync(SESSION_BUS, null, null);
  return bus && parameters
    ? g_dbus_connection_call_sync(bus, SCREEN_SAVER, '/org/freedesktop/ScreenSaver', SCREEN_SAVER, method, parameters, null, 0, 1000, null, null)
    : null;
}

function inhibitScreenSaver(): () => void {
  const reason = g_variant_parse(null, "('Rove', 'Playing')", null, null, null);
  const cookie = callScreenSaver('Inhibit', reason);
  g_variant_unref(reason);
  return () => {
    if (cookie) {
      callScreenSaver('UnInhibit', cookie);
      g_variant_unref(cookie);
    }
  };
}

/** Keeps the screen on, until the returned function is called. */
export function keepAwake(): () => void {
  if (__APPLE__) {
    UIApplication.sharedApplication.idleTimerDisabled = true;
    return () => (UIApplication.sharedApplication.idleTimerDisabled = false);
  }
  if (__ANDROID__) {
    const window = Application.android.foregroundActivity?.getWindow();
    const flag = android.view.WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON;
    window?.addFlags(flag);
    return () => window?.clearFlags(flag);
  }
  if (__WINDOWS__) {
    const request = new Windows.System.Display.DisplayRequest();
    request.RequestActive();
    return () => request.RequestRelease();
  }
  if (__LINUX__) {
    return inhibitScreenSaver();
  }
  if (__HARMONYOS__) {
    const window = appWindow();
    window?.setWindowKeepScreenOn(true).catch(console.warn);
    return () => window?.setWindowKeepScreenOn(false).catch(console.warn);
  }
  return () => {};
}

/**
 * Asks the system to leave the Xbox, View and Menu buttons to the app, or to use them again. Otherwise the
 * Xbox button opens the system's own game menu.
 */
export function claimSystemButtons(claim: boolean) {
  if (!__APPLE__) {
    return;
  }
  const state = claim ? GCSystemGestureState.Disabled : GCSystemGestureState.Enabled;
  const controllers = GCController.controllers();
  for (let i = 0; i < controllers.count; i++) {
    const pad = controllers.objectAtIndex(i).extendedGamepad;
    for (const button of [pad?.buttonHome, pad?.buttonOptions, pad?.buttonMenu]) {
      if (button) {
        button.preferredSystemGestureState = state;
      }
    }
  }
}

/** Call before connecting: WebRTC plays through the phone's earpiece unless told otherwise. */
export function preparePlayback() {
  if (__APPLE__) {
    const config = RTCAudioSessionConfiguration.webRTCConfiguration();
    config.categoryOptions = AVAudioSessionCategoryOptions.DefaultToSpeaker | AVAudioSessionCategoryOptions.AllowBluetoothA2DP;
    RTCAudioSessionConfiguration.setWebRTCConfiguration(config);
  }
  setZeroPlayoutDelay(true);
}

/** Keeps a list from scrolling while a finger moves something in it. */
export function holdTouches(view: View) {
  if (__ANDROID__) {
    (view as any).nativeViewProtected?.getParent()?.requestDisallowInterceptTouchEvent(true);
  }
}

/** Back on Android and HarmonyOS, until the returned function is called. `handler` returns whether it used it. */
export function watchBackButton(handler: () => boolean): () => void {
  if (__HARMONYOS__) {
    const listener = (args: any) => (args.cancel ||= handler());
    Application.on('backPressed', listener);
    return () => Application.off('backPressed', listener);
  }
  if (!__ANDROID__) {
    return () => {};
  }
  const listener = (args: AndroidActivityBackPressedEventData) => {
    if (handler()) {
      args.cancel = true;
    }
  };
  Application.android.on('activityBackPressed', listener);
  return () => Application.android.off('activityBackPressed', listener);
}

/** Hides the system bars of Android and HarmonyOS, until the returned function is called. A swipe from the edge shows them for a moment. */
export function hideSystemBars(): () => void {
  if (__HARMONYOS__) {
    const window = appWindow();
    window?.setWindowSystemBarEnable([]).catch(console.warn);
    return () => window?.setWindowSystemBarEnable(['status', 'navigation']).catch(console.warn);
  }
  if (!__ANDROID__) {
    return () => {};
  }
  const window = Application.android.foregroundActivity?.getWindow();
  if (!window) {
    return () => {};
  }
  const bars = androidx.core.view.WindowInsetsCompat.Type.systemBars();
  const controller = androidx.core.view.WindowCompat.getInsetsController(window, window.getDecorView());
  controller.setSystemBarsBehavior(androidx.core.view.WindowInsetsControllerCompat.BEHAVIOR_SHOW_TRANSIENT_BARS_BY_SWIPE);
  controller.hide(bars);
  return () => controller.show(bars);
}
