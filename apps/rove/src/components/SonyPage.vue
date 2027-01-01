<script lang="ts" setup>
import { onUnmounted } from 'nativescript-vue';
import { setTyping } from '../lib/keyboard';
import Spinner from './Spinner.vue';

const props = defineProps<{ page: string; redirect: string; working: boolean }>();
const emit = defineEmits<{ landed: [address: string]; cancel: [] }>();
let caught = false;

setTyping(true);
onUnmounted(() => setTyping(false));

function watchPage({ url }: { url?: string }) {
  if (!caught && url?.startsWith(props.redirect)) {
    caught = true;
    emit('landed', url);
  }
}
</script>

<template>
  <div class="absolute inset-0 flex flex-col bg-white dark:bg-slate-950">
    <div class="flex flex-row items-center justify-between px-5 py-3">
      <div class="flex flex-row items-center gap-3">
        <Spinner v-if="working" />
        <span class="text-base font-semibold text-slate-900 dark:text-white">Sign in to PlayStation</span>
      </div>
      <button class="btn btn-quiet" @tap="emit('cancel')">Cancel</button>
    </div>
    <WebView class="w-full flex-1" :src="page" @loadStarted="watchPage" @loadFinished="watchPage" />
  </div>
</template>
