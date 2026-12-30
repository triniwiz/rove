<script lang="ts" setup>
import { computed, onUnmounted, ref, $navigateBack } from 'nativescript-vue';
import { watchButtons, watchNavigation } from '../lib/gamepads';
import { hasTouchScreen, isMac } from '../lib/device';
import { assignKey, KEY_ACTIONS, keyName, keysOf, nextKey, resetKeys } from '../lib/keyboard';
import {
  assignButton,
  BUTTONS,
  isMapped,
  MOUSE_SPEEDS,
  QUALITIES,
  resetButtons,
  RUMBLES,
  settings,
  TOUCH,
  type Quality,
  type Touch,
} from '../lib/settings';

const waitingFor = ref<number | null>(null);
const connected = ref(false);
const hasKeyboard = __APPLE__;
const mapped = computed(isMapped);
const touches = Object.entries(TOUCH) as [Touch, string][];
const waitingKey = ref('');
const keysChanged = computed(() => Object.keys(settings.keys).length > 0);
const qualities = Object.entries(QUALITIES) as [Quality, (typeof QUALITIES)[Quality]][];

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
          <div class="flex flex-row flex-wrap gap-3">
            <button
              v-for="[key, quality] in qualities"
              :key="key"
              class="btn"
              :class="settings.quality === key ? 'btn-main' : 'btn-quiet'"
              @tap="settings.quality = key"
            >
              {{ quality.name }}
            </button>
          </div>
          <p class="text-sm text-slate-600 dark:text-slate-400">{{ QUALITIES[settings.quality].text }}. Used from the next stream.</p>
        </section>

        <section class="card flex flex-row items-center gap-4">
          <div class="flex flex-1 flex-col gap-1">
            <h2 class="text-xl font-semibold text-slate-900 dark:text-white">Stream details</h2>
            <p class="text-sm text-slate-600 dark:text-slate-400">Keep the frame rate and delay on screen.</p>
          </div>
          <button class="btn" :class="settings.showStats ? 'btn-main' : 'btn-quiet'" @tap="settings.showStats = !settings.showStats">
            {{ settings.showStats ? 'On' : 'Off' }}
          </button>
        </section>

        <section class="card flex flex-col gap-4">
          <h2 class="text-xl font-semibold text-slate-900 dark:text-white">Vibration</h2>
          <div class="flex flex-row flex-wrap gap-3">
            <button
              v-for="option in RUMBLES"
              :key="option.name"
              class="btn"
              :class="settings.rumble === option.value ? 'btn-main' : 'btn-quiet'"
              @tap="settings.rumble = option.value"
            >
              {{ option.name }}
            </button>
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
          <div class="flex flex-row flex-wrap gap-3">
            <button
              v-for="option in MOUSE_SPEEDS"
              :key="option.name"
              class="btn"
              :class="settings.mouse === option.value ? 'btn-main' : 'btn-quiet'"
              @tap="settings.mouse = option.value"
            >
              {{ option.name }}
            </button>
          </div>
          <p class="text-sm text-slate-600 dark:text-slate-400">
            Click the picture to turn the camera with the mouse. The buttons are the triggers, and Escape lets go.
          </p>
        </section>

        <section v-if="hasTouchScreen" class="card flex flex-col gap-4">
          <h2 class="text-xl font-semibold text-slate-900 dark:text-white">Controls on screen</h2>
          <div class="flex flex-row flex-wrap gap-3">
            <button
              v-for="[key, name] in touches"
              :key="key"
              class="btn"
              :class="settings.touch === key ? 'btn-main' : 'btn-quiet'"
              @tap="settings.touch = key"
            >
              {{ name }}
            </button>
          </div>
        </section>

        <section class="card flex flex-row items-center gap-4">
          <div class="flex flex-1 flex-col gap-1">
            <h2 class="text-xl font-semibold text-slate-900 dark:text-white">Microphone</h2>
            <p class="text-sm text-slate-600 dark:text-slate-400">
              Experimental: sends your voice to the console. Used from the next stream.
            </p>
          </div>
          <button class="btn" :class="settings.microphone ? 'btn-main' : 'btn-quiet'" @tap="settings.microphone = !settings.microphone">
            {{ settings.microphone ? 'On' : 'Off' }}
          </button>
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
      </main>
    </Scroll>
  </Page>
</template>
