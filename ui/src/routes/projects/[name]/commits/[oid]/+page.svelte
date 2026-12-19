<script lang="ts">
	import { onMount } from 'svelte';
	import { page } from '$app/state';
	import { api } from '$lib/api';
	import Card from '$lib/components/ui/card.svelte';
	import Badge from '$lib/components/ui/badge.svelte';

	const name = $derived(page.params.name ?? '');
	const oid = $derived(page.params.oid ?? '');
	let data = $state<any>(null);
	let error = $state('');

	onMount(async () => {
		try {
			data = await api.get<any>(`/api/projects/${encodeURIComponent(name)}/commits/${encodeURIComponent(oid)}`);
		} catch (e) {
			error = String(e).replace(/^Error:\s*/, '');
		}
	});
</script>

<div class="space-y-4">
	<h1 class="font-mono text-lg font-semibold tracking-tight">Commit {oid.slice(0, 12)}</h1>
	{#if error}<p class="text-sm text-destructive">{error}</p>{/if}
	{#if data?.signature}
		<Badge variant={data.signature.startsWith('verified') ? 'secondary' : 'destructive'}>
			{data.signature.startsWith('verified') ? '✓ ' : '✗ '}{data.signature}
		</Badge>
	{/if}
	<Card class="py-4">
		<div class="px-5">
			{#if data}
				<pre class="max-h-[75vh] overflow-auto rounded-lg bg-muted/60 p-4 font-mono text-[13px] leading-relaxed">{data.text}</pre>
			{:else if !error}
				<p class="py-8 text-center text-sm text-muted-foreground">Loading…</p>
			{/if}
		</div>
	</Card>
</div>
