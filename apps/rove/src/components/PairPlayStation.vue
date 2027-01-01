<script lang="ts" setup>
import { computed, onUnmounted, ref, $navigateBack } from 'nativescript-vue';
import { Utils } from '@nativescript/core';
import { request, type Console } from '@rove/native';
import { describe } from '../lib/account';
import { watchNavigation } from '../lib/gamepads';
import { setTyping } from '../lib/keyboard';
import { finishPlayStationSignIn, pairPlayStation, playStationSignedIn } from '../lib/playstation';
import ConsoleArt from './ConsoleArt.vue';
import Spinner from './Spinner.vue';

const props = defineProps<{ console: Console }>();
const hasBrowser = __APPLE__ || __ANDROID__;
const signIn = ref<{ page: string; redirect: string } | null>(null);
const text = ref('');
const working = ref(false);
const problem = ref('');
const browsing = computed(() => hasBrowser && !!signIn.value);
let caught = false;

async function attempt(work: () => Promise<unknown>) {
  if (working.value) {
    return;
  }
  working.value = true;
  problem.value = '';
  try {
    await work();
  } catch (e) {
    problem.value = describe(e);
  } finally {
    working.value = false;
  }
}

const startSignIn = () =>
  attempt(async () => {
    caught = false;
    const started = await request('startPlayStationSignIn');
    if (!hasBrowser) {
      Utils.openUrl(started.page);
    }
    signIn.value = started;
  });

const finishSignIn = (address: string) =>
  attempt(async () => {
    try {
      await finishPlayStationSignIn(address);
    } finally {
      signIn.value = null;
      text.value = '';
    }
  });

function watchPage({ url }: { url?: string }) {
  if (!caught && signIn.value && url?.startsWith(signIn.value.redirect)) {
    caught = true;
    finishSignIn(url);
  }
}

const pair = () =>
  attempt(async () => {
    await pairPlayStation(props.console, text.value);
    leave();
  });

function send() {
  if (text.value) {
    playStationSignedIn.value ? pair() : finishSignIn(text.value);
  }
}

function leave() {
  $navigateBack();
}

const stopNavigation = watchNavigation({
  onAccept: () => !playStationSignedIn.value && !signIn.value && startSignIn(),
  onBack: leave,
});
onUnmounted(() => {
  stopNavigation();
  setTyping(false);
});
</script>

<template>
  <Page actionBarHidden="true">
    <div class="relative h-full w-full">
      <Scroll>
        <main class="mx-auto flex w-full max-w-2xl flex-col gap-6 px-5 py-8">
          <header class="flex flex-row items-center gap-3">
            <h1 class="grow text-3xl font-bold text-slate-900 dark:text-white">Pair {{ props.console.deviceName }}</h1>
            <button class="btn btn-quiet" @tap="leave">Back</button>
          </header>
          <ConsoleArt shape="ps5" :on="playStationSignedIn" />

          <section class="card flex flex-col items-start gap-4">
            <template v-if="!playStationSignedIn">
              <h2 class="text-2xl font-bold text-slate-900 dark:text-white">Sign in to PlayStation</h2>
              <p class="text-base text-slate-600 dark:text-slate-400">
                Your console only pairs with the account that is signed in on it. Rove keeps the account’s number, and not your password.
              </p>
              <template v-if="signIn && !hasBrowser">
                <p class="text-base text-slate-600 dark:text-slate-400">
                  After signing in you end up on an almost empty page. Copy its whole address and paste it here.
                </p>
                <input
                  :value="text"
                  type="text"
                  placeholder="https://…"
                  class="w-full rounded-2xl border border-slate-300 bg-white px-5 py-3 text-base text-slate-900 dark:border-white/15 dark:bg-white/10 dark:text-white"
                  @focus="setTyping(true)"
                  @blur="setTyping(false)"
                  @input="text = $event.target.value.trim()"
                />
                <button class="btn btn-main" :isEnabled="!!text && !working" @tap="send">{{ working ? 'One moment…' : 'Continue' }}</button>
              </template>
              <button v-else class="btn btn-main" :isEnabled="!working" @tap="startSignIn">{{ working ? 'One moment…' : 'Sign in' }}</button>
            </template>

            <template v-else>
              <h2 class="text-2xl font-bold text-slate-900 dark:text-white">Enter the code from your PS5</h2>
              <p class="text-base text-slate-600 dark:text-slate-400">
                On the console, open Settings › System › Remote Play. Turn on Enable Remote Play, then choose Pair Device.
              </p>
              <input
                :value="text"
                type="text"
                inputmode="numeric"
                placeholder="1234 5678"
                class="w-full rounded-2xl border border-slate-300 bg-white px-5 py-3 text-2xl text-slate-900 dark:border-white/15 dark:bg-white/10 dark:text-white"
                @focus="setTyping(true)"
                @blur="setTyping(false)"
                @input="text = $event.target.value.trim()"
                @keydown="$event.key === 'Enter' && send()"
              />
              <button class="btn btn-main" :isEnabled="!!text && !working" @tap="send">{{ working ? 'Pairing…' : 'Pair' }}</button>
            </template>
            <p v-if="problem" class="text-base text-red-600 dark:text-red-400">{{ problem }}</p>
          </section>
        </main>
      </Scroll>

      <div v-if="browsing" class="absolute inset-0 flex flex-col bg-white dark:bg-slate-950">
        <div class="flex flex-row items-center justify-between px-5 py-3">
          <div class="flex flex-row items-center gap-3">
            <Spinner v-if="working" />
            <span class="text-base font-semibold text-slate-900 dark:text-white">Sign in to PlayStation</span>
          </div>
          <button class="btn btn-quiet" @tap="signIn = null">Cancel</button>
        </div>
        <WebView class="w-full flex-1" :src="signIn!.page" @loadStarted="watchPage" @loadFinished="watchPage" />
      </div>
    </div>
  </Page>
</template>
