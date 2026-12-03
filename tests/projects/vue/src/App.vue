<script setup lang="ts">
import UserCard from '@/UserCard.vue';
const handleSelect = (name: string) => name.toUpperCase();
</script>
<template>
  <UserCard displayName="Ada" @select="handleSelect" v-slot="{ label }">{{ label }}</UserCard>
</template>
