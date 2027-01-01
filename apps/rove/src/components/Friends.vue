<script lang="ts" setup>
import { ref, $navigateBack, $navigateTo } from 'nativescript-vue';
import ConnectPlayStation from './ConnectPlayStation.vue';
import FriendList from './FriendList.vue';

const shown = ref(true);
</script>

<template>
  <Page actionBarHidden="true" @navigatedTo="shown = true" @navigatingFrom="shown = false">
    <div class="h-full w-full">
      <FriendList v-if="shown" canConnect @connect="$navigateTo(ConnectPlayStation)" @back="$navigateBack()" />
    </div>
  </Page>
</template>
