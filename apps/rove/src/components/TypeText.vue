<script lang="ts" setup>
import { onUnmounted, ref } from 'nativescript-vue';
import { request, type Console } from '@rove/native';
import { describe } from '../lib/account';
import { watchNavigation } from '../lib/gamepads';
import { setTyping } from '../lib/keyboard';

const props = defineProps<{ console: Console }>();
const emit = defineEmits<{ back: [] }>();
const text = ref('');
const sending = ref(false);
const result = ref('Open a text box on your Xbox first. This replaces what is in it.');

async function send() {
  if (!text.value || sending.value) {
    return;
  }
  sending.value = true;
  try {
    await request('typeText', { console: props.console.serverId, text: text.value });
    result.value = `Sent “${text.value}”.`;
    text.value = '';
  } catch (e) {
    result.value = describe(e);
  } finally {
    sending.value = false;
  }
}

function onKey(event: { key: string }) {
  if (event.key === 'Enter') {
    send();
  } else if (event.key === 'Escape') {
    emit('back');
  }
}

const stopNavigation = watchNavigation({ onBack: () => emit('back') });
onUnmounted(() => {
  stopNavigation();
  setTyping(false);
});
</script>

<template>
  <div class="absolute left-0 right-0 top-0 flex flex-col items-center px-3 pt-3">
    <div class="flex w-full max-w-2xl flex-col gap-4 rounded-3xl glass border border-white/10 p-5 landscape:gap-2 landscape:p-4">
      <div class="flex flex-row items-center gap-3">
        <div class="flex flex-1 flex-col">
          <span class="text-lg font-semibold text-white">Type on your Xbox</span>
          <span class="text-xs text-slate-400">{{ result }}</span>
        </div>
        <button class="rounded-full bg-white/10 px-4 py-2 text-sm font-semibold text-white active:bg-white/25" @tap="emit('back')">Close</button>
      </div>
      <div class="flex flex-row items-center gap-2">
        <input
          :value="text"
          type="text"
          autofocus
          placeholder="Text for your Xbox"
          class="flex-1 rounded-2xl border border-white/15 bg-white/10 px-5 py-3 text-lg text-white placeholder:text-slate-400"
          @focus="setTyping(true)"
          @blur="setTyping(false)"
          @input="text = $event.target.value"
          @keydown="onKey($event)"
        />
        <button class="btn btn-main" :isEnabled="!sending" @tap="send">{{ sending ? 'Sending…' : 'Send' }}</button>
      </div>
    </div>
  </div>
</template>
