import { ApplicationSettings } from '@nativescript/core';
import { ref } from 'nativescript-vue';
import type { Console } from '@rove/native';

export type Shape = 'series-x' | 'series-s' | 'one-x' | 'one-s' | 'one' | 'ps5';
export type Power = 'on' | 'standby' | 'silent' | 'off';

const MODELS: Record<string, { name: string; shape: Shape }> = {
  XboxSeriesX: { name: 'Xbox Series X', shape: 'series-x' },
  XboxSeriesS: { name: 'Xbox Series S', shape: 'series-s' },
  XboxOneX: { name: 'Xbox One X', shape: 'one-x' },
  XboxOneS: { name: 'Xbox One S', shape: 'one-s' },
  XboxOne: { name: 'Xbox One', shape: 'one' },
  PlayStation5: { name: 'PlayStation 5', shape: 'ps5' },
};

export function modelOf(console: Console) {
  return MODELS[console.consoleType] ?? { name: 'Xbox', shape: 'one' as Shape };
}

export function powerOf(console: Console): Power {
  switch (console.powerState) {
    case 'On':
      return 'on';
    case 'ConnectedStandby':
      return 'standby';
    case 'Silent':
      return 'silent';
    default:
      return 'off';
  }
}

const LAST_CONSOLE = 'lastConsole';
/** The id of the console that was streamed last. */
export const lastConsole = ref(ApplicationSettings.getString(LAST_CONSOLE, ''));

export function rememberConsole(console: Console) {
  lastConsole.value = console.serverId;
  ApplicationSettings.setString(LAST_CONSOLE, console.serverId);
}

export const POWER_TEXT: Record<Power, string> = {
  on: 'On',
  standby: 'Standby: wakes when you connect',
  silent: 'Asleep or off',
  off: 'Off: turn it on first',
};
