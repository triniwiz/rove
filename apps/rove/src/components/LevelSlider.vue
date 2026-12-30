<script lang="ts" setup>
import { computed } from 'nativescript-vue';
import { holdTouches } from '../lib/device';

const props = withDefaults(defineProps<{ name: string; modelValue: number; max?: number; step?: number; focused?: boolean; dimmed?: boolean }>(), {
  max: 1,
  step: 0.05,
});
const emit = defineEmits<{ 'update:modelValue': [value: number] }>();
const KNOB = 24;
const part = computed(() => Math.max(0, Math.min(1, props.modelValue / props.max)));

function touch(event: any) {
  if (event.action !== 'down' && event.action !== 'move') {
    return;
  }
  if (event.action === 'down') {
    holdTouches(event.view);
  }
  const width = event.view.getActualSize().width - KNOB;
  const at = Math.max(0, Math.min(1, (event.getX() - KNOB / 2) / width));
  const value = Number((Math.round((at * props.max) / props.step) * props.step).toFixed(2));
  if (value !== props.modelValue) {
    emit('update:modelValue', value);
  }
}
</script>

<template>
  <div
    class="relative h-11 flex-1 rounded-full border-2"
    :class="focused ? 'border-white' : 'border-transparent'"
    :accessible="true"
    accessibilityRole="adjustable"
    :accessibilityLabel="name"
    :accessibilityValue="`${Math.round(part * 100)}%`"
    @touch="touch"
  >
    <div class="absolute left-0 right-0 top-4 h-2 rounded-full bg-slate-400/40" />
    <div class="absolute left-0 top-4 h-2 rounded-full" :class="dimmed ? 'bg-slate-400' : 'bg-emerald-500'" :style="{ width: `${part * 100}%` }" />
    <div
      class="absolute top-2 size-6 rounded-full border border-slate-300 bg-white"
      :style="{ left: `${part * 100}%` }"
      :translateX="-KNOB * part"
    />
  </div>
</template>
