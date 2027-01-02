<script lang="ts" setup>
import { computed, onMounted, ref, watch, $navigateTo } from 'nativescript-vue';
import { Utils } from '@nativescript/core';
import type { Console } from '@rove/native';
import {
  cancelSignIn,
  consoles,
  copied,
  copyCode,
  error,
  loadConsoles,
  loading,
  playStationOnline,
  signedIn,
  signIn,
  signInCode,
} from '../lib/account';
import { lastConsole, modelOf, powerOf, POWER_TEXT } from '../lib/consoles';
import { friendsOnline, watchFriends } from '../lib/friends';
import { findPlayStations, isPlayStation, playStations, searchError, searching, watchPlayStations } from '../lib/playstation';
import { applyFullScreen } from '../lib/fullScreen';
import { gameCount } from '../lib/games';
import { watchNavigation } from '../lib/gamepads';
import { nameOfAction } from '../lib/keyboard';
import { developmentAutoplay, developmentSignIn } from '../lib/services';
import ConsoleArt from './ConsoleArt.vue';
import ConnectPlayStation from './ConnectPlayStation.vue';
import Friends from './Friends.vue';
import Games from './Games.vue';
import PairPlayStation from './PairPlayStation.vue';
import Settings from './Settings.vue';
import Spinner from './Spinner.vue';
import Stream from './Stream.vue';

const POWER_COLORS = { on: 'bg-emerald-500', standby: 'bg-amber-500', silent: 'bg-slate-400', off: 'bg-slate-400' };
const focused = ref(0);
const header = ref(-1);
const controller = ref(false);
const keyboard = ref(false);
const hint = computed(() => {
  if (!controller.value || !list.value.length) {
    return '';
  }
  const name = (id: string) => (keyboard.value ? nameOfAction(id) : id.toUpperCase());
  return `${name('a')} to play${hasGames(list.value[focused.value]) ? ` · ${name('x')} for games` : ''}${ready.value ? ` · ${name('y')} for friends` : ''}`;
});
let stopNavigation: (() => void) | null = null;
let stopFriends: (() => void) | null = null;
let stopPlayStations: (() => void) | null = null;

const list = computed(() =>
  [...(consoles.value ?? []), ...playStations.value]
    .map((c) => {
      const model = modelOf(c);
      const power = powerOf(c);
      return {
        console: c,
        playStation: isPlayStation(c),
        unpaired: c.paired === false,
        name: c.deviceName || model.name,
        model: model.name,
        shape: model.shape,
        power,
        status: c.paired === false ? 'Not paired yet' : POWER_TEXT[power],
        games: gameCount(c.serverId),
        last: c.serverId === lastConsole.value,
      };
    })
    .sort((a, b) => Number(b.last) - Number(a.last)),
);
const hasGames = (item?: { playStation: boolean; unpaired: boolean }) => !!item && !(item.playStation && item.unpaired);
const busy = computed(() => loading.value || searching.value);
const ready = computed(() => signedIn.value || !!playStations.value.length);
watch([consoles, playStations, lastConsole], () => (focused.value = 0));
watch(signedIn, () => (header.value = -1));

async function refresh() {
  await Promise.all([signedIn.value && loadConsoles(), findPlayStations()]);
}

onMounted(async () => {
  if (developmentSignIn()) {
    await signIn();
    developmentAutoplay() && consoles.value?.[0] && play(consoles.value[0]);
  } else {
    await refresh();
  }
});

function show() {
  stopFriends ??= watchFriends();
  stopPlayStations ??= watchPlayStations();
  applyFullScreen();
  stopNavigation ??= watchNavigation({
    onConnected: (connected) => (controller.value = connected),
    onDevice(device) {
      controller.value = true;
      keyboard.value = device === 'keyboard';
    },
    onMove: move,
    onAccept: () => {
      if (!ready.value || signInCode.value) {
        signInCode.value ? Utils.openUrl(signInCode.value.verificationUri) : !loading.value && signIn();
        return;
      }
      if (header.value >= 0) {
        places.value[header.value].open();
        return;
      }
      const item = list.value[focused.value];
      item && play(item.console);
    },
    onMore: () => {
      const item = list.value[focused.value];
      hasGames(item) && openGames(item.console);
    },
    onOther: () => ready.value && openFriends(),
    onBack: () => signInCode.value && cancelSignIn(),
  });
}

