<script lang="ts" setup>
import type { Shape } from '../lib/consoles';

defineProps<{ shape: Shape; on: boolean; plain?: boolean }>();
</script>

<template>
  <div class="flex items-center justify-center" :class="plain ? '' : 'h-44 w-full rounded-2xl bg-slate-200 dark:bg-slate-700'">
    <div v-if="shape === 'series-x'" class="relative h-36 w-18 rounded-md border border-neutral-600 bg-neutral-900">
      <div class="absolute left-1 right-1 top-1 h-1 rounded-full bg-emerald-600" />
      <div class="absolute left-2 top-4 size-3 rounded-full" :class="on ? 'bg-white' : 'bg-neutral-600'" />
      <div class="absolute bottom-4 left-3 h-14 w-1 rounded-full bg-neutral-700" />
      <div class="absolute bottom-4 right-3 h-1 w-2 rounded-full bg-neutral-700" />
    </div>

    <div v-else-if="shape === 'series-s'" class="relative h-34 w-18 rounded-md border border-neutral-300 bg-neutral-50">
      <div class="absolute left-2 top-2 size-3 rounded-full" :class="on ? 'bg-emerald-500' : 'bg-neutral-300'" />
      <div class="absolute left-2 top-10 flex size-14 items-center justify-center rounded-full bg-neutral-900">
        <div class="flex size-10 items-center justify-center rounded-full border border-neutral-700">
          <div class="size-5 rounded-full border border-neutral-700" />
        </div>
      </div>
      <div class="absolute bottom-3 right-3 h-1 w-2 rounded-full bg-neutral-400" />
    </div>

    <div v-else-if="shape === 'ps5'" class="relative h-36 w-20">
      <div class="absolute bottom-0 left-3 right-3 top-2 rounded-md bg-neutral-900" />
      <div class="absolute bottom-0 left-0 top-0 w-7 rounded-bl-md rounded-tl-3xl border border-neutral-300 bg-neutral-50" />
      <div class="absolute bottom-0 right-0 top-0 w-7 rounded-br-md rounded-tr-3xl border border-neutral-300 bg-neutral-50" />
      <div class="absolute bottom-4 left-7 top-4 w-1 rounded-full" :class="on ? 'bg-sky-400' : 'bg-neutral-700'" />
      <div class="absolute bottom-4 right-7 top-4 w-1 rounded-full" :class="on ? 'bg-sky-400' : 'bg-neutral-700'" />
    </div>

    <div v-else-if="shape === 'one-x'" class="relative h-13 w-46 rounded-sm border border-neutral-600 bg-neutral-900">
      <div class="absolute left-0 right-0 bottom-3 h-1 bg-neutral-700" />
      <div class="absolute right-3 top-3 size-3 rounded-full" :class="on ? 'bg-white' : 'bg-neutral-600'" />
    </div>

    <div v-else-if="shape === 'one-s'" class="relative h-14 w-44 rounded-sm border border-neutral-300 bg-neutral-50">
      <div class="absolute left-3 top-4 h-1 w-20 rounded-full bg-neutral-400" />
      <div class="absolute right-3 top-3 size-3 rounded-full" :class="on ? 'bg-emerald-500' : 'bg-neutral-300'" />
      <div class="absolute left-0 right-0 bottom-0 h-4 bg-neutral-300" />
    </div>

    <div v-else class="relative h-16 w-48 rounded-sm border border-neutral-600 bg-neutral-900">
      <div class="absolute top-0 bottom-0 left-0 w-24 bg-neutral-800" />
      <div class="absolute left-3 top-7 h-1 w-18 rounded-full bg-neutral-600" />
      <div class="absolute right-3 top-6 size-3 rounded-full" :class="on ? 'bg-white' : 'bg-neutral-600'" />
    </div>
  </div>
</template>
