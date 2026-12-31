<script lang="ts" setup>
import { computed, onUnmounted, ref } from 'nativescript-vue';
import type { Console, Game } from '@rove/native';
import { modelOf } from '../lib/consoles';
import { softCover } from '../lib/games';
import ConsoleArt from './ConsoleArt.vue';

const props = defineProps<{ console: Console; game?: Game; step: 0 | 1; status: string }>();
const emit = defineEmits<{ cancel: [] }>();
const SLOW_AFTER_MS = 12_000;

const art = computed(() => props.game?.image && softCover(props.game.image));
const slow = ref(false);
const timer = setTimeout(() => (slow.value = true), SLOW_AFTER_MS);
onUnmounted(() => clearTimeout(timer));

function segment(i: number) {
  if (i < props.step) {
    return 'bg-emerald-500';
  }
  return i === props.step ? 'bg-emerald-500 animate-breathe' : 'bg-white/20';
}
</script>

<template>
  <div class="absolute inset-0 bg-slate-950">
    <img v-if="art" :src="art" class="absolute inset-0 h-full w-full object-cover opacity-30" />
    <div class="absolute inset-0 flex flex-col items-center justify-center gap-5 px-8 landscape:gap-3">
      <div class="relative flex size-56 items-center justify-center landscape:size-48">
        <div class="absolute inset-0 animate-ring rounded-full opacity-0 border-2 border-emerald-400" />
        <div class="absolute inset-0 animate-ring-late rounded-full opacity-0 border-2 border-emerald-400" />
        <ConsoleArt :shape="modelOf(props.console).shape" :on="step > 0" plain />
      </div>
      <span class="text-center text-xl font-semibold text-white">{{ status }}</span>
      <div class="flex w-40 flex-row gap-2">
        <div v-for="i in 2" :key="i" class="h-1 flex-1 rounded-full" :class="segment(i - 1)" />
      </div>
      <span v-if="slow" class="text-center text-sm text-slate-400">This is taking longer than usual.</span>
      <button class="btn bg-white/15 text-white active:bg-white/30" @tap="emit('cancel')">Cancel</button>
    </div>
  </div>
</template>
