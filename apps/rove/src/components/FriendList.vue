<script lang="ts" setup>
import { computed, onUnmounted, ref } from 'nativescript-vue';
import { playStationOnline, signedIn } from '../lib/account';
import { useFriends } from '../lib/friends';
import { watchNavigation } from '../lib/gamepads';
import { canGoOnline } from '../lib/playstation';

const emit = defineEmits<{ back: []; connect: [] }>();
const props = defineProps<{ canConnect?: boolean }>();
const connectable = computed(() => props.canConnect && canGoOnline && !playStationOnline.value);
const { friends, errors, loading, load } = useFriends();
const scroll = ref<any>(null);
const SYSTEM_COLORS = {
  Xbox: 'bg-emerald-600/15 text-emerald-700 dark:text-emerald-400',
  PlayStation: 'bg-blue-600/15 text-blue-700 dark:text-blue-400',
};

const sections = computed(() =>
  [
    { name: 'Online', items: (friends.value ?? []).filter((f) => f.online) },
    { name: 'Offline', items: (friends.value ?? []).filter((f) => !f.online) },
  ].filter((s) => s.items.length),
);

const controller = ref(false);
const stopNavigation = watchNavigation({
  onConnected: (connected) => (controller.value = connected),
  onAccept: () => connectable.value && emit('connect'),
  onMove: (_, dy) => scroll.value?.nativeView.scrollBy({ top: dy * 160, behavior: 'smooth' }),
  onBack: () => emit('back'),
});
onUnmounted(stopNavigation);
</script>

<template>
  <Scroll ref="scroll" class="h-full w-full">
    <main class="mx-auto flex w-full max-w-5xl flex-col gap-6 px-5 py-8">
      <header class="flex flex-row items-center gap-2">
        <h1 class="flex-1 text-4xl font-bold text-slate-900 dark:text-white">Friends</h1>
        <button class="btn btn-quiet" :isEnabled="!loading" @tap="load">{{ loading ? 'Looking…' : 'Refresh' }}</button>
        <button class="btn btn-quiet" @tap="emit('back')">Back</button>
      </header>

      <section v-if="connectable" class="card flex flex-row flex-wrap items-center gap-4">
        <p class="grow shrink basis-64 text-base text-slate-600 dark:text-slate-400">Your PlayStation friends can be in this list too.</p>
        <button class="btn btn-main" @tap="emit('connect')">{{ controller ? 'Add PlayStation friends (A)' : 'Add PlayStation friends' }}</button>
      </section>
      <p v-for="error in errors" :key="error" class="card text-base text-red-600 dark:text-red-400">{{ error }}</p>
      <div v-if="!friends" class="grid grid-cols-[repeat(auto-fill,minmax(280,1fr))] gap-4">
        <div v-for="i in 6" :key="i" class="card flex animate-breathe flex-row items-center gap-4 p-4">
          <div class="bone size-16" />
          <div class="flex flex-1 flex-col gap-3">
            <div class="bone h-4 w-32" />
            <div class="bone h-3 w-20" />
          </div>
        </div>
      </div>
      <p v-else-if="!friends.length && !errors.length && (signedIn || playStationOnline)" class="card text-base text-slate-600 dark:text-slate-400">There are no friends to show yet.</p>

      <section v-for="section in sections" :key="section.name" class="flex flex-col gap-4">
        <h2 class="text-2xl font-bold text-slate-900 dark:text-white">{{ section.name }} · {{ section.items.length }}</h2>
        <div class="grid grid-cols-[repeat(auto-fill,minmax(280,1fr))] gap-4">
          <article
            v-for="friend in section.items"
            :key="friend.id"
            class="flex flex-row items-center gap-4 rounded-3xl border border-white/70 bg-white/75 p-4 dark:border-white/10 dark:bg-slate-900/70"
          >
            <div class="relative size-16">
              <img v-if="friend.image" :src="friend.image" class="size-16 overflow-hidden rounded-full" :class="friend.online ? '' : 'opacity-50'" />
              <div v-else class="flex size-16 items-center justify-center rounded-full" :class="friend.online ? 'bg-emerald-600' : 'bg-slate-500'">
                <span class="text-2xl font-bold text-white">{{ friend.gamertag.charAt(0).toUpperCase() }}</span>
              </div>
              <div v-if="friend.online" class="absolute bottom-0 right-0 size-5 rounded-full border-2 border-white bg-emerald-500 dark:border-slate-900" />
            </div>
            <div class="flex flex-1 flex-col gap-1">
              <div class="flex flex-row items-center gap-2">
                <h3 class="shrink text-lg font-semibold text-slate-900 dark:text-white">{{ friend.gamertag }}</h3>
                <span class="rounded-full px-2 py-1 text-xs font-semibold" :class="SYSTEM_COLORS[friend.system]">{{ friend.system }}</span>
              </div>
              <span class="text-sm" :class="friend.online ? 'text-emerald-700 dark:text-emerald-400' : 'text-slate-600 dark:text-slate-400'">
                {{ friend.activity || (friend.online ? 'Online' : 'Offline') }}
              </span>
            </div>
          </article>
        </div>
      </section>
    </main>
  </Scroll>
</template>
