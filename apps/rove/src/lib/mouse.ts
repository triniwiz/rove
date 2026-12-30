import { ref } from 'nativescript-vue';
import type { Keys } from './gamepads';
import { isMac } from './device';
import { settings } from './settings';

/** Long enough to even out mice that report less often than we look. */
const WINDOW_MS = 24;
/** Games ignore sticks that are pushed less than about this. */
const DEAD_ZONE = 0.22;
/** How fast the mouse has to go for a fully pushed stick at normal speed, in points per millisecond. */
const FULL_SPEED = 1.6;

export const mouseCaptured = ref(false);
export const canCaptureMouse = () => isMac && settings.mouse > 0;

let moves: { at: number; x: number; y: number }[] = [];

export function captureMouse(capture: boolean) {
  if (!isMac || capture === mouseCaptured.value) {
    return;
  }
  moves = [];
  RoveBridge.pointerCaptured = capture;
  mouseCaptured.value = capture;
}

/** The mouse as the right stick and triggers, or `null` when it isn't captured. */
export function readMouse(): Keys | null {
  if (!mouseCaptured.value) {
    return null;
  }
  if (!RoveBridge.pointerCaptured) {
    mouseCaptured.value = false;
    return null;
  }
  const now = Date.now();
  const { x, y } = RoveBridge.takePointerMovement();
  if (x || y) {
    moves.push({ at: now, x, y });
  }
  moves = moves.filter((move) => now - move.at < WINDOW_MS);
  const down = RoveBridge.pointerButtons;
  const buttons = new Array(17).fill(0);
  buttons[7] = down & 1 ? 1 : 0;
  buttons[6] = down & 2 ? 1 : 0;
  buttons[11] = down & 4 ? 1 : 0;
  return { buttons, axes: [0, 0, ...stickOf(moves, settings.mouse)], escape: false };
}

export function stickOf(recent: { x: number; y: number }[], speed: number): [number, number] {
  const x = recent.reduce((sum, move) => sum + move.x, 0);
  const y = recent.reduce((sum, move) => sum + move.y, 0);
  const distance = Math.hypot(x, y);
  if (!distance) {
    return [0, 0];
  }
  const push = Math.min(1, DEAD_ZONE + ((distance / WINDOW_MS) * speed) / FULL_SPEED);
  return [(x / distance) * push, (y / distance) * push];
}
