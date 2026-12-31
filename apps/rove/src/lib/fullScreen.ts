import { Application } from '@nativescript/core';
import { watch } from 'nativescript-vue';
import { settings } from './settings';

export const canFillScreen = __WINDOWS__ || __LINUX__;

export function applyFullScreen() {
  if (!canFillScreen) {
    return;
  }
  if (__LINUX__) {
    const window = Application.primaryWindow?.linux?.window;
    if (window && settings.fullScreen) {
      gtk_window_fullscreen(window);
    } else if (window) {
      gtk_window_unfullscreen(window);
    }
    return;
  }
  const { FullScreen, Overlapped } = Microsoft.UI.Windowing.AppWindowPresenterKind;
  const window = Application.primaryWindow?.windows?.window.AppWindow;
  const kind = settings.fullScreen ? FullScreen : Overlapped;
  if (window && window.Presenter.Kind !== kind) {
    window.SetPresenter(kind);
  }
}

watch(() => settings.fullScreen, applyFullScreen);
