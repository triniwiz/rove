import { getGamepads, type Gamepad } from '@nativescript/canvas-gamepad';
import type { Pad, StreamEvent } from '@rove/native';
import { claimSystemButtons } from './device';
import { readKeyboard } from './keyboard';
import { readMouse } from './mouse';
import { settings } from './settings';
import { readTouchPad } from './touch';

/** Often enough that polling adds little to the delay. */
const INTERVAL_MS = 4;
const VIEW = 8;
const MENU = 9;
export const HOME = 16;
export const TOUCHPAD = 17;
const MENU_HOLD_MS = 1000;
const PRESS_MS = 150;
const REPEAT_STATE_MS = 1000;
const STAND_IN_AFTER_MS = 15_000;

export interface GamepadHandlers {
  onState(pad: Pad): void;
  onRemoved(index: number): void;
  /** View and Menu were held together, or Escape was pressed. */
  onMenu(): void;
  /** The app's own menu has the controllers, and the console shouldn't notice. */
  isPaused(): boolean;
}

/** Something else that acts as a controller. */
export interface Keys {
  buttons: number[];
  axes: number[];
  escape: boolean;
}

export interface GamepadWatch {
  press(button: number): void;
  stop(): void;
}

/** The longest effect that the Gamepad API allows. */
const MAX_RUMBLE_MS = 5000;

/** Runs a controller's motors as the console asks, until its next request or for the given time. */
export function rumble(event: Extract<StreamEvent, { type: 'rumble' }>) {
  const actuator = getGamepads()[event.gamepad]?.vibrationActuator;
  if (!actuator) {
    return;
  }
  const { lowFrequency, highFrequency, leftTrigger, rightTrigger, durationMs } = event;
  if (!settings.rumble || !durationMs || !(lowFrequency || highFrequency || leftTrigger || rightTrigger)) {
    actuator.reset();
    return;
  }
  const type = actuator.effects.includes('trigger-rumble') ? 'trigger-rumble' : 'dual-rumble';
  actuator
    .playEffect(type, {
      duration: Math.min(durationMs, MAX_RUMBLE_MS),
      strongMagnitude: lowFrequency * settings.rumble,
      weakMagnitude: highFrequency * settings.rumble,
      leftTrigger: leftTrigger * settings.rumble,
      rightTrigger: rightTrigger * settings.rumble,
    })
    .catch((e) => console.warn(`rumble: ${e}`));
}

export function stopRumble() {
  getGamepads().forEach((pad) => pad?.vibrationActuator?.reset());
}

function read(pad: Gamepad): Pad {
  return { index: pad.index, buttons: pad.buttons.map((b) => b.value), axes: pad.axes.slice(0, 4) };
}

/** Gives each button the value of the one that the settings use for it. */
function mapped(pad: Pad): Pad {
  return { ...pad, buttons: [...settings.buttons.map((source) => pad.buttons[source] ?? 0), pad.buttons[TOUCHPAD] ?? 0] };
}

/** The keyboard, mouse and touch controls together. */
function readOthers(): Keys | null {
  return [readKeyboard(), readMouse(), readTouchPad()].reduce(
    (all, keys) => (all && keys ? { ...withKeys({ index: 0, ...all }, keys), escape: all.escape || keys.escape } : (all ?? keys)),
    null,
  );
}

/** Adds the keys to what the controller does. */
function withKeys(pad: Pad, keys: Keys): Pad {
  return {
    index: pad.index,
    buttons: Array.from({ length: Math.max(pad.buttons.length, keys.buttons.length) }, (_, i) =>
      Math.max(pad.buttons[i] ?? 0, keys.buttons[i] ?? 0),
    ),
    axes: pad.axes.map((value, i) => keys.axes[i] || value),
  };
}

function same(a: number[], b: number[]) {
  return a.length === b.length && a.every((v, i) => v === b[i]);
}

const idle = (index: number): Pad => ({ index, buttons: new Array(TOUCHPAD + 1).fill(0), axes: [0, 0, 0, 0] });

