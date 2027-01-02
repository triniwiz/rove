<script lang="ts" setup>
import { computed, onUnmounted, ref, $navigateBack } from 'nativescript-vue';
import { playStationOnline, signedIn, signOut } from '../lib/account';
import { forgetPlayStation, pairedPlayStations, playStationSignedIn, signOutPlayStation, signOutPlayStationOnline } from '../lib/playstation';
import { watchButtons, watchNavigation } from '../lib/gamepads';
import { hasTouchScreen, isMac } from '../lib/device';
import { useTiles } from '../lib/focus';
import { canFillScreen } from '../lib/fullScreen';
import { assignKey, KEY_ACTIONS, keyName, keysOf, nextKey, resetKeys } from '../lib/keyboard';
import {
  assignButton,
  BUTTONS,
  isMapped,
  MAX_MOUSE,
  QUALITIES,
  resetButtons,
  settings,
  TOUCH,
  type Quality,
  type Touch,
} from '../lib/settings';
import ChoiceBar from './ChoiceBar.vue';
import LevelSlider from './LevelSlider.vue';
import ToggleSwitch from './ToggleSwitch.vue';

const waitingFor = ref<number | null>(null);
const connected = ref(false);
const controller = ref(false);
const focused = ref('quality');
const tiles = useTiles();
const hasKeyboard = !__ANDROID__ && !__HARMONYOS__;
const mapped = computed(isMapped);
const touches = (Object.entries(TOUCH) as [Touch, string][]).map(([value, name]) => ({ value, name }));
const waitingKey = ref('');
const keysChanged = computed(() => Object.keys(settings.keys).length > 0);
const qualities = (Object.keys(QUALITIES) as Quality[]).map((value) => ({ value, name: QUALITIES[value].name }));

let stopButtons: (() => void) | null = null;
let assignedAt = 0;
let stopKey: (() => void) | null = null;

function chooseKey(id: string) {
  stopKey?.();
  if (waitingKey.value === id) {
    waitingKey.value = '';
    return;
  }
  waitingKey.value = id;
  stopKey = nextKey((code) => {
    if (code !== null) {
      assignKey(id, code);
    }
    waitingKey.value = '';
    assignedAt = Date.now();
  });
}

function choose(target: number) {
  stopButtons?.();
  if (waitingFor.value === target) {
    waitingFor.value = null;
    return;
  }
  waitingFor.value = target;
  stopButtons = watchButtons((source) => {
    stopButtons?.();
    assignButton(target, source);
    waitingFor.value = null;
    assignedAt = Date.now();
  });
}

interface Control {
  id: string;
  run?: () => void;
  change?: (step: number) => void;
}

const asking = ref('');
const goodbye = (id: string, name: string, question: string, work: () => unknown) => ({
  id,
  name: asking.value === id ? question : name,
  async run() {
    if (asking.value !== id) {
      asking.value = id;
      return;
    }
    await work();
    leave();
  },
});
const signOutOf = (id: string, name: string, work: () => unknown) => goodbye(id, `Sign out of ${name}`, 'Really sign out?', work);
const goodbyes = computed(() => [
  ...pairedPlayStations.value.map((c) => goodbye(c.serverId, `Unpair ${c.deviceName}`, 'Really unpair it?', () => forgetPlayStation(c))),
  ...(signedIn.value ? [signOutOf('xbox', 'Xbox', signOut)] : []),
  ...(playStationSignedIn.value ? [signOutOf('playStation', 'PlayStation', signOutPlayStation)] : []),
  ...(playStationOnline.value ? [signOutOf('playStationOnline', 'PlayStation friends and games', signOutPlayStationOnline)] : []),
]);

const limit = (value: number, max: number) => Number(Math.max(0, Math.min(max, value)).toFixed(2));

function toggle(key: 'showStats' | 'fullScreen' | 'microphone'): Control {
  return { id: key, run: () => (settings[key] = !settings[key]), change: (step) => (settings[key] = step > 0) };
}

function pick<T>(options: { value: T }[], current: T, step: number): T {
  const at = options.findIndex((o) => o.value === current) + step;
  return options[Math.max(0, Math.min(options.length - 1, at))].value;
}

