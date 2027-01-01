<script lang="ts" setup>
import { computed, onUnmounted, ref } from 'nativescript-vue';
import { playStationOnline, signedIn } from '../lib/account';
import { useConfirm } from '../lib/focus';
import { canFillScreen } from '../lib/fullScreen';
import { watchNavigation } from '../lib/gamepads';
import { settings } from '../lib/settings';
import LevelSlider from './LevelSlider.vue';
import ToggleSwitch from './ToggleSwitch.vue';

const props = defineProps<{ name: string; playStation: boolean; details: string; muted: boolean; talking: boolean | null; controller: boolean; connected: boolean }>();
const emit = defineEmits<{
  'update:muted': [value: boolean];
  'update:talking': [value: boolean];
  home: [];
  touchpad: [];
  games: [];
  friends: [];
  type: [];
  turnOff: [];
  leave: [];
  close: [];
}>();

interface Item {
  id: string;
  name: string;
  run?: () => void;
  change?: (step: number) => void;
}

const { asking: turningOff, press: turnOff } = useConfirm(() => emit('turnOff'));
const focused = ref({ row: 0, column: 0 });

const actions: Item[] = props.playStation ? [
  { id: 'home', name: 'PS button', run: () => emit('home') },
  { id: 'touchpad', name: 'Touchpad', run: () => emit('touchpad') },
  ...(signedIn.value || playStationOnline.value ? [{ id: 'friends', name: 'Friends', run: () => emit('friends') }] : []),
] : [
  { id: 'home', name: 'Xbox button', run: () => emit('home') },
  { id: 'games', name: 'Games', run: () => emit('games') },
  { id: 'friends', name: 'Friends', run: () => emit('friends') },
  { id: 'type', name: 'Type', run: () => emit('type') },
];
const switches = computed(() => [
  { id: 'sound', name: 'Sound', on: !props.muted, run: () => emit('update:muted', !props.muted) },
  ...(props.talking === null
    ? []
    : [{ id: 'microphone', name: 'Microphone', on: props.talking, run: () => emit('update:talking', !props.talking) }]),
  { id: 'details', name: 'Stream details', on: settings.showStats, run: () => (settings.showStats = !settings.showStats) },
  ...(canFillScreen
    ? [{ id: 'fullScreen', name: 'Full screen', on: settings.fullScreen, run: () => (settings.fullScreen = !settings.fullScreen) }]
    : []),
]);
const endings = computed<Item[]>(() => [
  { id: 'off', name: turningOff.value ? 'Really turn it off?' : props.playStation ? 'Rest mode' : 'Turn off Xbox', run: turnOff },
  { id: 'leave', name: 'Disconnect', run: () => emit('leave') },
]);
const rows = computed<Item[][]>(() => [
  actions,
  [{ id: 'volume', name: 'Volume', change: (step) => setVolume(settings.volume + step * 0.05) }],
  ...(props.connected ? [[{ id: 'vibration', name: 'Vibration', change: (step: number) => (settings.rumble = level(settings.rumble + step * 0.05)) }]] : []),
  switches.value,
  endings.value,
]);
const current = computed(() => {
  const row = rows.value[Math.min(focused.value.row, rows.value.length - 1)];
  return row[Math.min(focused.value.column, row.length - 1)];
});
const isFocused = (id: string) => props.controller && current.value.id === id;

const level = (value: number) => Number(Math.max(0, Math.min(1, value)).toFixed(2));

function setVolume(value: number) {
  settings.volume = level(value);
  if (props.muted) {
    emit('update:muted', false);
  }
}

onUnmounted(
  watchNavigation({
    onMove(dx, dy) {
      if (dx && current.value.change) {
        current.value.change(dx);
        return;
      }
      const row = Math.max(0, Math.min(rows.value.length - 1, focused.value.row + dy));
      const column = dy ? 0 : Math.max(0, Math.min(rows.value[row].length - 1, focused.value.column + dx));
      focused.value = { row, column };
    },
    onAccept: () => current.value.run?.(),
    onBack: () => emit('close'),
    onEscape: () => {},
  }),
);
</script>

<template>
  <div class="absolute bottom-0 left-0 right-0 flex flex-col items-center px-3 pb-3">
    <div class="flex w-full max-w-2xl flex-col gap-4 rounded-3xl glass border border-white/10 p-5 landscape:gap-2 landscape:p-4">
      <div class="flex flex-row items-center gap-3">
        <div class="flex flex-1 flex-col">
          <span class="text-lg font-semibold text-white">{{ name }}</span>
          <span v-if="details" class="text-xs text-slate-400">{{ details }}</span>
          <span v-if="connected" class="text-xs text-slate-300">The controller moves this menu. Press {{ playStation ? '◯' : 'B' }} to go back to the game.</span>
        </div>
        <button class="rounded-full bg-white/10 px-4 py-2 text-sm font-semibold text-white active:bg-white/25" @tap="emit('close')">Close</button>
      </div>

      <div class="flex flex-row flex-wrap gap-2">
        <button
          v-for="(action, i) in actions"
          :key="action.id"
          class="btn flex-1 basis-32 border-2 text-center text-white"
          :class="[i ? 'bg-white/10 active:bg-white/25' : 'btn-main', isFocused(action.id) ? 'border-white' : 'border-transparent']"
          @tap="action.run!()"
        >
          {{ action.name }}
        </button>
      </div>

      <div class="flex flex-row flex-wrap gap-x-6">
        <div class="flex flex-1 basis-64 flex-row items-center gap-3">
          <span class="w-20 text-base text-white">Volume</span>
          <LevelSlider name="Volume" :modelValue="settings.volume" :dimmed="muted" :focused="isFocused('volume')" @update:modelValue="setVolume" />
          <span class="w-12 text-right text-sm text-slate-300">{{ muted ? 'Muted' : `${Math.round(settings.volume * 100)}%` }}</span>
        </div>
        <div v-if="connected" class="flex flex-1 basis-64 flex-row items-center gap-3">
          <span class="w-20 text-base text-white">Vibration</span>
          <LevelSlider v-model="settings.rumble" name="Vibration" :focused="isFocused('vibration')" />
          <span class="w-12 text-right text-sm text-slate-300">{{ settings.rumble ? `${Math.round(settings.rumble * 100)}%` : 'Off' }}</span>
        </div>
      </div>

      <div class="flex flex-row flex-wrap gap-x-6">
        <div v-for="item in switches" :key="item.id" class="flex flex-row items-center gap-2">
          <span class="text-base text-white">{{ item.name }}</span>
          <ToggleSwitch :name="item.name" :modelValue="item.on" :focused="isFocused(item.id)" @update:modelValue="item.run()" />
        </div>
      </div>

      <div class="flex flex-row flex-wrap gap-2">
        <button
          v-for="item in endings"
          :key="item.id"
          class="btn flex-1 basis-32 border-2 text-center"
          :class="[
            item.id === 'off' && turningOff ? 'bg-red-600 text-white' : 'bg-white/10 text-red-300 active:bg-white/25',
            isFocused(item.id) ? 'border-white' : 'border-transparent',
          ]"
          @tap="item.run!()"
        >
          {{ item.name }}
        </button>
      </div>
    </div>
  </div>
</template>
