<script lang="ts">
  import { caption } from './caption';
  import Greeting from '$lib/Greeting.svelte';
  import type { PageData } from './$types';
  let { data }: { data: PageData } = $props();
</script>
<Greeting label={data.title} />
<a href="/people/ada">{caption}</a>
