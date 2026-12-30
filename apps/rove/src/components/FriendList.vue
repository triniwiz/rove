<script lang="ts" setup>
import { computed, onUnmounted, ref } from 'nativescript-vue';
import { useFriends } from '../lib/friends';
import { watchNavigation } from '../lib/gamepads';

const emit = defineEmits<{ back: [] }>();
const { friends, error, loading, load } = useFriends();
const scroll = ref<any>(null);

const sections = computed(() =>
  [
    { name: 'Online', items: (friends.value ?? []).filter((f) => f.online) },
    { name: 'Offline', items: (friends.value ?? []).filter((f) => !f.online) },
  ].filter((s) => s.items.length),
);

const stopNavigation = watchNavigation({
  onMove: (_, dy) => scroll.value?.nativeView.scrollBy({ top: dy * 160, behavior: 'smooth' }),
  onBack: () => emit('back'),
});
onUnmounted(stopNavigation);
</script>

<template>
  <Scroll ref="scroll" class="h-full w-full bg-slate-50 dark:bg-slate-950">
    <main class="mx-auto flex w-full max-w-5xl flex-col gap-6 px-5 py-8">
      <header class="flex flex-row items-center gap-4">
        <h1 class="flex-1 text-4xl font-bold text-slate-900 dark:text-white">Friends</h1>
        <button class="btn btn-quiet" :isEnabled="!loading" @tap="load">{{ loading ? 'Looking…' : 'Refresh' }}</button>
        <button class="btn btn-quiet" @tap="emit('back')">Back</button>
      </header>

      <p v-if="error" class="card text-base text-red-600 dark:text-red-400">{{ error }}</p>
      <p v-else-if="!friends" class="card text-base text-slate-600 dark:text-slate-400">Looking for your friends…</p>
      <p v-else-if="!friends.length" class="card text-base text-slate-600 dark:text-slate-400">This account has no friends on Xbox yet.</p>

      <section v-for="section in sections" :key="section.name" class="flex flex-col gap-4">
        <h2 class="text-2xl font-bold text-slate-900 dark:text-white">{{ section.name }} · {{ section.items.length }}</h2>
        <div class="grid grid-cols-[repeat(auto-fill,minmax(280,1fr))] gap-4">
          <article
            v-for="friend in section.items"
            :key="friend.id"
            class="flex flex-row items-center gap-4 rounded-2xl border border-slate-200 bg-white p-3 dark:border-slate-800 dark:bg-slate-900"
          >
            <img v-if="friend.image" :src="friend.image" class="size-14 rounded-full" />
            <div v-else class="flex size-14 items-center justify-center rounded-full bg-emerald-700">
              <span class="text-xl font-bold text-white">{{ friend.gamertag.charAt(0).toUpperCase() }}</span>
            </div>
            <div class="flex flex-1 flex-col gap-1">
              <h3 class="text-base font-semibold text-slate-900 dark:text-white">{{ friend.gamertag }}</h3>
              <span class="text-sm" :class="friend.online ? 'text-emerald-600 dark:text-emerald-400' : 'text-slate-600 dark:text-slate-400'">
                {{ friend.activity || (friend.online ? 'Online' : 'Offline') }}
              </span>
            </div>
          </article>
        </div>
      </section>
    </main>
  </Scroll>
</template>