/** Reports controllers when they change. */
export function watchGamepads(handlers: GamepadHandlers): GamepadWatch {
  const last = new Map<number, Pad>();
  const reportedAt = new Map<number, number>();
  const held = new Map<number, number>();
  /** What was pressed in the app's menu stays there until it's let go. */
  const blocked = new Set<number>();
  const pressedUntil = new Map<number, [button: number, until: number]>();
  /** The keyboard, mouse or screen stands in for the first controller when there is none. */
  let standIn = false;
  let escaped = false;
  let quietSince = Date.now();

  function report(pad: Pad) {
    const [button, until] = pressedUntil.get(pad.index) ?? [0, 0];
    if (Date.now() < until) {
      pad.buttons[button] = 1;
    }
    const previous = last.get(pad.index);
    const now = Date.now();
    const due = now - (reportedAt.get(pad.index) ?? 0) >= REPEAT_STATE_MS;
    if (!previous || due || !same(previous.buttons, pad.buttons) || !same(previous.axes, pad.axes)) {
      last.set(pad.index, pad);
      reportedAt.set(pad.index, now);
      handlers.onState(pad);
    }
  }

  const timer = setInterval(() => {
    const pads = getGamepads();
    for (const index of [...last.keys()]) {
      if (!pads[index] && !(index === 0 && standIn)) {
        last.delete(index);
        blocked.delete(index);
        held.delete(index);
        handlers.onRemoved(index);
      }
    }
    const keys = readOthers();
    if (last.size) {
      quietSince = Date.now();
    }
    standIn = !pads[0] && (standIn || !!keys || Date.now() - quietSince >= STAND_IN_AFTER_MS);
    if (keys?.escape && !escaped) {
      handlers.onMenu();
    }
    escaped = !!keys?.escape;

    const present = pads.map((pad, index) => (pad ? read(pad) : index === 0 && standIn ? idle(0) : null));
    for (const raw of present) {
      if (!raw) {
        continue;
      }
      if (!last.has(raw.index)) {
        claimSystemButtons(true);
      }
      if (raw.buttons[VIEW] > 0.5 && raw.buttons[MENU] > 0.5) {
        const since = held.get(raw.index) ?? Date.now();
        held.set(raw.index, since);
        if (Date.now() - since >= MENU_HOLD_MS) {
          held.set(raw.index, Infinity);
          handlers.onMenu();
        }
      } else if (held.has(raw.index) && raw.buttons[VIEW] <= 0.5 && raw.buttons[MENU] <= 0.5) {
        if (held.get(raw.index) !== Infinity && !handlers.isPaused()) {
          pressedUntil.set(raw.index, [HOME, Date.now() + PRESS_MS]);
        }
        held.delete(raw.index);
      }
      if (held.has(raw.index)) {
        // The console would act on them too.
        raw.buttons[VIEW] = raw.buttons[MENU] = 0;
      }
      const pad = raw.index === 0 && keys ? withKeys(mapped(raw), keys) : mapped(raw);
      if (handlers.isPaused()) {
        blocked.add(pad.index);
      } else if (!pad.buttons.some((value) => value > 0.5)) {
        blocked.delete(pad.index);
      }
      report(blocked.has(pad.index) ? idle(pad.index) : pad);
    }
  }, INTERVAL_MS);

  return {
    press(button) {
      standIn ||= !getGamepads()[0];
      pressedUntil.set(0, [button, Date.now() + PRESS_MS]);
    },
    stop() {
      clearInterval(timer);
      claimSystemButtons(false);
    },
  };
}

export interface NavigationHandlers {
  onConnected?(connected: boolean): void;
  /** What is used now, whenever that changes. */
  onDevice?(device: 'keyboard' | 'controller'): void;
  /** One step right or down, or -1 for left or up. Repeats while it's held. */
  onMove?(dx: number, dy: number): void;
  onAccept?(): void;
  onBack?(): void;
  /** The X button. */
  onMore?(): void;
  /** The Y button. */
  onOther?(): void;
  /** Escape goes back too, unless it has another use. */
  onEscape?(): void;
}

