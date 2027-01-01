import { computed, ref, watch } from 'nativescript-vue';
import { request, type Game } from '@rove/native';
import { consoles, describe, playStationOnline, signedIn } from './account';

const PLAYSTATION = 'playstation-';
const available = (console: string) => (console.startsWith(PLAYSTATION) ? playStationOnline.value : signedIn.value);

const lists = ref<Record<string, Game[]>>({});

async function findArt(console: string) {
  const games = await request('playStationArt', { console }).catch(() => null);
  if (games && available(console)) {
    lists.value = { ...lists.value, [console]: games };
  }
}

async function fetchGames(console: string, fresh = false) {
  const games = await request('games', { console, fresh });
  if (available(console)) {
    lists.value = { ...lists.value, [console]: games };
  }
  if (console.startsWith(PLAYSTATION) && games.some((game) => !game.image)) {
    findArt(console);
  }
}

watch([signedIn, playStationOnline], () => {
  lists.value = Object.fromEntries(Object.entries(lists.value).filter(([console]) => available(console)));
});
watch(consoles, async (list) => {
  for (const { serverId } of list ?? []) {
    // The list itself shows what went wrong, when it's opened.
    await fetchGames(serverId).catch(() => {});
  }
});

/** Without the apps. 0 until they're known. */
export const gameCount = (console: string) => lists.value[console]?.filter((game) => game.kind === 'game').length ?? 0;

/** What a console has installed. The last answer shows at once, while a new one loads. */
export function useGames(console: string) {
  const games = computed(() => lists.value[console] ?? null);
  const error = ref('');
  const loading = ref(false);

  async function load(fresh = false) {
    if (loading.value) {
      return;
    }
    loading.value = true;
    error.value = '';
    try {
      await fetchGames(console, fresh);
    } catch (e) {
      error.value = describe(e);
    } finally {
      loading.value = false;
    }
  }

  load();
  return { games, error, loading, load };
}

/** Very small, so that it looks out of focus when it's enlarged. */
export const softCover = (image: string) =>
  /^https:\/\/image\.api\.playstation\.com\/[^?]*$/.test(image) ? `${image}?w=40` : image.replace(/\bw=\d+&h=\d+/, 'w=24&h=24');

const ACCENTED = 'àáâãäåçèéêëìíîïñòóôõöùúûüýÿ';
const PLAIN = 'aaaaaaceeeeiiiinooooouuuuyy';

/** Without accents and punctuation. The runtime's V8 has neither `normalize` nor `\p{…}`. */
const simple = (text: string) =>
  text
    .toLowerCase()
    .replace(/[à-ÿ]/g, (c) => PLAIN[ACCENTED.indexOf(c)] ?? c)
    .replace(/['’™®©]/g, '')
    .replace(/[!-/:-@[-`{-~\u2010-\u2027]/g, ' ');

/** The games whose names have a word starting with each word of the query. */
export function search(games: Game[], query: string): Game[] {
  const wanted = simple(query).split(/\s+/).filter(Boolean);
  return games.filter((game) => {
    const words = simple(game.name).split(/\s+/);
    return wanted.every((w) => words.some((word) => word.startsWith(w)));
  });
}
