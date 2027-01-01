import { computed, onUnmounted, ref, watch, type Ref } from 'nativescript-vue';
import { request, type Friend } from '@rove/native';
import { describe, playStationOnline, signedIn } from './account';

/** Friends come and go, so the list renews itself. */
const RENEW_AFTER_MS = 30_000;
export type System = 'Xbox' | 'PlayStation';
export interface SystemFriend extends Friend {
  system: System;
}

function source(system: System, available: Ref<boolean>, ask: () => Promise<Friend[]>) {
  const found = ref<SystemFriend[] | null>(null);
  const error = ref('');
  const loading = ref(false);
  watch(available, () => {
    found.value = null;
    error.value = '';
  });
  async function load() {
    if (loading.value || !available.value) {
      return;
    }
    loading.value = true;
    try {
      const list = await ask();
      found.value = available.value ? list.map((friend) => ({ ...friend, system })) : null;
      error.value = '';
    } catch (e) {
      error.value = describe(e);
    } finally {
      loading.value = false;
    }
  }
  return { system, available, found, error, loading, load };
}

const sources = [
  source('Xbox', signedIn, () => request('friends')),
  source('PlayStation', playStationOnline, () => request('playStationFriends')),
];
const used = computed(() => sources.filter((s) => s.available.value));
const waiting = computed(() => used.value.some((s) => !s.found.value && !s.error.value));
const friends = computed(() => {
  const all = used.value.flatMap((s) => s.found.value ?? []);
  if (!all.length && waiting.value) {
    return null;
  }
  const rank = (friend: SystemFriend) => (friend.online ? 0 : 2) + (friend.favorite ? 0 : 1);
  return all.sort((a, b) => rank(a) - rank(b) || a.gamertag.toLowerCase().localeCompare(b.gamertag.toLowerCase()));
});
const errors = computed(() => used.value.filter((s) => s.error.value).map((s) => `${s.system}: ${s.error.value}`));
const loading = computed(() => sources.some((s) => s.loading.value));
export const friendsOnline = computed(() => (friends.value ?? []).filter((friend) => friend.online).length);

const load = () => Promise.all(sources.map((s) => s.load()));

/** Keeps the friends up to date, until the returned function is called. */
export function watchFriends(): () => void {
  const stopWatching = watch([signedIn, playStationOnline], load, { immediate: true });
  const timer = setInterval(load, RENEW_AFTER_MS);
  return () => {
    stopWatching();
    clearInterval(timer);
  };
}

export function useFriends() {
  onUnmounted(watchFriends());
  return { friends, errors, loading, load };
}