function move(dx: number, dy: number) {
  if (!ready.value) {
    return;
  }
  if (header.value >= 0) {
    header.value = dy > 0 && list.value.length ? -1 : Math.max(0, Math.min(places.value.length - 1, header.value + dx));
  } else if (!list.value.length || (dy < 0 && !focused.value)) {
    header.value = 0;
  } else {
    focused.value = Math.max(0, Math.min(list.value.length - 1, focused.value + dx + dy));
  }
}

function hide() {
  stopFriends?.();
  stopFriends = null;
  stopPlayStations?.();
  stopPlayStations = null;
  stopNavigation?.();
  stopNavigation = null;
}

function openFriends() {
  hide();
  $navigateTo(Friends);
}

function openSettings() {
  hide();
  $navigateTo(Settings);
}

const places = computed(() => [
  ...(ready.value ? [{ id: 'friends', open: openFriends }] : []),
  ...(ready.value ? [{ id: 'settings', open: openSettings }] : []),
]);
const headerClass = (id: string) => (controller.value && places.value[header.value]?.id === id ? 'border-emerald-500' : 'border-transparent');

function openGames(console: Console) {
  hide();
  if (isPlayStation(console) && !playStationOnline.value) {
    $navigateTo(ConnectPlayStation);
  } else {
    $navigateTo(Games, { props: { console } });
  }
}

function play(console: Console) {
  hide();
  if (console.paired === false) {
    $navigateTo(PairPlayStation, { props: { console } });
  } else {
    $navigateTo(Stream, { props: { console } });
  }
}
</script>

