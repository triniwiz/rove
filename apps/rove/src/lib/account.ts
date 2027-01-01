import { ref } from 'nativescript-vue';
import { call, request, RoveError, type Console } from '@rove/native';
import { copyText, dataDirectory } from './device';
import { developmentServices } from './services';

export const started = call('init', { dataDir: dataDirectory(), services: developmentServices() });
export const signedIn = ref(started.signedIn);
export const playStationOnline = ref(started.playStation.online);
export const signInCode = ref<{ userCode: string; verificationUri: string } | null>(null);
/** For a moment after copying the code. */
export const copied = ref(false);
export const consoles = ref<Console[] | null>(null);
export const loading = ref(false);
export const error = ref('');

/** The message to show for an error. Also notices when the account was signed out. */
export function describe(e: unknown): string {
  if (e instanceof RoveError && e.signedOut) {
    signedIn.value = false;
  }
  if (e instanceof RoveError && e.onlineEnded) {
    playStationOnline.value = false;
  }
  const text = e instanceof Error ? e.message : String(e);
  return text.charAt(0).toUpperCase() + text.slice(1);
}

export async function signIn() {
  error.value = '';
  loading.value = true;
  try {
    signInCode.value = await request('startSignIn');
    loading.value = false;
    await request('finishSignIn');
    signedIn.value = true;
  } catch (e) {
    // Cancelling clears the code first, and isn't an error.
    if (signInCode.value || loading.value) {
      error.value = describe(e);
    }
  } finally {
    loading.value = false;
    signInCode.value = null;
  }
  if (signedIn.value) {
    await loadConsoles();
  }
}

export function copyCode() {
  if (signInCode.value) {
    copyText(signInCode.value.userCode);
    copied.value = true;
    setTimeout(() => (copied.value = false), 2000);
  }
}

export function cancelSignIn() {
  signInCode.value = null;
  call('cancelSignIn');
}

export function signOut() {
  call('signOut');
  signedIn.value = false;
  consoles.value = null;
}

export async function loadConsoles() {
  if (loading.value) {
    return;
  }
  loading.value = true;
  error.value = '';
  try {
    consoles.value = await request('consoles');
  } catch (e) {
    error.value = describe(e);
  } finally {
    loading.value = false;
  }
}
