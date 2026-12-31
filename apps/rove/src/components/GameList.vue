<script lang="ts" setup>
import { computed, onUnmounted, ref, watch } from 'nativescript-vue';
import type { Console, Game } from '@rove/native';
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
const tiles = new Map<string, any>();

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

function keep(id: string, element: any) {
  if (element) {
    tiles.set(id, element.nativeView ?? element.$el?.nativeView);
  } else {
    tiles.delete(id);
  }
}

/** Goes to the next tile that way. Up and down, that's the closest one in the next row. */
function move(dx: number, dy: number) {
  const center = (i: number) => {
    const r = found.value[i] && tiles.get(found.value[i].id)?.getBoundingClientRect();
    return r && { x: r.left + r.width / 2, y: r.top + r.height / 2 };
  };
  const sameRow = (a: { y: number }, b: { y: number }) => Math.abs(a.y - b.y) < 1;
  const from = center(focused.value);
  if (!from) {
    return;
  }
  const step = dx || dy;
  let best = -1;
  let row = from;
  for (let i = focused.value + step, to = center(i); to; i += step, to = center(i)) {
    if (dx) {
      best = sameRow(from, to) ? i : -1;
      break;
    }
    if (sameRow(from, to)) {
      continue;
    }
    if (best < 0) {
      row = to;
    } else if (!sameRow(row, to) || Math.abs(to.x - from.x) >= Math.abs(center(best)!.x - from.x)) {
      break;
    }
    best = i;
  }
  if (best >= 0) {
    focused.value = best;
    tiles.get(found.value[best].id)?.scrollIntoView({ block: 'center', behavior: 'smooth' });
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
    <div v-if="art" class="absolute left-0 right-0 top-0 h-3/4 opacity-60">
      <div class="h-full w-full overflow-hidden" :style="{ maskImage: FADE }">
        <img :src="art" class="h-full w-full object-cover" />
      </div>
    </div>
    <Scroll class="absolute inset-0 h-full w-full">
      <main class="mx-auto flex w-full max-w-5xl flex-col gap-6 px-5 py-8">
        <header class="flex flex-row items-center gap-4">
          <h1 class="flex-1 text-4xl font-bold text-slate-900 dark:text-white">Games</h1>
          <button class="btn btn-quiet" :isEnabled="!loading" @tap="load">{{ loading ? 'Looking…' : 'Refresh' }}</button>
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
        <p v-else-if="!games" class="card text-base text-slate-600 dark:text-slate-400">Asking your Xbox what it has…</p>

        <section v-for="section in sections" :key="section.name" class="flex flex-col gap-4">
          <h2 class="text-2xl font-bold text-slate-900 dark:text-white">{{ section.name }}</h2>
          <div class="grid grid-cols-[repeat(auto-fill,minmax(150,1fr))] gap-4">
            <article
              v-for="game in section.items"
              :key="game.id"
              v-memo="[game, game === selected]"
              :ref="(element: any) => keep(game.id, element)"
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