const NAVIGATION_INTERVAL_MS = 16;
const STICK_THRESHOLD = 0.6;
const REPEAT_AFTER_MS = 450;
const REPEAT_EVERY_MS = 130;
const STEPS: Record<string, [number, number]> = { right: [1, 0], left: [-1, 0], down: [0, 1], up: [0, -1] };

/** The keyboard, next to the controllers. */
const KEYBOARD = -1;

/** Lets controllers and the keyboard move through a screen, until the returned function is called. */
export function watchNavigation(handlers: NavigationHandlers): () => void {
  let connected: boolean | null = null;
  let device = '';
  const last = new Map<number, string>();
  const repeatAt = new Map<number, number>();

  const timer = setInterval(() => {
    const pads = getGamepads()
      .filter((pad): pad is Gamepad => !!pad)
      .map(read);
    if (connected !== pads.length > 0) {
      connected = pads.length > 0;
      handlers.onConnected?.(connected);
    }
    for (const index of [...last.keys()]) {
      if (index !== KEYBOARD && !pads.some((pad) => pad.index === index)) {
        last.delete(index);
      }
    }
    const keys = readKeyboard();
    pads.push(keys ? withKeys(idle(KEYBOARD), keys) : idle(KEYBOARD));
    for (const pad of pads) {
      const pressed = (i: number) => pad.buttons[i] > 0.5;
      const escape = pad.index === KEYBOARD && !!keys?.escape;
      const [x, y] = pad.axes;
      const action = pressed(0)
        ? 'accept'
        : pressed(1)
          ? 'back'
          : escape
            ? 'escape'
            : pressed(2)
              ? 'more'
              : pressed(3)
                ? 'other'
                : pressed(15) || x > STICK_THRESHOLD
                  ? 'right'
                  : pressed(14) || x < -STICK_THRESHOLD
                    ? 'left'
                    : pressed(13) || y > STICK_THRESHOLD
                      ? 'down'
                      : pressed(12) || y < -STICK_THRESHOLD
                        ? 'up'
                        : '';
      const used = pad.index === KEYBOARD ? 'keyboard' : 'controller';
      if (action && device !== used) {
        device = used;
        handlers.onDevice?.(used);
      }
      const previous = last.get(pad.index);
      last.set(pad.index, action);
      const now = Date.now();
      if (previous === action) {
        if (now >= (repeatAt.get(pad.index) ?? Infinity)) {
          repeatAt.set(pad.index, now + REPEAT_EVERY_MS);
          handlers.onMove?.(...STEPS[action]);
        }
        continue;
      }
      repeatAt.delete(pad.index);
      // What is already held when the screen opens belongs to the screen before it.
      if (previous === undefined) {
        continue;
      }
      if (action === 'accept') {
        handlers.onAccept?.();
      } else if (action === 'back') {
        handlers.onBack?.();
      } else if (action === 'escape') {
        (handlers.onEscape ?? handlers.onBack)?.();
      } else if (action === 'more') {
        handlers.onMore?.();
      } else if (action === 'other') {
        handlers.onOther?.();
      } else if (action) {
        repeatAt.set(pad.index, now + REPEAT_AFTER_MS);
        handlers.onMove?.(...STEPS[action]);
      }
    }
  }, NAVIGATION_INTERVAL_MS);

  return () => clearInterval(timer);
}

/** Reports each button as it's pressed, until the returned function is called. */
export function watchButtons(onPress: (button: number) => void): () => void {
  const down = new Map<number, boolean[]>();
  const timer = setInterval(() => {
    for (const pad of getGamepads()) {
      if (!pad) {
        continue;
      }
      const before = down.get(pad.index);
      const now = pad.buttons.map((b) => b.value > 0.5);
      down.set(pad.index, now);
      const pressed = before ? now.findIndex((value, i) => value && !before[i]) : -1;
      if (pressed >= 0) {
        onPress(pressed);
        return;
      }
    }
  }, NAVIGATION_INTERVAL_MS);
  return () => clearInterval(timer);
}
