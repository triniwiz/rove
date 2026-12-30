import { onUnmounted, ref, watch } from 'nativescript-vue';
import { request, type Friend } from '@rove/native';
import { describe, signedIn } from './account';

/** Friends come and go, so the list renews itself. */
const RENEW_AFTER_MS = 30_000;
const friends = ref<Friend[] | null>(null);
const error = ref('');
const loading = ref(false);

async function load() {
  if (loading.value) {
    return;
  }
  loading.value = true;
  try {
    friends.value = await request('friends');
    error.value = '';
  } catch (e) {
    error.value = describe(e);
  } finally {
    loading.value = false;
  }
}

watch(signedIn, () => (friends.value = null));

export function useFriends() {
  load();
  const timer = setInterval(load, RENEW_AFTER_MS);
  onUnmounted(() => clearInterval(timer));
  return { friends, error, loading, load };
}
