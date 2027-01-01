import { ref } from 'nativescript-vue';
import { call, request, type Console } from '@rove/native';
import { describe, started } from './account';

const { ready } = started.playStation;
export const playStationSignedIn = ref(started.playStation.signedIn);
export const playStations = ref<Console[]>([]);
export const searching = ref(false);
export const searchError = ref('');

export const isPlayStation = (console: Console) => console.consoleType.startsWith('PlayStation');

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

export async function finishPlayStationSignIn(address: string) {
  await request('finishPlayStationSignIn', { address });
  playStationSignedIn.value = true;
}

export async function pairPlayStation(console: Console, code: string) {
  await request('pairPlayStation', { console: console.serverId, code });
  playStations.value = playStations.value.map((c) => (c.serverId === console.serverId ? { ...c, paired: true } : c));
}

export async function signOutPlayStation() {
  call('signOutPlayStation');
  playStationSignedIn.value = false;
  playStations.value = playStations.value.map((c) => ({ ...c, paired: false }));
}
