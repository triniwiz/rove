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

const stopNavigation = watchNavigation({ onBack: () => emit('back') });
onUnmounted(() => {
  stopNavigation();
  setTyping(false);
});
</script>

<template>
  <div class="absolute left-0 right-0 top-0 flex flex-col items-center gap-3 bg-black/80 px-5 py-5">
    <span class="text-center text-sm text-slate-300">{{ result }}</span>
    <div class="flex w-full max-w-3xl flex-row flex-wrap items-center justify-center gap-3">
      <input
        :value="text"
        type="text"
        placeholder="Text for your Xbox"
        class="grow basis-72 rounded-2xl border border-slate-700 bg-slate-900 px-5 py-3 text-lg text-white placeholder:text-slate-400"
        @focus="setTyping(true)"
        @blur="setTyping(false)"
        @input="text = $event.target.value"
        @keydown="$event.key === 'Enter' && send()"
      />
      <button class="btn btn-main" :isEnabled="!sending" @tap="send">{{ sending ? 'Sending…' : 'Send' }}</button>
      <button class="btn bg-white/15 text-white active:bg-white/30" @tap="emit('back')">Back</button>
    </div>
  </div>
</template>
