import { ref } from 'nativescript-vue';
import { request, type Game } from '@rove/native';
import { describe } from './account';

const lists = new Map<string, Game[]>();

/** What a console has installed. The last answer shows at once, while a new one loads. */
export function useGames(console: string) {
  const games = ref<Game[] | null>(lists.get(console) ?? null);
  const error = ref('');
  const loading = ref(false);

  async function load() {
    if (loading.value) {
      return;
    }
    loading.value = true;
    error.value = '';
    try {
      games.value = await request('games', { console });
      lists.set(console, games.value);
    } catch (e) {
      error.value = describe(e);
    } finally {
      loading.value = false;
    }
  }

  load();
  return { games, error, loading, load };
}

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