const controls = computed<Control[]>(() => [
  { id: 'done', run: leave },
  { id: 'quality', change: (step) => (settings.quality = pick(qualities, settings.quality, step)) },
  toggle('showStats'),
  ...(canFillScreen ? [toggle('fullScreen')] : []),
  { id: 'rumble', change: (step) => (settings.rumble = limit(settings.rumble + step * 0.05, 1)) },
  ...(mapped.value ? [{ id: 'resetButtons', run: () => ((focused.value = 'done'), resetButtons()) }] : []),
  ...(connected.value ? BUTTONS.map((_, i) => ({ id: `button-${i}`, run: () => choose(i) })) : []),
  ...(isMac ? [{ id: 'mouse', change: (step: number) => (settings.mouse = limit(settings.mouse + step * 0.1, MAX_MOUSE)) }] : []),
  ...(hasTouchScreen ? [{ id: 'touch', change: (step: number) => (settings.touch = pick(touches, settings.touch, step)) }] : []),
  toggle('microphone'),
  ...(keysChanged.value ? [{ id: 'resetKeys', run: () => ((focused.value = 'microphone'), resetKeys()) }] : []),
  ...(hasKeyboard ? KEY_ACTIONS.map(({ id }) => ({ id: `key-${id}`, run: () => chooseKey(id) })) : []),
  ...goodbyes.value,
]);
const isFocused = (id: string) => controller.value && focused.value === id;
const ring = (id: string) => (isFocused(id) ? 'border-emerald-500' : 'border-white/70 dark:border-white/10');
const buttonRing = (id: string) => (isFocused(id) ? 'border-emerald-500' : 'border-transparent');

function move(dx: number, dy: number) {
  const current = controls.value.find((c) => c.id === focused.value);
  if (dx && current?.change) {
    current.change(dx);
    return;
  }
  const next = current ? tiles.next(controls.value.map((c) => c.id), current.id, dx, dy) : 'quality';
  if (next) {
    focused.value = next;
    asking.value = '';
    tiles.reveal(next);
  }
}

const isAssigning = () => waitingFor.value !== null || !!waitingKey.value || Date.now() - assignedAt < 500;
const stopNavigation = watchNavigation({
  onConnected: (value) => (connected.value = controller.value = value),
  onDevice: () => (controller.value = true),
  onMove: (dx, dy) => !isAssigning() && move(dx, dy),
  onAccept: () => !isAssigning() && controls.value.find((c) => c.id === focused.value)?.run?.(),
  onBack: () => !isAssigning() && leave(),
});

function clean() {
  stopNavigation();
  stopButtons?.();
  stopKey?.();
}
onUnmounted(clean);

function leave() {
  clean();
  $navigateBack();
}
</script>

