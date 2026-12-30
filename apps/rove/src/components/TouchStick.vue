<script lang="ts" setup>
import { ref } from 'nativescript-vue';
import { touchStick } from '../lib/touch';

const props = defineProps<{ stick: 0 | 1 }>();
const SIZE = 128;
const REACH = 44;
const knob = ref({ x: 0, y: 0 });

function touch(event: any) {
  let x = 0;
  let y = 0;
  if (event.action === 'down' || event.action === 'move') {
    x = (event.getX() - SIZE / 2) / REACH;
    y = (event.getY() - SIZE / 2) / REACH;
    const length = Math.hypot(x, y);
    if (length > 1) {
      x /= length;
      y /= length;
    }
  }
  knob.value = { x: x * REACH, y: y * REACH };
  touchStick(props.stick, x, y);
}
</script>

<template>
  <div class="flex size-32 items-center justify-center rounded-full border-2 border-white/30 bg-black/30" @touch="touch">
    <div class="size-14 rounded-full bg-white/50" :translateX="knob.x" :translateY="knob.y" />
  </div>
</template>
