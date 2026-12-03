<script lang="ts">
  let { value = $bindable(0) }: { value?: number } = $props();
</script>
<button class="counter" onclick={() => value++}>{value}</button>
<style>
  .counter { box-sizing: border-box; }
</style>
