import type { Keys } from './gamepads';
import { hasTouchScreen } from './device';
import { settings } from './settings';

const pad: Keys = { buttons: new Array(18).fill(0), axes: [0, 0, 0, 0], escape: false };
let shown = false;

/** Without a controller, unless the settings say otherwise. */
export const wantsTouchPad = (controllers: boolean) =>
  settings.touch === 'on' || (settings.touch === 'auto' && hasTouchScreen && !controllers);

export function showTouchPad(value: boolean) {
  shown = value;
  pad.buttons.fill(0);
  pad.axes.fill(0);
}

export function touchButton(button: number, pressed: boolean) {
  pad.buttons[button] = pressed ? 1 : 0;
}

/** `stick` is 0 for the left one and 1 for the right one. */
export function touchStick(stick: 0 | 1, x: number, y: number) {
  pad.axes[stick * 2] = x;
  pad.axes[stick * 2 + 1] = y;
}

/** The controls on screen as a controller, or `null` when they aren't shown. */
export const readTouchPad = (): Keys | null => (shown ? pad : null);
