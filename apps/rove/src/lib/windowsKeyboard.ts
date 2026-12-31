import { Frame } from '@nativescript/core';
import { settings } from './settings';

const SCAN_CODES = [
  0x1e, 0x30, 0x2e, 0x20, 0x12, 0x21, 0x22, 0x23, 0x17, 0x24, 0x25, 0x26, 0x32, 0x31, 0x18, 0x19, 0x10, 0x13, 0x1f, 0x14, 0x16,
  0x2f, 0x11, 0x2d, 0x15, 0x2c, 0x02, 0x03, 0x04, 0x05, 0x06, 0x07, 0x08, 0x09, 0x0a, 0x0b, 0x1c, 0x01, 0x0e, 0x0f, 0x39, 0x0c,
  0x0d, 0x1a, 0x1b, 0x2b, 0x2b, 0x27, 0x28, 0x29, 0x33, 0x34, 0x35, 0x3a, 0x3b, 0x3c, 0x3d, 0x3e, 0x3f, 0x40, 0x41, 0x42, 0x43,
  0x44, 0x57, 0x58,
];
const FIRST_KEY = 4;
const F11 = 68;
const VK_F11 = 0x7a;
const VIRTUAL_KEYS: Record<number, number> = {
  73: 0x2d,
  74: 0x24,
  75: 0x21,
  76: 0x2e,
  77: 0x23,
  78: 0x22,
  79: 0x27,
  80: 0x25,
  81: 0x28,
  82: 0x26,
  224: 0xa2,
  225: 0xa0,
  226: 0xa4,
  227: 0x5b,
  228: 0xa3,
  229: 0xa1,
  230: 0xa5,
  231: 0x5c,
};
const SCAN_CODE_TO_VIRTUAL_KEY = 3;
const DOWN = 0x80;

interface User32 {
  GetActiveWindow(): number;
  GetKeyboardState(state: Uint8Array): boolean;
  MapVirtualKeyW(code: number, type: number): number;
}

const state = new Uint8Array(256);
let user32: User32 | null = null;
let virtualKeys: Record<number, number> = {};
let guarded = false;
let f11Down = false;

function start(): User32 {
  const library: User32 = NSWinRT.win32.define('user32.dll', {
    GetActiveWindow: { args: [], ret: 'pointer' },
    GetKeyboardState: { args: ['pointer'], ret: 'bool' },
    MapVirtualKeyW: { args: ['u32', 'u32'], ret: 'u32' },
  });
  virtualKeys = { ...VIRTUAL_KEYS };
  SCAN_CODES.forEach((code, i) => (virtualKeys[FIRST_KEY + i] = library.MapVirtualKeyW(code, SCAN_CODE_TO_VIRTUAL_KEY)));
  delete virtualKeys[F11];
  return library;
}

export function guardControls(isTyping: () => boolean) {
  const root = guarded ? null : Frame.topmost()?.nativeViewProtected?.XamlRoot?.Content;
  if (!root) {
    return;
  }
  guarded = true;
  root.PreviewKeyDown = NSWinRT.asDelegate('Microsoft.UI.Xaml.Input.KeyEventHandler', (_: unknown, event: { Handled: boolean }) => {
    if (!isTyping()) {
      event.Handled = true;
    }
  });
}

export function keysDown(): ((code: number) => boolean) | null {
  user32 ??= start();
  if (!user32.GetActiveWindow() || !user32.GetKeyboardState(state)) {
    return null;
  }
  const f11 = !!(state[VK_F11] & DOWN);
  if (f11 && !f11Down) {
    settings.fullScreen = !settings.fullScreen;
  }
  f11Down = f11;
  const down = (code: number) => !!(state[virtualKeys[code]] & DOWN);
  return Object.keys(virtualKeys).some((code) => down(Number(code))) ? down : null;
}
