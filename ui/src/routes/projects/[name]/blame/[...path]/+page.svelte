<script lang="ts">
	import { onMount } from 'svelte';
	import { page } from '$app/state';
	import { api } from '$lib/api';
	import Card from '$lib/components/ui/card.svelte';

	const name = $derived(page.params.name ?? '');
	const path = $derived(page.params.path ?? '');
	let text = $state('');
	let error = $state('');

	onMount(async () => {
		try {
			const r = await api.get<any>(`/api/projects/${encodeURIComponent(name)}/blame?path=${encodeURIComponent(path)}`);
			text = r.text;
		} catch (e) {
			error = String(e).replace(/^Error:\s*/, '');
		}
	});
</script>

<div class="space-y-4">
	<h1 class="text-xl font-semibold tracking-tight">Blame — <span class="font-mono text-base">{path}</span></h1>
	{#if error}<p class="text-sm text-destructive">{error}</p>{/if}
	<Card class="py-4">
		<div class="px-5">
			<pre class="max-h-[75vh] overflow-auto rounded-lg bg-muted/60 p-4 font-mono text-[13px] leading-relaxed">{text}</pre>
		</div>
	</Card>
</div>
