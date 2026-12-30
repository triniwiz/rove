<script lang="ts" setup>
const props = defineProps<{ name: string; modelValue: boolean; focused?: boolean }>();
const emit = defineEmits<{ 'update:modelValue': [value: boolean] }>();
</script>

<template>
  <div
    class="flex h-11 flex-row items-center rounded-full border-2 px-1"
    :class="focused ? 'border-white' : 'border-transparent'"
    :accessible="true"
    accessibilityRole="switch"
    :accessibilityLabel="name"
    :accessibilityState="modelValue ? 'checked' : 'unchecked'"
    @tap="emit('update:modelValue', !props.modelValue)"
  >
    <div class="flex h-8 w-14 flex-row items-center rounded-full p-1" :class="modelValue ? 'justify-end bg-emerald-500' : 'justify-start bg-slate-400/60'">
      <div class="size-6 rounded-full bg-white" />
    </div>
  </div>
</template>
