import { Application } from '@nativescript/core';
import { watch } from 'nativescript-vue';
import { settings } from './settings';

export const canFillScreen = __WINDOWS__;

export function applyFullScreen() {
  if (!canFillScreen) {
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
