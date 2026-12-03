<script setup lang="ts">
const greeting = useGreeting();
</script>
<template>
  <section>
    <ProfileCard :label="greeting" />
    <NuxtLink to="/people/ada">Ada</NuxtLink>
    <NuxtPage />
  </section>
</template>
