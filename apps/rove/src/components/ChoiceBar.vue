<script lang="ts" setup generic="T extends string | number">
defineProps<{ options: { name: string; value: T }[]; modelValue: T }>();
const emit = defineEmits<{ 'update:modelValue': [value: T] }>();
</script>

<template>
  <div class="flex flex-row rounded-2xl bg-slate-900/10 p-1 dark:bg-white/10">
    <button
      v-for="option in options"
      :key="option.value"
      class="flex-1 rounded-xl px-3 py-2 text-center text-base font-semibold"
      :class="modelValue === option.value ? 'bg-white text-slate-900 dark:bg-slate-600 dark:text-white' : 'bg-transparent text-slate-600 dark:text-slate-300'"
      @tap="emit('update:modelValue', option.value)"
    >
      {{ option.name }}
    </button>
  </div>
</template>
