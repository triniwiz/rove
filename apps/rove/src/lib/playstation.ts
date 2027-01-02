import { computed, ref } from 'nativescript-vue';
import { call, request, type Console } from '@rove/native';
import { describe, playStationOnline, started } from './account';

const { ready, onlineReady } = started.playStation;
export const canGoOnline = onlineReady;
export const playStationSignedIn = ref(started.playStation.signedIn);
export const playStations = ref<Console[]>([]);
export const searching = ref(false);
export const searchError = ref('');

export const pairedPlayStations = computed(() => playStations.value.filter((c) => c.paired));

export const isPlayStation = (console: Console) => console.consoleType.startsWith('PlayStation');

const SEARCH_AGAIN_MS = 10_000;
let quiet = false;

export async function findPlayStations() {
  if (!ready || searching.value) {
    return;
  }
  searching.value = true;
  searchError.value = '';
  try {
    playStations.value = await request('playStations');
  } catch (e) {
    searchError.value = describe(e);
  } finally {
    searching.value = false;
  }
}

async function lookAgain() {
  if (quiet || searching.value || !playStations.value.some((c) => c.powerState === 'Silent')) {
    return;
  }
  quiet = true;
  const list = await request('playStations').catch(() => null);
  quiet = false;
  if (list && JSON.stringify(list) !== JSON.stringify(playStations.value)) {
    playStations.value = list;
  }
}

export function watchPlayStations(): () => void {
  const timer = setInterval(lookAgain, SEARCH_AGAIN_MS);
  return () => clearInterval(timer);
}

export async function finishPlayStationSignIn(address: string) {
  await request('finishPlayStationSignIn', { address });
  playStationSignedIn.value = true;
}

export async function finishPlayStationOnline(address: string) {
  await request('finishPlayStationOnline', { address });
  playStationOnline.value = true;
}

export function signOutPlayStationOnline() {
  call('signOutPlayStationOnline');
  playStationOnline.value = false;
}

export async function pairPlayStation(console: Console, code: string) {
  await request('pairPlayStation', { console: console.serverId, code });
  playStations.value = playStations.value.map((c) => (c.serverId === console.serverId ? { ...c, paired: true } : c));
}

export async function forgetPlayStation(console: Console) {
  await request('forgetPlayStation', { console: console.serverId });
  playStations.value = playStations.value.map((c) => (c.serverId === console.serverId ? { ...c, paired: false } : c));
}

export async function signOutPlayStation() {
  call('signOutPlayStation');
  playStationSignedIn.value = false;
  playStations.value = playStations.value.map((c) => ({ ...c, paired: false }));
}
