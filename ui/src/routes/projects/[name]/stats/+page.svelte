<script lang="ts">
	import { onMount } from 'svelte';
	import { page } from '$app/state';
	import { api } from '$lib/api';
	import Card from '$lib/components/ui/card.svelte';
	import Badge from '$lib/components/ui/badge.svelte';

	const name = $derived(page.params.name ?? '');
	let data = $state<any>(null);
	let error = $state('');

	onMount(async () => {
		try {
			data = await api.get<any>(`/api/projects/${encodeURIComponent(name)}/stats`);
		} catch (e) {
			error = String(e).replace(/^Error:\s*/, '');
		}
	});

	const palette = ['#4aa8d8', '#222831', '#c0302c', '#243b9b', '#8fd15c', '#e08b2c', '#3e72a8', '#555555'];
	const slocEntries = $derived(data ? Object.entries(data.sloc ?? {}) as [string, number][] : []);
	const total = $derived(slocEntries.reduce((a, [, n]) => a + n, 0));
</script>

<div class="space-y-6">
	<h1 class="text-2xl font-semibold tracking-tight">Statistics</h1>
	{#if error}<p class="text-sm text-destructive">{error}</p>{/if}
	{#if data}
		<div class="grid gap-4 sm:grid-cols-2 lg:grid-cols-4">
			{#each [['Files', data.files], ['Commits', data.commits], ['Branches', data.branches?.length ?? 0], ['Tags', data.tags?.length ?? 0]] as [label, value] (label)}
				<Card class="py-5"><div class="px-6"><p class="text-sm text-muted-foreground">{label}</p><p class="mt-1 text-3xl font-semibold">{value}</p></div></Card>
			{/each}
		</div>
		<Card class="py-5">
			<div class="px-6">
				<h2 class="text-base font-semibold">{total.toLocaleString()} lines by language</h2>
				<div class="mt-4 flex h-2.5 w-full overflow-hidden rounded-full">
					{#each slocEntries as [ext, lines], i (ext)}
						<span style="width: {total ? (lines / total) * 100 : 0}%; background: {palette[i % palette.length]}"></span>
					{/each}
				</div>
				<ul class="mt-4 grid gap-1.5 text-sm sm:grid-cols-2 lg:grid-cols-3">
					{#each slocEntries as [ext, lines], i (ext)}
						<li class="flex items-center gap-2">
							<span class="size-2.5 rounded-full" style="background: {palette[i % palette.length]}"></span>
							<span>{ext}</span>
							<span class="text-muted-foreground">{total ? ((lines / total) * 100).toFixed(1) : 0}% ({lines.toLocaleString()} lines)</span>
						</li>
					{/each}
				</ul>
				<div class="mt-5 flex flex-wrap gap-1.5">
					{#each data.branches ?? [] as b (b)}<Badge variant="outline">{b}</Badge>{/each}
					{#each data.tags ?? [] as t (t)}<Badge variant="secondary">{t}</Badge>{/each}
				</div>
			</div>
		</Card>
	{/if}
</div>
