/**
 * Environment variables for development builds:
 *
 * - ROVE_SERVICES points the app at `fake-xbox` instead of Microsoft's servers.
 * - ROVE_AUTOPLAY=1 signs in there and streams the first console with the stats shown, without any taps.
 *   With ROVE_AUTOPLAY=list it stops at the list of consoles.
 */
function variable(name: string): string | undefined {
  if (__DEV__ && __APPLE__) {
    return NSProcessInfo.processInfo.environment.objectForKey(name) ?? undefined;
  }
  return undefined;
}

export const developmentServices = () => variable('ROVE_SERVICES');
/** Never with a real account. */
export const developmentSignIn = () => !!developmentServices() && !!variable('ROVE_AUTOPLAY');
export const developmentAutoplay = () => !!developmentServices() && variable('ROVE_AUTOPLAY') === '1';
