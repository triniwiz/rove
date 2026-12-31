<script lang="ts" setup>
import { computed, onUnmounted, ref, $navigateBack } from 'nativescript-vue';
import { signOut } from '../lib/account';
import { watchButtons, watchNavigation } from '../lib/gamepads';
import { hasTouchScreen, isMac } from '../lib/device';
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
const hasKeyboard = __APPLE__ || __WINDOWS__;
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

const stopNavigation = watchNavigation({
  onConnected: (value) => (connected.value = value),
  // The press that was just assigned may be B.
  onBack: () => waitingFor.value === null && !waitingKey.value && Date.now() - assignedAt > 500 && leave(),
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
          <button class="btn btn-quiet" @tap="leave">Done</button>
        </header>

        <section class="card flex flex-col gap-4">
          <h2 class="text-xl font-semibold text-slate-900 dark:text-white">Picture</h2>
          <ChoiceBar v-model="settings.quality" :options="qualities" />
          <p class="text-sm text-slate-600 dark:text-slate-400">{{ QUALITIES[settings.quality].text }}. Used from the next stream.</p>
        </section>

        <section class="card flex flex-row items-center gap-4">
          <div class="flex flex-1 flex-col gap-1">
            <h2 class="text-xl font-semibold text-slate-900 dark:text-white">Stream details</h2>
            <p class="text-sm text-slate-600 dark:text-slate-400">Keep the frame rate and delay on screen.</p>
          </div>
          <ToggleSwitch v-model="settings.showStats" name="Stream details" />
        </section>

        <section v-if="canFillScreen" class="card flex flex-row items-center gap-4">
          <div class="flex flex-1 flex-col gap-1">
            <h2 class="text-xl font-semibold text-slate-900 dark:text-white">Full screen</h2>
            <p class="text-sm text-slate-600 dark:text-slate-400">Fill the screen, without a window. F11 does the same.</p>
          </div>
          <ToggleSwitch v-model="settings.fullScreen" name="Full screen" />
        </section>

        <section class="card flex flex-col gap-4">
          <h2 class="text-xl font-semibold text-slate-900 dark:text-white">Vibration</h2>
          <div class="flex flex-row items-center gap-4">
            <LevelSlider v-model="settings.rumble" name="Vibration" />
            <span class="w-14 text-right text-base text-slate-600 dark:text-slate-300">{{ settings.rumble ? `${Math.round(settings.rumble * 100)}%` : 'Off' }}</span>
          </div>
        </section>

        <section class="card flex flex-col gap-4">
          <div class="flex flex-row items-center gap-4">
            <h2 class="flex-1 text-xl font-semibold text-slate-900 dark:text-white">Buttons</h2>
            <button v-if="mapped" class="btn btn-quiet" @tap="resetButtons">Reset</button>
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
              class="btn"
              :class="waitingFor === i ? 'btn-main' : 'btn-quiet'"
              :isEnabled="connected"
              @tap="choose(i)"
            >
              {{ waitingFor === i ? `Press a button for ${name}` : settings.buttons[i] === i ? name : `${name}: ${BUTTONS[settings.buttons[i]]}` }}
            </button>
          </div>
        </section>

        <section v-if="isMac" class="card flex flex-col gap-4">
          <h2 class="text-xl font-semibold text-slate-900 dark:text-white">Mouse</h2>
          <div class="flex flex-row items-center gap-4">
            <LevelSlider v-model="settings.mouse" name="Mouse" :max="MAX_MOUSE" :step="0.1" />
            <span class="w-14 text-right text-base text-slate-600 dark:text-slate-300">{{ settings.mouse ? `${Math.round(settings.mouse * 100)}%` : 'Off' }}</span>
          </div>
          <p class="text-sm text-slate-600 dark:text-slate-400">
            Click the picture to turn the camera with the mouse. The buttons are the triggers, and Escape lets go.
          </p>
        </section>

        <section v-if="hasTouchScreen" class="card flex flex-col gap-4">
          <h2 class="text-xl font-semibold text-slate-900 dark:text-white">Controls on screen</h2>
          <ChoiceBar v-model="settings.touch" :options="touches" />
        </section>

        <section class="card flex flex-row items-center gap-4">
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
            <button v-if="keysChanged" class="btn btn-quiet" @tap="resetKeys">Reset</button>
          </div>
          <p class="text-sm text-slate-600 dark:text-slate-400">
            Works as a controller, in games and in Rove. Escape opens Rove’s menu. Choose one, then press its new key.
          </p>
          <div class="grid grid-cols-[repeat(auto-fill,minmax(260,1fr))] gap-3">
            <button
              v-for="action in KEY_ACTIONS"
              :key="action.id"
              class="btn"
              :class="waitingKey === action.id ? 'btn-main' : 'btn-quiet'"
              @tap="chooseKey(action.id)"
            >
              {{ waitingKey === action.id ? `Press a key for ${action.name}` : `${action.name}: ${keysOf(action).map(keyName).join(' or ') || 'none'}` }}
            </button>
          </div>
        </section>

        <button class="btn bg-red-600/10 text-red-700 active:bg-red-600/25 dark:bg-red-500/15 dark:text-red-300" @tap="(signOut(), leave())">Sign out</button>
      </main>
    </Scroll>
  </Page>
</template>
