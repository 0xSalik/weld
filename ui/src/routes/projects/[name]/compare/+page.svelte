<script lang="ts">
	import { onMount } from 'svelte';
	import { page } from '$app/state';
	import { api } from '$lib/api';
	import Button from '$lib/components/ui/button.svelte';
	import Card from '$lib/components/ui/card.svelte';
	import Input from '$lib/components/ui/input.svelte';

	const name = $derived(page.params.name ?? '');
	let a = $state(page.url.searchParams.get('a') ?? 'HEAD~1');
	let b = $state(page.url.searchParams.get('b') ?? 'HEAD');
	let text = $state('');
	let error = $state('');

	async function load() {
		error = '';
		try {
			const r = await api.get<any>(
				`/api/projects/${encodeURIComponent(name)}/compare?a=${encodeURIComponent(a)}&b=${encodeURIComponent(b)}`
			);
			text = r.text;
		} catch (e) {
			error = String(e).replace(/^Error:\s*/, '');
			text = '';
		}
	}
	onMount(load);
</script>

<div class="space-y-4">
	<h1 class="text-xl font-semibold tracking-tight">Compare revisions</h1>
	<form
		class="flex flex-wrap items-end gap-3"
		onsubmit={(e) => {
			e.preventDefault();
			load();
		}}
	>
		<div class="space-y-1.5">
			<label class="text-sm font-medium" for="ca">From</label>
			<Input id="ca" bind:value={a} />
		</div>
		<span class="pb-2 text-muted-foreground">→</span>
		<div class="space-y-1.5">
			<label class="text-sm font-medium" for="cb">To</label>
			<Input id="cb" bind:value={b} />
		</div>
		<Button type="submit">Compare</Button>
	</form>
	{#if error}<p class="text-sm text-destructive">{error}</p>{/if}
	<Card class="py-4">
		<div class="px-5">
			<pre class="max-h-[70vh] overflow-auto rounded-lg bg-muted/60 p-4 font-mono text-[13px] leading-relaxed">{text || 'No diff.'}</pre>
		</div>
	</Card>
</div>
