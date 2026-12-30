<script lang="ts" setup>
import { computed, onUnmounted, ref, watch, $navigateBack } from 'nativescript-vue';
import { request, type Console, type Game } from '@rove/native';
import { describe } from '../lib/account';
import { rememberConsole } from '../lib/consoles';
import { developmentAutoplay } from '../lib/services';
import { watchNavigation } from '../lib/gamepads';
import { canCaptureMouse, captureMouse, mouseCaptured } from '../lib/mouse';
import { settings } from '../lib/settings';
import { useStream } from '../lib/stream';
import { wantsTouchPad } from '../lib/touch';
import FriendList from './FriendList.vue';
import GameList from './GameList.vue';
import TouchPad from './TouchPad.vue';
import TypeText from './TypeText.vue';

const props = defineProps<{ console: Console; game?: Game }>();
rememberConsole(props.console);

const menu = ref(developmentAutoplay());
const panel = ref<'games' | 'friends' | 'type' | null>(null);
const focused = ref(0);
const controller = ref(false);
const notice = ref('');
let noticeTimer: ReturnType<typeof setTimeout> | undefined;

const { state, error, media, stats, muted, talking, pressHome, retry, stop } = useStream(props.console, {
  onMenu: () => (menu.value || panel.value ? closeMenu() : (menu.value = true)),
  isPaused: () => menu.value || !!panel.value,
});
const connected = ref(false);
const touchPad = computed(() => state.value === 'streaming' && !panel.value && !menu.value && wantsTouchPad(connected.value));
const turningOff = ref(false);

const actions = computed(() => [
  { name: 'Xbox button', run: () => (closeMenu(), pressHome()) },
  { name: 'Games', run: () => (panel.value = 'games') },
  { name: 'Friends', run: () => (panel.value = 'friends') },
  { name: 'Type', run: () => (panel.value = 'type') },
  { name: 'Quieter', run: () => changeVolume(-0.1) },
  { name: muted.value ? 'Unmute' : `Mute (${Math.round(settings.volume * 100)}%)`, run: () => (muted.value = !muted.value) },
  { name: 'Louder', run: () => changeVolume(0.1) },
  ...(talking.value === null
    ? []
    : [{ name: talking.value ? 'Mute microphone' : 'Unmute microphone', run: () => (talking.value = !talking.value) }]),
  { name: turningOff.value ? 'Really turn it off?' : 'Turn off Xbox', run: turnOff },
  { name: 'Disconnect', run: leave },
]);
const stopNavigation = watchNavigation({
  onConnected: (value) => (controller.value = connected.value = value),
  onDevice: () => (controller.value = true),
  onMove: (dx) => menu.value && !panel.value && (focused.value = Math.max(0, Math.min(actions.value.length - 1, focused.value + dx))),
  onAccept() {
    if (state.value === 'ended') {
      retry();
    } else if (state.value === 'streaming' && menu.value && !panel.value) {
      actions.value[focused.value].run();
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
watch(menu, () => {
  focused.value = 0;
  turningOff.value = false;
});
watch([menu, panel, state], () => (menu.value || panel.value || state.value !== 'streaming') && captureMouse(false));

function tapPicture() {
  if (mouseCaptured.value) {
    return;
  }
  if (menu.value) {
    closeMenu();
  } else if (state.value === 'streaming' && canCaptureMouse()) {
    captureMouse(true);
    tell('The mouse turns the camera. Press Escape to get it back.');
  } else {
    menu.value = true;
  }
}

function changeVolume(step: number) {
  muted.value = false;
  settings.volume = Math.round(Math.max(0, Math.min(1, settings.volume + step)) * 10) / 10;
}

async function turnOff() {
  if (!turningOff.value) {
    turningOff.value = true;
    return;
  }
  try {
    await request('turnOff', { console: props.console.serverId });
    leave();
  } catch (e) {
    turningOff.value = false;
    tell(`It didn't turn off. ${describe(e)}`);
  }
}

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
  captureMouse(false);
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
  captureMouse(false);
  stopNavigation();
  stop();
  $navigateBack();
}
</script>

<template>
  <Page actionBarHidden="true" class="bg-black" @navigatingFrom="stop">
    <div class="relative h-full w-full bg-black">
      <div class="absolute inset-0" @tap="tapPicture">
        <WebRTCView v-if="media" class="absolute inset-0" :srcObject="media" scaling="fit" />
      </div>

      <TouchPad v-if="touchPad" />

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

      <div v-if="!status && !menu && settings.showStats && details" class="absolute right-0 px-3 py-3" :class="touchPad ? 'left-0 top-32 flex flex-col items-center landscape:top-14' : 'top-0'">
        <span class="rounded-lg bg-black/60 px-3 py-1 text-xs text-slate-300">{{ details }}</span>
      </div>

      <div v-if="!status && menu && !panel" class="absolute left-0 right-0 bottom-0 flex flex-col items-center gap-3 bg-black/70 px-5 py-5">
        <span v-if="details" class="text-center text-sm text-slate-300">{{ details }}</span>
        <div class="flex flex-row flex-wrap justify-center gap-3">
          <button
            v-for="(action, i) in actions"
            :key="i"
            class="btn border-2 text-white"
            :class="[i ? 'bg-white/15 active:bg-white/30' : 'btn-main', controller && i === focused ? 'border-white' : 'border-transparent']"
            @tap="action.run"
          >
            {{ action.name }}
          </button>
        </div>
      </div>

      <TypeText v-if="panel === 'type'" :console="props.console" @back="closeMenu" />
      <div v-else-if="panel" class="absolute inset-0">
        <FriendList v-if="panel === 'friends'" @back="closeMenu" />
        <GameList v-else :console="props.console" @pick="launch" @back="closeMenu" />
      </div>
    </div>
  </Page>
</template>
