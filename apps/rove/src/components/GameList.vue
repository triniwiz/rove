<script lang="ts" setup>
import { computed, onUnmounted, ref, watch } from 'nativescript-vue';
import type { Console, Game } from '@rove/native';
import { useTiles } from '../lib/focus';
import { search, softCover, useGames } from '../lib/games';
import { watchNavigation } from '../lib/gamepads';
import { setTyping } from '../lib/keyboard';

const props = defineProps<{ console: Console }>();
const emit = defineEmits<{ pick: [game: Game]; back: [] }>();

const { games, error, loading, load } = useGames(props.console.serverId);
const query = ref('');
const focused = ref(0);
const controller = ref(false);
const FADE = 'linear-gradient(to bottom, transparent, black 30%, transparent)';
const tiles = useTiles();

const found = computed(() => search(games.value ?? [], query.value));
const sections = computed(() =>
  [
    { name: 'Games', items: found.value.filter((g) => g.kind === 'game') },
    { name: 'Apps', items: found.value.filter((g) => g.kind === 'app') },
  ].filter((s) => s.items.length),
);
watch(query, () => (focused.value = 0));
const selected = computed(() => (controller.value ? found.value[focused.value] : undefined));

const art = ref('');
let artTimer: ReturnType<typeof setTimeout> | undefined;
/** Waits until the selection rests, so that moving through the list doesn't load every cover again. */
watch(
  () => (selected.value ?? found.value.find((g) => g.image))?.image,
  (image) => {
    clearTimeout(artTimer);
    artTimer = setTimeout(() => (art.value = image ? softCover(image) : art.value), art.value ? 300 : 0);
  },
  { immediate: true },
);

function move(dx: number, dy: number) {
  const ids = found.value.map((g) => g.id);
  const next = tiles.next(ids, ids[focused.value], dx, dy);
  if (next) {
    focused.value = ids.indexOf(next);
    tiles.reveal(next);
  }
}

const stopNavigation = watchNavigation({
  onConnected: (connected) => (controller.value = connected),
  onDevice: () => (controller.value = true),
  onMove: move,
  onAccept: () => found.value[focused.value] && emit('pick', found.value[focused.value]),
  onBack: () => emit('back'),
});
onUnmounted(() => {
  clearTimeout(artTimer);
  stopNavigation();
  setTyping(false);
});
</script>

<template>
  <div class="relative h-full w-full">
    <div v-if="art" class="absolute left-0 right-0 top-0 h-3/4 overflow-hidden opacity-60" :style="{ maskImage: FADE }">
      <img :src="art" class="h-full w-full object-cover" />
    </div>
    <Scroll class="absolute inset-0 h-full w-full">
      <main class="mx-auto flex w-full max-w-5xl flex-col gap-6 px-5 py-8">
        <header class="flex flex-row items-center gap-2">
          <h1 class="flex-1 text-4xl font-bold text-slate-900 dark:text-white">Games</h1>
          <button class="btn btn-quiet" :isEnabled="!loading" @tap="load(true)">{{ loading ? 'Looking…' : 'Refresh' }}</button>
          <button class="btn btn-quiet" @tap="emit('back')">Back</button>
        </header>

        <input
          :value="query"
          @focus="setTyping(true)"
          @blur="setTyping(false)"
          @input="query = $event.target.value"
          @keydown="$event.key === 'Escape' && emit('back')"
          type="search"
          placeholder="Search games and apps"
          class="w-full rounded-2xl border border-white/70 bg-white/80 px-5 py-3 text-lg text-slate-900 dark:border-white/15 placeholder:text-slate-500 dark:bg-slate-900/80 dark:text-white dark:placeholder:text-slate-400"
        />

        <p v-if="error" class="card text-base text-red-600 dark:text-red-400">{{ error }}</p>
        <p v-else-if="games && !found.length" class="card text-base text-slate-600 dark:text-slate-400">
          {{ query.trim() ? `Nothing installed is called “${query.trim()}”.` : 'Nothing is installed on this console.' }}
        </p>
        <div v-else-if="!games" class="grid grid-cols-[repeat(auto-fill,minmax(150,1fr))] gap-4">
          <div v-for="i in 10" :key="i" class="flex animate-breathe flex-col items-center gap-3">
            <div class="bone aspect-square w-full rounded-3xl" />
            <div class="bone h-3 w-24" />
          </div>
        </div>

        <section v-for="section in sections" :key="section.name" class="flex flex-col gap-4">
          <h2 class="text-2xl font-bold text-slate-900 dark:text-white">{{ section.name }}</h2>
          <div class="grid grid-cols-[repeat(auto-fill,minmax(150,1fr))] gap-4">
            <article
              v-for="game in section.items"
              :key="game.id"
              v-memo="[game, game === selected]"
              :ref="(element: any) => tiles.keep(game.id, element)"
              class="flex flex-col gap-2"
              @tap="emit('pick', game)"
            >
              <div class="cover-shadow rounded-3xl border-4" :class="game === selected ? 'border-emerald-500' : 'border-transparent'">
                <img v-if="game.image" :src="game.image" class="aspect-square w-full overflow-hidden rounded-2xl" />
                <div v-else class="flex aspect-square w-full items-center justify-center rounded-2xl bg-emerald-700 p-3">
                  <span class="text-center text-lg font-bold text-white">{{ game.name }}</span>
                </div>
              </div>
              <span class="px-2 text-center text-sm font-semibold text-slate-900 dark:text-white">{{ game.name }}</span>
            </article>
          </div>
        </section>
      </main>
    </Scroll>
  </div>
</template>
