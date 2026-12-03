<script lang="ts">
  import UserCard from './UserCard.svelte';
  import Counter from './Counter.svelte';
  let count = $state(0);
</script>
<UserCard displayName="Ada" />
<Counter bind:value={count} />
