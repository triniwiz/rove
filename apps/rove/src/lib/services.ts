import { File, knownFolders, path } from '@nativescript/core';

/**
 * Environment variables for development builds:
 *
 * - ROVE_SERVICES points the app at `fake-xbox` instead of Microsoft's servers.
 * - ROVE_AUTOPLAY=1 signs in there and streams the first console with the stats shown, without any taps.
 *   With ROVE_AUTOPLAY=list it stops at the list of consoles.
 *
 * On Android they are system properties: `adb shell setprop debug.rove.autoplay 1`.
 * On Windows, Linux and HarmonyOS they are in `development.json`, in the app's documents folder.
 */
function variable(name: string): string | undefined {
  if (__DEV__ && __APPLE__) {
    return NSProcessInfo.processInfo.environment.objectForKey(name) ?? undefined;
  }
  if (__DEV__ && (__WINDOWS__ || __LINUX__ || __HARMONYOS__)) {
    const file = path.join(knownFolders.documents().path, 'development.json');
    return File.exists(file) ? JSON.parse(File.fromPath(file).readTextSync())[name] : undefined;
  }
  if (__DEV__ && __ANDROID__) {
    const property = `debug.${name.toLowerCase().replace('_', '.')}`;
    const output = java.lang.Runtime.getRuntime().exec(`getprop ${property}`).getInputStream();
    return new java.io.BufferedReader(new java.io.InputStreamReader(output)).readLine() || undefined;
  }
  return undefined;
}

export const developmentServices = () => variable('ROVE_SERVICES');
/** Never with a real account. */
export const developmentSignIn = () => !!developmentServices() && !!variable('ROVE_AUTOPLAY');
export const developmentAutoplay = () => !!developmentServices() && variable('ROVE_AUTOPLAY') === '1';
