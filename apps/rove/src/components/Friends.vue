<script lang="ts" setup>
import { $navigateBack } from 'nativescript-vue';
import FriendList from './FriendList.vue';
</script>

<template>
  <Page actionBarHidden="true">
    <div class="h-full w-full">
      <FriendList @back="$navigateBack()" />
    </div>
  </Page>
</template>
