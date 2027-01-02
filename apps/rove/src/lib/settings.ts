import { ApplicationSettings } from '@nativescript/core';
import { reactive, watch } from 'nativescript-vue';

export type Quality = 'best' | 'balanced' | 'light';

/** Consoles send a large picture or 720p, and keep to a limit. */
export const QUALITIES: Record<Quality, { name: string; text: string; smallPicture: boolean; maxKbps: number | null }> = {
  best: { name: 'Best', text: 'As sharp as your console sends it: 1440p from an Xbox, 1080p from a PS5', smallPicture: false, maxKbps: null },
  balanced: { name: 'Balanced', text: 'The same size, at most 12 Mbit/s', smallPicture: false, maxKbps: 12_000 },
  light: { name: 'Light', text: '720p, at most 5 Mbit/s, for weak Wi-Fi', smallPicture: true, maxKbps: 5_000 },
};

/** How far the camera can turn with the mouse, next to the normal 1. */
export const MAX_MOUSE = 2;

export type Touch = 'auto' | 'on' | 'off';
export const TOUCH: Record<Touch, string> = { auto: 'Without a controller', on: 'Always', off: 'Never' };

/** In the Gamepad API's standard order. */
export const BUTTONS = [
  'A',
  'B',
  'X',
  'Y',
  'Left bumper',
  'Right bumper',
  'Left trigger',
  'Right trigger',
  'View',
  'Menu',
  'Left stick press',
  'Right stick press',
  'D-pad up',
  'D-pad down',
  'D-pad left',
  'D-pad right',
  'Xbox button',
];

const KEY = 'settings';
const unmapped = () => BUTTONS.map((_, i) => i);

function read() {
  const defaults = {
    quality: 'best' as Quality,
    showStats: false,
    fullScreen: false,
    rumble: 1,
    buttons: unmapped(),
    /** The keys of the keyboard actions that were changed. */
    keys: {} as Record<string, number[]>,
    mouse: 1,
    touch: 'auto' as Touch,
    volume: 1,
    microphone: false,
  };
  try {
    const saved = JSON.parse(ApplicationSettings.getString(KEY, '{}') ?? '{}');
    const sorted = Array.isArray(saved.buttons) ? [...saved.buttons].sort((a, b) => a - b) : [];
    return {
      quality: saved.quality in QUALITIES ? (saved.quality as Quality) : defaults.quality,
      showStats: saved.showStats === true,
      fullScreen: saved.fullScreen === true,
      rumble: saved.rumble >= 0 && saved.rumble <= 1 ? (saved.rumble as number) : defaults.rumble,
      buttons: sorted.join() === defaults.buttons.join() ? (saved.buttons as number[]) : defaults.buttons,
      keys: saved.keys && Object.values(saved.keys).every(Array.isArray) ? (saved.keys as Record<string, number[]>) : defaults.keys,
      mouse: saved.mouse >= 0 && saved.mouse <= MAX_MOUSE ? (saved.mouse as number) : defaults.mouse,
      touch: saved.touch in TOUCH ? (saved.touch as Touch) : defaults.touch,
      volume: saved.volume >= 0 && saved.volume <= 1 ? (saved.volume as number) : defaults.volume,
      microphone: saved.microphone === true,
    };
  } catch {
    return defaults;
  }
}

/** `buttons[i]` is the button on the controller that acts as button `i`. */
export const settings = reactive(read());
watch(settings, () => ApplicationSettings.setString(KEY, JSON.stringify(settings)));

/** Swaps the two, so that every button keeps a use. */
export function assignButton(target: number, source: number) {
  const other = settings.buttons.indexOf(source);
  settings.buttons[other] = settings.buttons[target];
  settings.buttons[target] = source;
}

export function resetButtons() {
  settings.buttons = unmapped();
}

export const isMapped = () => settings.buttons.some((source, i) => source !== i);
