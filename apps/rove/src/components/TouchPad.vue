<script lang="ts" setup>
import { onUnmounted, reactive } from 'nativescript-vue';
import { showTouchPad, touchButton } from '../lib/touch';
import TouchStick from './TouchStick.vue';

const props = defineProps<{ playStation: boolean }>();
const pressed = reactive<Record<number, boolean>>({});
const TOP = (props.playStation
  ? [
      [
        [6, 'L2'],
        [4, 'L1'],
      ],
      [
        [8, 'Create'],
        [17, 'Pad'],
        [16, 'PS'],
        [9, 'Options'],
      ],
      [
        [5, 'R1'],
        [7, 'R2'],
      ],
    ]
  : [
  [
    [6, 'LT'],
    [4, 'LB'],
  ],
  [
    [8, 'View'],
    [16, 'Xbox'],
    [9, 'Menu'],
  ],
  [
    [5, 'RB'],
    [7, 'RT'],
  ],
]) as [number, string][][];
/** On a narrow screen, the middle ones get their own row. */
const TOP_PLACES = ['order-1', 'order-3 w-full justify-center landscape:order-2 landscape:w-auto', 'order-2 landscape:order-3'];
const DPAD = [
  [12, 'rotate-0', 'left-12 top-0'],
  [14, '-rotate-90', 'left-0 top-12'],
  [15, 'rotate-90', 'left-24 top-12'],
  [13, 'rotate-180', 'left-12 top-24'],
] as [number, string, string][];
const FACE = (props.playStation
  ? [
      [3, '△', 'left-12 top-0', 'text-emerald-300'],
      [2, '□', 'left-0 top-12', 'text-pink-300'],
      [1, '○', 'left-24 top-12', 'text-red-300'],
      [0, '✕', 'left-12 top-24', 'text-sky-300'],
    ]
  : [
  [3, 'Y', 'left-12 top-0', 'text-amber-300'],
  [2, 'X', 'left-0 top-12', 'text-sky-300'],
  [1, 'B', 'left-24 top-12', 'text-red-300'],
  [0, 'A', 'left-12 top-24', 'text-emerald-300'],
]) as [number, string, string, string][];

showTouchPad(true);
onUnmounted(() => showTouchPad(false));

function touch(button: number, event: any) {
  if (event.action === 'move') {
    return;
  }
  const down = event.action === 'down';
  pressed[button] = down;
  touchButton(button, down);
}
const shade = (button: number) => (pressed[button] ? 'bg-white/50' : 'bg-black/30');
</script>

<template>
  <div class="absolute left-0 right-0 top-0 flex flex-row flex-wrap items-start justify-between gap-3 px-6 py-4">
    <div v-for="(group, i) in TOP" :key="i" class="flex flex-row gap-3" :class="TOP_PLACES[i]">
      <div
        v-for="[button, name] in group"
        :key="button"
        class="flex h-11 w-16 items-center justify-center rounded-xl border-2 border-white/30"
        :class="shade(button)"
        @touch="touch(button, $event)"
      >
        <span class="text-sm font-semibold text-white">{{ name }}</span>
      </div>
    </div>
  </div>
  <div class="absolute bottom-4 left-6 flex flex-col items-center gap-6 landscape:flex-row landscape:items-end">
    <TouchStick :stick="0" />
    <div class="relative size-36">
      <div
        v-for="[button, turn, place] in DPAD"
        :key="button"
        class="absolute flex size-12 items-center justify-center rounded-lg border-2 border-white/30"
        :class="[place, shade(button)]"
        @touch="touch(button, $event)"
      >
        <span class="text-base text-white" :class="turn">▲</span>
      </div>
    </div>
  </div>
  <div class="absolute bottom-4 right-6 flex flex-col-reverse items-center gap-6 landscape:flex-row landscape:items-end">
    <TouchStick :stick="1" />
    <div class="relative size-36">
      <div
        v-for="[button, name, place, color] in FACE"
        :key="button"
        class="absolute flex size-12 items-center justify-center rounded-full border-2 border-white/30"
        :class="[place, shade(button)]"
        @touch="touch(button, $event)"
      >
        <span class="text-lg font-bold" :class="color">{{ name }}</span>
      </div>
    </div>
  </div>
</template>
