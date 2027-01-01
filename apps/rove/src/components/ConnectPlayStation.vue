<script lang="ts" setup>
import { onUnmounted, ref, watch, $navigateBack } from 'nativescript-vue';
import { Utils } from '@nativescript/core';
import { request } from '@rove/native';
import { describe } from '../lib/account';
import { showsWebPages } from '../lib/device';
import { watchNavigation } from '../lib/gamepads';
import { finishPlayStationOnline } from '../lib/playstation';
import { catchRedirect } from '../lib/redirect';
import SonyPage from './SonyPage.vue';

const signIn = ref<{ page: string; redirect: string } | null>(null);
const working = ref(false);
const problem = ref('');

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
    signIn.value = null;
  } finally {
    working.value = false;
  }
}

const start = () => attempt(async () => (signIn.value = await request('startPlayStationOnline')));
const finish = (address: string) =>
  attempt(async () => {
    await finishPlayStationOnline(address);
    signIn.value = null;
    $navigateBack();
  });

watch(signIn, (started, _, onCleanup) => {
  if (started && !showsWebPages) {
    onCleanup(catchRedirect(started.redirect, finish));
    Utils.openUrl(started.page);
  }
});

onUnmounted(
  watchNavigation({
    onAccept: () => !signIn.value && start(),
    onBack: () => (signIn.value ? (signIn.value = null) : $navigateBack()),
  }),
);
</script>

<template>
  <Page actionBarHidden="true">
    <div class="relative h-full w-full">
      <Scroll>
        <main class="mx-auto flex w-full max-w-2xl flex-col gap-6 px-5 py-8">
          <header class="flex flex-row items-center gap-3">
            <h1 class="grow text-3xl font-bold text-slate-900 dark:text-white">PlayStation friends and games</h1>
            <button class="btn btn-quiet" @tap="$navigateBack()">Back</button>
          </header>
          <section class="card flex flex-col items-start gap-4">
            <p class="text-base text-slate-600 dark:text-slate-400">
              See who is online, and what is installed on your PS5. Sign in on Sony’s own page. Rove never sees your password, and keeps the sign-in on this device until you sign out in Settings.
            </p>
            <p class="text-base text-slate-600 dark:text-slate-400">
              Rove isn’t made by Sony, and signs in the way the PlayStation App does. Sony doesn’t officially allow that, so Rove asks its service for as little as it can.
            </p>
            <template v-if="signIn && !showsWebPages">
              <p class="text-base text-slate-600 dark:text-slate-400">
                Sign in on the page in your browser. When the browser asks whether to open Rove, allow it.
              </p>
              <button class="btn btn-quiet" @tap="signIn = null">Cancel</button>
            </template>
            <button v-else class="btn btn-main" :isEnabled="!working" @tap="start">{{ working ? 'One moment…' : 'Sign in' }}</button>
            <p v-if="problem" class="text-base text-red-600 dark:text-red-400">{{ problem }}</p>
          </section>
        </main>
      </Scroll>
      <SonyPage v-if="signIn && showsWebPages" :page="signIn.page" :redirect="signIn.redirect" :working="working" @landed="finish" @cancel="signIn = null" />
    </div>
  </Page>
</template>
