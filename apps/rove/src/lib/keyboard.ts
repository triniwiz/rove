import type { Keys } from './gamepads';
import { settings } from './settings';
import { keysDown as linuxKeysDown } from './linuxKeyboard';
import { guardControls, keysDown } from './windowsKeyboard';

export interface KeyAction {
  id: string;
  name: string;
  /** Where the keys are on a US keyboard, by their USB numbers. */
  keys: number[];
  button?: number;
  /** The axis and its direction. */
  axis?: [number, 1 | -1];
}

export const KEY_ACTIONS: KeyAction[] = [
  { id: 'a', name: 'A', keys: [44, 40], button: 0 },
  { id: 'b', name: 'B', keys: [42], button: 1 },
  { id: 'x', name: 'X', keys: [9], button: 2 },
  { id: 'y', name: 'Y', keys: [21], button: 3 },
  { id: 'lb', name: 'Left bumper', keys: [20], button: 4 },
  { id: 'rb', name: 'Right bumper', keys: [8], button: 5 },
  { id: 'lt', name: 'Left trigger', keys: [29], button: 6 },
  { id: 'rt', name: 'Right trigger', keys: [6], button: 7 },
  { id: 'view', name: 'View', keys: [43], button: 8 },
  { id: 'menu', name: 'Menu', keys: [19], button: 9 },
  { id: 'ls', name: 'Left stick press', keys: [225], button: 10 },
  { id: 'rs', name: 'Right stick press', keys: [25], button: 11 },
  { id: 'up', name: 'D-pad up', keys: [82], button: 12 },
  { id: 'down', name: 'D-pad down', keys: [81], button: 13 },
  { id: 'left', name: 'D-pad left', keys: [80], button: 14 },
  { id: 'right', name: 'D-pad right', keys: [79], button: 15 },
  { id: 'home', name: 'Xbox button', keys: [11], button: 16 },
  { id: 'l-up', name: 'Left stick up', keys: [26], axis: [1, -1] },
  { id: 'l-left', name: 'Left stick left', keys: [4], axis: [0, -1] },
  { id: 'l-down', name: 'Left stick down', keys: [22], axis: [1, 1] },
  { id: 'l-right', name: 'Left stick right', keys: [7], axis: [0, 1] },
  { id: 'r-up', name: 'Right stick up', keys: [12], axis: [3, -1] },
  { id: 'r-left', name: 'Right stick left', keys: [13], axis: [2, -1] },
  { id: 'r-down', name: 'Right stick down', keys: [14], axis: [3, 1] },
  { id: 'r-right', name: 'Right stick right', keys: [15], axis: [2, 1] },
];
/** Opens Rove's menu, so it can't have another use. */
const ESCAPE = 41;
const LAST_KEY = 231;

const NAMES: Record<number, string> = {
  40: 'Enter',
  42: 'Backspace',
  43: 'Tab',
  44: 'Space',
  57: 'Caps Lock',
  76: 'Delete',
  79: 'Right arrow',
  80: 'Left arrow',
  81: 'Down arrow',
  82: 'Up arrow',
  224: 'Left Control',
  225: 'Left Shift',
  226: __APPLE__ ? 'Left Option' : 'Left Alt',
  227: __APPLE__ ? 'Left Command' : __LINUX__ ? 'Left Super' : 'Left Windows',
  228: 'Right Control',
  229: 'Right Shift',
  230: __APPLE__ ? 'Right Option' : 'Right Alt',
  231: __APPLE__ ? 'Right Command' : __LINUX__ ? 'Right Super' : 'Right Windows',
};

export function keyName(code: number): string {
  if (code >= 4 && code <= 29) {
    return String.fromCharCode(61 + code);
  }
  if (code >= 30 && code <= 39) {
    return String((code - 29) % 10);
  }
  if (code >= 45 && code <= 56) {
    return "-=[]\\#;'`,./"[code - 45];
  }
  if (code >= 58 && code <= 69) {
    return `F${code - 57}`;
  }
  return NAMES[code] ?? `Key ${code}`;
}

export const keysOf = (action: KeyAction): number[] => settings.keys[action.id] ?? action.keys;

/** The first key of an action. */
export function nameOfAction(id: string): string {
  const [key] = keysOf(KEY_ACTIONS.find((action) => action.id === id)!);
  return key === undefined ? 'No key' : keyName(key);
}

/** Takes the key away from what it did before. */
export function assignKey(id: string, code: number) {
  const keys = { ...settings.keys };
  for (const action of KEY_ACTIONS) {
    const now = keysOf(action);
    if (now.includes(code)) {
      keys[action.id] = now.filter((key) => key !== code);
    }
  }
  keys[id] = [code];
  settings.keys = keys;
}

export function resetKeys() {
  settings.keys = {};
}

let typing = false;
/** Keys that ended the typing, such as Enter, don't act on the screen too. */
let waiting = false;

/** While text is typed, keys aren't buttons. */
export function setTyping(value: boolean) {
  waiting ||= typing && !value;
  typing = value;
  if (__APPLE__) {
    RoveBridge.typing = value;
  }
}

function systemKeys(): ((code: number) => boolean) | null {
  if (__APPLE__) {
    const input = GCKeyboard.coalescedKeyboard?.keyboardInput;
    return input?.anyKeyPressed ? (code) => !!input.buttonForKeyCode(code)?.pressed : null;
  }
  if (__WINDOWS__) {
    guardControls(() => typing);
    return keysDown();
  }
  if (__LINUX__) {
    return linuxKeysDown(() => typing);
  }
  return null;
}

/** Tells which keys are down, or `null` when none is. */
function pressedKeys(): ((code: number) => boolean) | null {
  const down = systemKeys();
  if (!down) {
    waiting = false;
    return null;
  }
  return typing || waiting ? null : down;
}

/** The keys as a controller, or `null` when none is pressed. */
export function readKeyboard(): Keys | null {
  const down = pressedKeys();
  if (!down) {
    return null;
  }
  const keys: Keys = { buttons: new Array(17).fill(0), axes: [0, 0, 0, 0], escape: down(ESCAPE) };
  for (const action of KEY_ACTIONS) {
    if (!keysOf(action).some(down)) {
      continue;
    }
    if (action.axis) {
      keys.axes[action.axis[0]] += action.axis[1];
    } else {
      keys.buttons[action.button!] = 1;
    }
  }
  return keys;
}

/** Reports the next key that is pressed, or `null` for Escape. Call the returned function to stop waiting. */
export function nextKey(onKey: (code: number | null) => void): () => void {
  let ready = false;
  const timer = setInterval(() => {
    const down = pressedKeys();
    if (!down) {
      ready = true;
      return;
    }
    for (let code = 4; ready && code <= LAST_KEY; code++) {
      if (down(code)) {
        clearInterval(timer);
        waiting = true;
        onKey(code === ESCAPE ? null : code);
        return;
      }
    }
  }, 16);
  return () => clearInterval(timer);
}
