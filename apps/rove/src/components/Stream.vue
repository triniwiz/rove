<script lang="ts" setup>
import { computed, onUnmounted, ref, watch, $navigateBack } from 'nativescript-vue';
import { request, type Console, type Game } from '@rove/native';
import { describe } from '../lib/account';
import { modelOf, rememberConsole } from '../lib/consoles';
import { setTyping } from '../lib/keyboard';
import { isPlayStation } from '../lib/playstation';
import { developmentAutoplay } from '../lib/services';
import { HOME, TOUCHPAD, watchNavigation } from '../lib/gamepads';
import { hideSystemBars, watchBackButton } from '../lib/device';
import { canCaptureMouse, captureMouse, mouseCaptured } from '../lib/mouse';
import { settings } from '../lib/settings';
import { useStream } from '../lib/stream';
import { wantsTouchPad } from '../lib/touch';
import Connecting from './Connecting.vue';
import FriendList from './FriendList.vue';
import GameList from './GameList.vue';
import Spinner from './Spinner.vue';
import StreamMenu from './StreamMenu.vue';
import TouchPad from './TouchPad.vue';
import TypeText from './TypeText.vue';

const props = defineProps<{ console: Console; game?: Game }>();
rememberConsole(props.console);
const playStation = isPlayStation(props.console);
const model = modelOf(props.console).name;

const menu = ref(developmentAutoplay());
const panel = ref<'games' | 'friends' | 'type' | null>(null);
const controller = ref(false);
const notice = ref('');
let noticeTimer: ReturnType<typeof setTimeout> | undefined;

const { state, error, media, stats, muted, talking, pin, pinWanted, press, retry, stop } = useStream(props.console, {
  onMenu: () => (menu.value || panel.value ? closeMenu() : (menu.value = true)),
  isPaused: () => menu.value || !!panel.value,
});
const connected = ref(false);
const touchPad = computed(() => state.value === 'streaming' && !panel.value && !menu.value && wantsTouchPad(connected.value));
const stopNavigation = watchNavigation({
  onConnected: (value) => (controller.value = connected.value = value),
  onDevice: () => (controller.value = true),
  onAccept: () => state.value === 'ended' && retry(),
  onBack: () => state.value !== 'streaming' && leave(),
  // While streaming, it opens and closes the menu.
  onEscape: () => state.value !== 'streaming' && leave(),
});
const stopBackButton = watchBackButton(() => {
  if (state.value !== 'streaming') {
    return false;
  }
  if (menu.value || panel.value) {
    closeMenu();
  } else {
    menu.value = true;
  }
  return true;
});
const showSystemBars = hideSystemBars();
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

function typePin(key: string) {
  if (key === 'Enter' && pin.value) {
    retry();
  } else if (key === 'Escape') {
    leave();
  }
}

async function turnOff() {
  try {
    await request('turnOff', { console: props.console.serverId });
    leave();
  } catch (e) {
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
  if (playStation) {
    tell(`Choose ${game.name} on the PS5. It only starts from there.`);
    return;
  }
  tell(`Starting ${game.name}…`);
  try {
    await request('launch', { console: props.console.serverId, game: game.id });
  } catch (e) {
    tell(`${game.name} didn't start. ${describe(e)}`);
  }
}

function clean() {
  clearTimeout(noticeTimer);
  captureMouse(false);
  stopNavigation();
  stopBackButton();
  showSystemBars();
  setTyping(false);
  stop();
}
onUnmounted(clean);

const status = computed(() => {
  switch (state.value) {
    case 'waking':
      return `Waking ${props.console.deviceName || `your ${model}`}…`;
    case 'connecting':
      return 'Connecting…';
    case 'reconnecting':
      return `Lost contact with ${props.console.deviceName || `your ${model}`}. Reconnecting…`;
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
  clean();
  $navigateBack();
}
</script>

<template>
  <Page actionBarHidden="true" class="stream-page" @navigatingFrom="clean">
    <div class="relative h-full w-full bg-black">
      <div class="absolute inset-0" @tap="tapPicture">
        <WebRTCView v-if="media" class="absolute inset-0" :srcObject="media" scaling="fit" />
      </div>

      <TouchPad v-if="touchPad" :playStation="playStation" />

      <Connecting
        v-if="state === 'waking' || state === 'connecting'"
        :console="props.console"
        :game="props.game"
        :step="state === 'waking' ? 0 : 1"
        :status="status"
        @cancel="leave"
      />
      <div v-else-if="status" class="absolute inset-0 flex flex-col items-center justify-center gap-4 bg-black/60 px-8">
        <Spinner v-if="state === 'reconnecting'" />
        <span class="text-center text-xl font-semibold text-white">{{ status }}</span>
        <input
          v-if="pinWanted"
          :value="pin"
          type="password"
          placeholder="PIN"
          class="w-40 rounded-2xl border border-white/15 bg-white/10 px-5 py-3 text-center text-lg text-white placeholder:text-slate-400"
          @focus="setTyping(true)"
          @blur="setTyping(false)"
          @input="pin = $event.target.value.trim()"
          @keydown="typePin($event.key)"
        />
        <div class="flex flex-row flex-wrap justify-center gap-3">
          <button v-if="state === 'ended'" class="btn btn-main" @tap="retry">Try again</button>
          <button class="btn bg-white/15 text-white active:bg-white/30" @tap="leave">
            {{ state === 'ended' ? 'Back' : 'Cancel' }}
          </button>
        </div>
      </div>

      <div v-if="!status && (notice || (stats && stats.stalledFor >= 2))" class="absolute left-0 right-0 top-0 flex flex-col items-center px-5 py-5">
        <span class="rounded-2xl bg-black/70 px-5 py-3 text-base font-semibold text-white">{{ notice || `Waiting for the ${model}…` }}</span>
      </div>

      <div v-if="!status && !menu && settings.showStats && details" class="absolute right-0 px-3 py-3" :class="touchPad ? 'left-0 top-32 flex flex-col items-center landscape:top-14' : 'top-0'">
        <span class="rounded-lg bg-black/60 px-3 py-1 text-xs text-slate-300">{{ details }}</span>
      </div>

      <StreamMenu
        v-if="!status && menu && !panel"
        v-model:muted="muted"
        v-model:talking="talking"
        :name="props.console.deviceName || model"
        :playStation="playStation"
        :details="details"
        :controller="controller"
        :connected="connected"
        @home="(closeMenu(), press(HOME))"
        @touchpad="(closeMenu(), press(TOUCHPAD))"
        @games="panel = 'games'"
        @friends="panel = 'friends'"
        @type="panel = 'type'"
        @turnOff="turnOff"
        @leave="leave"
        @close="closeMenu"
      />

      <TypeText v-if="panel === 'type'" :console="props.console" @back="closeMenu" />
      <div v-else-if="panel" class="ns-dark glass absolute inset-0">
        <FriendList v-if="panel === 'friends'" @back="closeMenu" />
        <GameList v-else :console="props.console" @pick="launch" @back="closeMenu" />
      </div>
    </div>
  </Page>
</template>
