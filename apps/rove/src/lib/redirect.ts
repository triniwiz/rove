import { File, path } from '@nativescript/core';

export const catchesRedirects = __LINUX__;

const SUPPORTS_URIS = 2;
const LOOK_AGAIN_MS = 300;

export function catchRedirect(redirect: string, landed: (address: string) => void): () => void {
  const folder = path.join(g_get_user_runtime_dir(), 'rove');
  g_mkdir_with_parents(folder, 0o700);
  const script = File.fromPath(path.join(folder, 'redirect.sh'));
  const answer = path.join(folder, 'redirect');
  script.writeTextSync(`printf %s "$1" > '${answer}.new' && mv '${answer}.new' '${answer}'\n`);

  const type = `x-scheme-handler/${redirect.split(':')[0]}`;
  const handler = g_app_info_create_from_commandline(`/bin/sh ${script.path}`, 'Rove', SUPPORTS_URIS, null);
  g_app_info_set_as_default_for_type(handler, type, null);

  let waiting = true;
  const timer = setInterval(() => {
    if (File.exists(answer)) {
      const address = File.fromPath(answer).readTextSync();
      stop();
      landed(address);
    }
  }, LOOK_AGAIN_MS);

  function stop() {
    if (!waiting) {
      return;
    }
    waiting = false;
    clearInterval(timer);
    g_app_info_reset_type_associations(type);
    g_app_info_delete(handler);
    g_object_unref(handler);
    script.removeSync();
    if (File.exists(answer)) {
      File.fromPath(answer).removeSync();
    }
  }

  return stop;
}