<template>
  <Page actionBarHidden="true">
    <Scroll>
      <main class="mx-auto flex w-full max-w-3xl flex-col gap-6 px-5 py-8">
        <header class="flex flex-row items-center gap-4">
          <h1 class="flex-1 text-4xl font-bold text-slate-900 dark:text-white">Settings</h1>
          <button :ref="(element: any) => tiles.keep('done', element)" class="btn btn-quiet border-2" :class="buttonRing('done')" @tap="leave">Done</button>
        </header>

        <section :ref="(element: any) => tiles.keep('quality', element)" class="card border-2 flex flex-col gap-4" :class="ring('quality')">
          <h2 class="text-xl font-semibold text-slate-900 dark:text-white">Picture</h2>
          <ChoiceBar v-model="settings.quality" :options="qualities" />
          <p class="text-sm text-slate-600 dark:text-slate-400">{{ QUALITIES[settings.quality].text }}. Used from the next stream.</p>
        </section>

        <section :ref="(element: any) => tiles.keep('showStats', element)" class="card border-2 flex flex-row items-center gap-4" :class="ring('showStats')">
          <div class="flex flex-1 flex-col gap-1">
            <h2 class="text-xl font-semibold text-slate-900 dark:text-white">Stream details</h2>
            <p class="text-sm text-slate-600 dark:text-slate-400">Keep the frame rate and delay on screen.</p>
          </div>
          <ToggleSwitch v-model="settings.showStats" name="Stream details" />
        </section>

        <section :ref="(element: any) => tiles.keep('fullScreen', element)" v-if="canFillScreen" class="card border-2 flex flex-row items-center gap-4" :class="ring('fullScreen')">
          <div class="flex flex-1 flex-col gap-1">
            <h2 class="text-xl font-semibold text-slate-900 dark:text-white">Full screen</h2>
            <p class="text-sm text-slate-600 dark:text-slate-400">Fill the screen, without a window. F11 does the same.</p>
          </div>
          <ToggleSwitch v-model="settings.fullScreen" name="Full screen" />
        </section>

        <section :ref="(element: any) => tiles.keep('rumble', element)" class="card border-2 flex flex-col gap-4" :class="ring('rumble')">
          <h2 class="text-xl font-semibold text-slate-900 dark:text-white">Vibration</h2>
          <div class="flex flex-row items-center gap-4">
            <LevelSlider v-model="settings.rumble" name="Vibration" />
            <span class="w-14 text-right text-base text-slate-600 dark:text-slate-300">{{ settings.rumble ? `${Math.round(settings.rumble * 100)}%` : 'Off' }}</span>
          </div>
        </section>

        <section class="card flex flex-col gap-4">
          <div class="flex flex-row items-center gap-4">
            <h2 class="flex-1 text-xl font-semibold text-slate-900 dark:text-white">Buttons</h2>
            <button v-if="mapped" :ref="(element: any) => tiles.keep('resetButtons', element)" class="btn btn-quiet border-2" :class="buttonRing('resetButtons')" @tap="resetButtons">Reset</button>
          </div>
          <p class="text-sm text-slate-600 dark:text-slate-400">
            {{ connected ? 'Choose a button, then press the one you want to use for it.' : 'Connect a controller to change its buttons.' }}
          </p>
          <p class="text-sm text-slate-600 dark:text-slate-400">
            During a stream, press View and Menu together for the Xbox button. Hold them for Rove’s menu.
          </p>
          <div class="grid grid-cols-[repeat(auto-fill,minmax(260,1fr))] gap-3">
            <button
              v-for="(name, i) in BUTTONS"
              :key="name"
              :ref="(element: any) => tiles.keep(`button-${i}`, element)"
              class="btn border-2"
              :class="[waitingFor === i ? 'btn-main' : 'btn-quiet', buttonRing(`button-${i}`)]"
              :isEnabled="connected"
              @tap="choose(i)"
            >
              {{ waitingFor === i ? `Press a button for ${name}` : settings.buttons[i] === i ? name : `${name}: ${BUTTONS[settings.buttons[i]]}` }}
            </button>
          </div>
        </section>

        <section :ref="(element: any) => tiles.keep('mouse', element)" v-if="isMac" class="card border-2 flex flex-col gap-4" :class="ring('mouse')">
          <h2 class="text-xl font-semibold text-slate-900 dark:text-white">Mouse</h2>
          <div class="flex flex-row items-center gap-4">
            <LevelSlider v-model="settings.mouse" name="Mouse" :max="MAX_MOUSE" :step="0.1" />
            <span class="w-14 text-right text-base text-slate-600 dark:text-slate-300">{{ settings.mouse ? `${Math.round(settings.mouse * 100)}%` : 'Off' }}</span>
          </div>
          <p class="text-sm text-slate-600 dark:text-slate-400">
            Click the picture to turn the camera with the mouse. The buttons are the triggers, and Escape lets go.
          </p>
        </section>

        <section :ref="(element: any) => tiles.keep('touch', element)" v-if="hasTouchScreen" class="card border-2 flex flex-col gap-4" :class="ring('touch')">
          <h2 class="text-xl font-semibold text-slate-900 dark:text-white">Controls on screen</h2>
          <ChoiceBar v-model="settings.touch" :options="touches" />
        </section>

        <section :ref="(element: any) => tiles.keep('microphone', element)" class="card border-2 flex flex-row items-center gap-4" :class="ring('microphone')">
          <div class="flex flex-1 flex-col gap-1">
            <h2 class="text-xl font-semibold text-slate-900 dark:text-white">Microphone</h2>
            <p class="text-sm text-slate-600 dark:text-slate-400">
              Experimental: sends your voice to the console. Used from the next stream.
            </p>
          </div>
          <ToggleSwitch v-model="settings.microphone" name="Microphone" />
        </section>

        <section v-if="hasKeyboard" class="card flex flex-col gap-4">
          <div class="flex flex-row items-center gap-4">
            <h2 class="flex-1 text-xl font-semibold text-slate-900 dark:text-white">Keyboard</h2>
            <button v-if="keysChanged" :ref="(element: any) => tiles.keep('resetKeys', element)" class="btn btn-quiet border-2" :class="buttonRing('resetKeys')" @tap="resetKeys">Reset</button>
          </div>
          <p class="text-sm text-slate-600 dark:text-slate-400">
            Works as a controller, in games and in Rove. Escape opens Rove’s menu. Choose one, then press its new key.
          </p>
          <div class="grid grid-cols-[repeat(auto-fill,minmax(260,1fr))] gap-3">
            <button
              v-for="action in KEY_ACTIONS"
              :key="action.id"
              :ref="(element: any) => tiles.keep(`key-${action.id}`, element)"
              class="btn border-2"
              :class="[waitingKey === action.id ? 'btn-main' : 'btn-quiet', buttonRing(`key-${action.id}`)]"
              @tap="chooseKey(action.id)"
            >
              {{ waitingKey === action.id ? `Press a key for ${action.name}` : `${action.name}: ${keysOf(action).map(keyName).join(' or ') || 'none'}` }}
            </button>
          </div>
        </section>

        <button
          v-for="item in goodbyes"
          :key="item.id"
          :ref="(element: any) => tiles.keep(item.id, element)"
          class="btn border-2 bg-red-600/10 text-red-700 active:bg-red-600/25 dark:bg-red-500/15 dark:text-red-300"
          :class="buttonRing(item.id)"
          @tap="item.run"
        >
          {{ item.name }}
        </button>
      </main>
    </Scroll>
  </Page>
</template>
