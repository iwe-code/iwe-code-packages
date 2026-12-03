<script setup lang="ts">
defineProps<{ displayName: string }>();
const emit = defineEmits<{ select: [name: string] }>();
defineSlots<{ default(props: { label: string }): unknown }>();
</script>
<template>
  <button class="card" @click="emit('select', displayName)">
    <slot :label="displayName">{{ displayName }}</slot>
  </button>
</template>
<style scoped lang="scss">
.card { box-sizing: border-box; }
</style>
