<script lang="ts">
	import { page } from '$app/state';
	import Button from '$lib/components/ui/button.svelte';
</script>

<div class="flex flex-col items-center gap-4 py-20 text-center">
	<p class="text-5xl font-semibold tracking-tight">{page.status}</p>
	<p class="text-sm text-muted-foreground">{page.error?.message ?? 'Something went wrong.'}</p>
	<Button href="/">Go home</Button>
</div>