<template>
  <Frame>
    <Page actionBarHidden="true" @navigatedTo="show" @navigatingFrom="hide">
      <Scroll>
        <main class="mx-auto flex w-full max-w-5xl flex-col gap-6 px-5 py-8">
          <header class="flex flex-row flex-wrap items-center gap-2">
            <h1 class="grow text-4xl phone:text-3xl font-bold text-slate-900 dark:text-white">Rove</h1>
            <button v-if="ready" class="btn btn-quiet border-2 phone:px-4" :class="headerClass('friends')" @tap="openFriends">{{ friendsOnline ? `Friends (${friendsOnline})` : 'Friends' }}</button>
            <button v-if="ready" class="btn btn-quiet border-2 phone:px-4" :class="headerClass('settings')" @tap="openSettings">Settings</button>
          </header>

          <p v-if="error || searchError" class="card text-base text-red-600 dark:text-red-400">{{ error || searchError }}</p>

          <section v-if="signInCode" class="card flex flex-col items-start gap-4">
            <h2 class="text-2xl font-bold text-slate-900 dark:text-white">Enter this code</h2>
            <p class="text-base text-slate-600 dark:text-slate-400">
              Open {{ signInCode.verificationUri }} on any device, and sign in with the account you use on your Xbox.
            </p>
            <div class="flex flex-row flex-wrap items-center gap-4">
              <span class="text-5xl font-bold text-emerald-600 dark:text-emerald-400">{{ signInCode.userCode }}</span>
              <button class="btn btn-quiet" @tap="copyCode">{{ copied ? 'Copied' : 'Copy' }}</button>
            </div>
            <div class="flex flex-row items-center gap-3">
              <Spinner />
              <span class="text-sm text-slate-600 dark:text-slate-400">Waiting for you to sign in…</span>
            </div>
            <div class="flex flex-row flex-wrap gap-3">
              <button class="btn btn-main" @tap="Utils.openUrl(signInCode.verificationUri)">Open the page</button>
              <button class="btn btn-quiet" @tap="cancelSignIn">Cancel</button>
            </div>
          </section>

          <section v-if="ready" class="flex flex-col gap-4">
            <div class="flex flex-row items-center gap-3">
              <h2 class="flex-1 text-2xl font-bold text-slate-900 dark:text-white">Your consoles</h2>
              <button class="btn btn-quiet" :isEnabled="!busy" @tap="refresh">
                {{ busy ? 'Looking…' : 'Refresh' }}
              </button>
            </div>
            <p v-if="consoles && !list.length" class="card text-base text-slate-600 dark:text-slate-400">
              No consoles found. Turn on Remote features on your Xbox, and check that it uses this account. A PS5 has to be on, or in rest mode, on this network.
            </p>
            <div v-if="busy && !list.length" class="grid grid-cols-[repeat(auto-fill,minmax(280,1fr))] gap-4">
              <div v-for="i in 2" :key="i" class="card flex animate-breathe flex-col gap-4 p-4">
                <div class="bone h-44 w-full rounded-2xl" />
                <div class="flex flex-col gap-3 px-2">
                  <div class="bone h-3 w-24" />
                  <div class="bone h-5 w-40" />
                  <div class="bone h-3 w-32" />
                </div>
                <div class="bone h-12 w-full rounded-2xl" />
              </div>
            </div>
            <div class="grid grid-cols-[repeat(auto-fill,minmax(280,1fr))] gap-4">
              <article
                v-for="(item, i) in list"
                :key="item.console.serverId"
                class="flex flex-col gap-4 rounded-3xl border-2 bg-white/75 p-4 dark:bg-slate-900/70"
                :class="controller && header < 0 && i === focused ? 'border-emerald-500' : 'border-white/70 dark:border-white/10'"
              >
                <ConsoleArt :shape="item.shape" :on="item.power === 'on'" @tap="play(item.console)" />
                <div class="flex flex-col gap-1 px-2">
                  <span class="eyebrow">{{ item.last ? `${item.model} · Last played` : item.model }}</span>
                  <h3 class="text-xl font-semibold text-slate-900 dark:text-white">{{ item.name }}</h3>
                  <div class="flex flex-row items-center gap-2">
                    <div class="size-2 rounded-full" :class="POWER_COLORS[item.power]" />
                    <span class="text-sm text-slate-600 dark:text-slate-400">{{ item.status }}</span>
                  </div>
                </div>
                <div class="flex flex-row gap-3">
                  <button class="btn flex-1 px-3" :class="item.power === 'off' ? 'btn-quiet' : 'btn-main'" @tap="play(item.console)">
                    {{ item.unpaired ? 'Pair' : item.power === 'standby' || item.power === 'silent' ? 'Wake and play' : 'Play' }}
                  </button>
                  <button v-if="hasGames(item)" class="btn btn-quiet px-3" @tap="openGames(item.console)">{{ item.games ? `Games (${item.games})` : 'Games' }}</button>
                </div>
              </article>
            </div>
            <p v-if="hint" class="text-center text-sm text-slate-600 dark:text-slate-400">{{ hint }}</p>
          </section>

          <section v-if="!signedIn && !signInCode" class="card flex flex-col items-start gap-4">
            <h2 class="text-2xl font-bold text-slate-900 dark:text-white">Play your Xbox from here</h2>
            <p class="text-base text-slate-600 dark:text-slate-400">
              On the console, turn on Settings › Devices &amp; connections › Remote features. Then sign in with the same
              Microsoft account.
            </p>
            <button class="btn btn-main" :isEnabled="!loading" @tap="signIn">
              {{ loading ? 'One moment…' : 'Sign in' }}
            </button>
          </section>

          <section v-if="!ready && !signInCode" class="card flex flex-col items-start gap-4">
            <h2 class="text-2xl font-bold text-slate-900 dark:text-white">Play your PS5 from here</h2>
            <p class="text-base text-slate-600 dark:text-slate-400">
              Turn it on, and turn on Settings › System › Remote Play. It shows up here once it's on the same network.
            </p>
            <div class="flex flex-row items-center gap-3">
              <Spinner />
              <span class="text-sm text-slate-600 dark:text-slate-400">Looking for a PS5…</span>
            </div>
          </section>
        </main>
      </Scroll>
    </Page>
  </Frame>
</template>
