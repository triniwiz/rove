<script lang="ts" setup>
import { computed, onUnmounted, ref, watch, $navigateBack } from 'nativescript-vue';
import { request, type Console, type Game } from '@rove/native';
import { describe } from '../lib/account';
import { rememberConsole } from '../lib/consoles';
import { developmentAutoplay } from '../lib/services';
import { watchNavigation } from '../lib/gamepads';
import { settings } from '../lib/settings';
import { useStream } from '../lib/stream';
import FriendList from './FriendList.vue';
import GameList from './GameList.vue';

const props = defineProps<{ console: Console; game?: Game }>();
rememberConsole(props.console);

const menu = ref(developmentAutoplay());
const panel = ref<'games' | 'friends' | null>(null);
const focused = ref(0);
const controller = ref(false);
const notice = ref('');
let noticeTimer: ReturnType<typeof setTimeout> | undefined;

const { state, error, media, stats, pressHome, retry, stop } = useStream(props.console, {
  onMenu: () => (menu.value || panel.value ? closeMenu() : (menu.value = true)),
  isPaused: () => menu.value || !!panel.value,
});
const actions = [
  { name: 'Xbox button', run: () => (closeMenu(), pressHome()) },
  { name: 'Games', run: () => (panel.value = 'games') },
  { name: 'Friends', run: () => (panel.value = 'friends') },
  { name: 'Disconnect', run: leave },
];
const stopNavigation = watchNavigation({
  onConnected: (connected) => (controller.value = connected),
  onKeyboard: () => (controller.value = true),
  onMove: (dx) => menu.value && !panel.value && (focused.value = Math.max(0, Math.min(actions.length - 1, focused.value + dx))),
  onAccept() {
    if (state.value === 'ended') {
      retry();
    } else if (state.value === 'streaming' && menu.value && !panel.value) {
      actions[focused.value].run();
    }
  },
  onBack() {
    if (state.value !== 'streaming') {
      leave();
    } else if (!panel.value) {
      closeMenu();
    }
  },
  // While streaming, it opens and closes the menu.
  onEscape: () => state.value !== 'streaming' && leave(),
});
watch(menu, () => (focused.value = 0));

let waitingGame = props.game;
watch(state, (now) => {
  if (now === 'streaming' && waitingGame) {
    launch(waitingGame);
  } else if (now !== 'streaming') {
    panel.value = null;
  }
});

function closeMenu() {
  menu.value = false;
  panel.value = null;
}

function tell(text: string) {
  clearTimeout(noticeTimer);
  notice.value = text;
  noticeTimer = setTimeout(() => (notice.value = ''), 6000);
}

async function launch(game: Game) {
  waitingGame = undefined;
  closeMenu();
  tell(`Starting ${game.name}…`);
  try {
    await request('launch', { console: props.console.serverId, game: game.id });
  } catch (e) {
    tell(`${game.name} didn't start. ${describe(e)}`);
  }
}

onUnmounted(() => {
  clearTimeout(noticeTimer);
  stopNavigation();
  stop();
});

const status = computed(() => {
  switch (state.value) {
    case 'waking':
      return `Waking ${props.console.deviceName || 'your Xbox'}…`;
    case 'connecting':
      return 'Connecting…';
    case 'reconnecting':
      return `Lost contact with ${props.console.deviceName || 'your Xbox'}. Reconnecting…`;
    case 'ended':
      return error.value || 'The stream has ended';
    default:
      return '';
  }
});

const details = computed(() => {
  const s = stats.value;
  if (!s) {
    return '';
  }
  const parts = [s.size, `${s.fps} fps`, `${s.mbps.toFixed(1)} Mbit/s`, `${s.bufferMs.toFixed(0)} ms buffer`];
  if (s.roundTripMs !== null) {
    parts.push(`${s.roundTripMs.toFixed(0)} ms round trip`);
  }
  parts.push(`${s.lost} lost`);
  return parts.join(' · ');
});

function leave() {
  stopNavigation();
  stop();
  $navigateBack();
}
</script>

<template>
  <Page actionBarHidden="true" class="bg-black" @navigatingFrom="stop">
    <div class="relative h-full w-full bg-black">
      <div class="absolute inset-0" @tap="menu = !menu">
        <WebRTCView v-if="media" class="absolute inset-0" :srcObject="media" scaling="fit" />
      </div>

      <div v-if="status" class="absolute inset-0 flex flex-col items-center justify-center gap-4 bg-black/60 px-8">
        <span class="text-center text-xl font-semibold text-white">{{ status }}</span>
        <div class="flex flex-row flex-wrap justify-center gap-3">
          <button v-if="state === 'ended'" class="btn btn-main" @tap="retry">Try again</button>
          <button class="btn bg-white/15 text-white active:bg-white/30" @tap="leave">
            {{ state === 'ended' ? 'Back' : 'Cancel' }}
          </button>
        </div>
      </div>

      <div v-if="!status && (notice || (stats && stats.stalledFor >= 2))" class="absolute left-0 right-0 top-0 flex flex-col items-center px-5 py-5">
        <span class="rounded-2xl bg-black/70 px-5 py-3 text-base font-semibold text-white">{{ notice || 'Waiting for the Xbox…' }}</span>
      </div>

      <div v-if="!status && !menu && settings.showStats && details" class="absolute right-0 top-0 px-3 py-3">
        <span class="rounded-lg bg-black/60 px-3 py-1 text-xs text-slate-300">{{ details }}</span>
      </div>

      <div v-if="!status && menu" class="absolute left-0 right-0 bottom-0 flex flex-col items-center gap-3 bg-black/70 px-5 py-5">
        <span v-if="details" class="text-center text-sm text-slate-300">{{ details }}</span>
        <div class="flex flex-row flex-wrap justify-center gap-3">
          <button
            v-for="(action, i) in actions"
            :key="action.name"
            class="btn border-2 text-white"
            :class="[i ? 'bg-white/15 active:bg-white/30' : 'btn-main', controller && i === focused ? 'border-white' : 'border-transparent']"
            @tap="action.run"
          >
            {{ action.name }}
          </button>
        </div>
      </div>

      <div v-if="panel" class="absolute inset-0">
        <FriendList v-if="panel === 'friends'" @back="closeMenu" />
        <GameList v-else :console="props.console" @pick="launch" @back="closeMenu" />
      </div>
    </div>
  </Page>
</template>
