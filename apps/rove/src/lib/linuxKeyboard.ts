import { Application } from '@nativescript/core';
import { settings } from './settings';

const EVDEV_CODES = [
  30, 48, 46, 32, 18, 33, 34, 35, 23, 36, 37, 38, 50, 49, 24, 25, 16, 19, 31, 20, 22, 47, 17, 45, 21, 44, 2, 3, 4, 5, 6, 7, 8, 9, 10,
  11, 28, 1, 14, 15, 57, 12, 13, 26, 27, 43, 43, 39, 40, 41, 51, 52, 53, 58, 59, 60, 61, 62, 63, 64, 65, 66, 67, 68, 87, 88,
];
const FIRST_KEY = 4;
const F11 = 68;
const OTHER_KEYS: Record<number, number> = {
  73: 110,
  74: 102,
  75: 104,
  76: 111,
  77: 107,
  78: 109,
  79: 106,
  80: 105,
  81: 108,
  82: 103,
  224: 29,
  225: 42,
  226: 56,
  227: 125,
  228: 97,
  229: 54,
  230: 100,
  231: 126,
};
const EVDEV_OFFSET = 8;
const CAPTURE_PHASE = 1;

const usbKeys = new Map<number, number>();
EVDEV_CODES.forEach((code, i) => usbKeys.has(code) || usbKeys.set(code, FIRST_KEY + i));
Object.entries(OTHER_KEYS).forEach(([key, code]) => usbKeys.set(code, Number(key)));

const pressed = new Set<number>();
const callbacks: unknown[] = [];
let watching = false;

function connect(object: any, signal: string, returns: any, args: any[], handler: (...args: any[]) => unknown) {
  const { pointer } = interop.types as any;
  const callback = (interop as any).callback(handler, { returns, args: [pointer, ...args, pointer] });
  callbacks.push(callback);
  g_signal_connect_data(object, signal, callback, null, null, 0);
}

function watchKeys(isTyping: () => boolean) {
  const window = Application.primaryWindow?.linux?.window;
  if (!window) {
    return;
  }
  watching = true;
  const { int32, uint32, void: nothing, pointer } = interop.types as any;
  const controller = gtk_event_controller_key_new();
  gtk_event_controller_set_propagation_phase(controller, CAPTURE_PHASE);
  connect(controller, 'key-pressed', int32, [uint32, uint32, int32], (_, _value, code: number) => {
    const key = usbKeys.get(code - EVDEV_OFFSET);
    if (key === F11 && !pressed.has(key)) {
      settings.fullScreen = !settings.fullScreen;
    }
    if (key !== undefined) {
      pressed.add(key);
    }
    return key === F11 || !isTyping() ? 1 : 0;
  });
  connect(controller, 'key-released', nothing, [uint32, uint32, int32], (_, _value, code: number) => {
    pressed.delete(usbKeys.get(code - EVDEV_OFFSET)!);
  });
  gtk_widget_add_controller(window, controller);
  connect(window, 'notify::is-active', nothing, [pointer], () => pressed.clear());
}

export function keysDown(isTyping: () => boolean): ((code: number) => boolean) | null {
  if (!watching) {
    watchKeys(isTyping);
  }
  const down = (code: number) => code !== F11 && pressed.has(code);
  return [...pressed].some(down) ? down : null;
}
