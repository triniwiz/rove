/** Where the keys are on a US keyboard, by their USB numbers. */
const BUTTON_KEYS: Record<number, number> = {
  44: 0, // Space
  40: 0, // Enter
  42: 1, // Backspace
  9: 2, // F
  21: 3, // R
  20: 4, // Q
  8: 5, // E
  29: 6, // Z
  6: 7, // C
  43: 8, // Tab
  19: 9, // P
  225: 10, // Left Shift
  25: 11, // V
  82: 12, // Up
  81: 13, // Down
  80: 14, // Left
  79: 15, // Right
  11: 16, // H
};
/** WASD and IJKL: the axis and its direction. */
const STICK_KEYS: Record<number, [number, 1 | -1]> = {
  26: [1, -1],
  4: [0, -1],
  22: [1, 1],
  7: [0, 1],
  12: [3, -1],
  13: [2, -1],
  14: [3, 1],
  15: [2, 1],
};
const ESCAPE = 41;

export const KEY_NAMES = [
  ['Left stick', 'W A S D'],
  ['Right stick', 'I J K L'],
  ['D-pad', 'Arrows'],
  ['A', 'Space or Enter'],
  ['B', 'Backspace'],
  ['X', 'F'],
  ['Y', 'R'],
  ['Bumpers', 'Q and E'],
  ['Triggers', 'Z and C'],
  ['Stick presses', 'Left Shift and V'],
  ['View', 'Tab'],
  ['Menu', 'P'],
  ['Xbox button', 'H'],
  ['Rove’s menu', 'Escape'],
];

export interface Keys {
  buttons: number[];
  axes: number[];
  escape: boolean;
}

let typing = false;
/** Keys that ended the typing, such as Enter, don't act on the screen too. */
let waiting = false;

/** While text is typed, keys aren't buttons. */
export function setTyping(value: boolean) {
  waiting ||= typing && !value;
  typing = value;
}

/** The keys as a controller, or `null` when none is pressed. */
export function readKeyboard(): Keys | null {
  if (!__APPLE__) {
    return null;
  }
  const input = GCKeyboard.coalescedKeyboard?.keyboardInput;
  if (!input?.anyKeyPressed) {
    waiting = false;
    return null;
  }
  if (typing || waiting) {
    return null;
  }
  const down = (code: number | string) => !!input.buttonForKeyCode(Number(code))?.pressed;
  const keys: Keys = { buttons: new Array(17).fill(0), axes: [0, 0, 0, 0], escape: down(ESCAPE) };
  for (const code in BUTTON_KEYS) {
    if (down(code)) {
      keys.buttons[BUTTON_KEYS[code]] = 1;
    }
  }
  for (const code in STICK_KEYS) {
    if (down(code)) {
      const [axis, direction] = STICK_KEYS[code];
      keys.axes[axis] += direction;
    }
  }
  return keys;
}
