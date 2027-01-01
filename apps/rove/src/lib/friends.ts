import { computed, onUnmounted, ref, watch } from 'nativescript-vue';
import { request, type Friend } from '@rove/native';
import { describe, signedIn } from './account';

/** Friends come and go, so the list renews itself. */
const RENEW_AFTER_MS = 30_000;
export interface SystemFriend extends Friend {
  system: 'Xbox' | 'PlayStation';
}

const friends = ref<SystemFriend[] | null>(null);
const error = ref('');
const loading = ref(false);
export const friendsOnline = computed(() => (friends.value ?? []).filter((friend) => friend.online).length);

async function load() {
  if (loading.value || !signedIn.value) {
    return;
  }
  loading.value = true;
  try {
    const list = await request('friends');
    friends.value = signedIn.value ? list.map((friend) => ({ ...friend, system: 'Xbox' })) : null;
    error.value = '';
  } catch (e) {
    error.value = describe(e);
  } finally {
    loading.value = false;
  }
}

watch(signedIn, () => (friends.value = null));

/** Keeps the friends up to date, until the returned function is called. */
export function watchFriends(): () => void {
  const stopWatching = watch(signedIn, load, { immediate: true });
  const timer = setInterval(load, RENEW_AFTER_MS);
  return () => {
    stopWatching();
    clearInterval(timer);
  };
}

export function useFriends() {
  onUnmounted(watchFriends());
  return { friends, error, loading, load };
}
