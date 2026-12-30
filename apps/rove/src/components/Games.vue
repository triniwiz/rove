<script lang="ts" setup>
import { ref, $navigateBack, $navigateTo } from 'nativescript-vue';
import type { Console, Game } from '@rove/native';
import GameList from './GameList.vue';
import Stream from './Stream.vue';

const props = defineProps<{ console: Console }>();
const shown = ref(true);

function play(game: Game) {
  $navigateTo(Stream, { props: { console: props.console, game } });
}
</script>

<template>
  <Page actionBarHidden="true" @navigatedTo="shown = true" @navigatingFrom="shown = false">
    <div class="h-full w-full">
      <GameList v-if="shown" :console="props.console" @pick="play" @back="$navigateBack()" />
    </div>
  </Page>
</template>
