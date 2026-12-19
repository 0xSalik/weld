<script lang="ts">
	import { onMount } from 'svelte';
	import { page } from '$app/state';
	import { api } from '$lib/api';
	import Button from '$lib/components/ui/button.svelte';
	import Card from '$lib/components/ui/card.svelte';
	import Input from '$lib/components/ui/input.svelte';
	import Label from '$lib/components/ui/label.svelte';
	import Textarea from '$lib/components/ui/textarea.svelte';
	import { toast } from '$lib/stores';

	const name = $derived(page.params.name ?? '');
	let pages = $state<string[]>([]);
	let error = $state('');
	let newPage = $state('');
	let content = $state('');

	async function load() {
		try {
			const r = await api.get<any>(`/api/projects/${encodeURIComponent(name)}/wiki`);
			pages = r.pages ?? [];
		} catch (e) {
			error = String(e).replace(/^Error:\s*/, '');
		}
	}
	onMount(load);

	async function create(e: Event) {
		e.preventDefault();
		await api.put(`/api/projects/${encodeURIComponent(name)}/wiki/${encodeURIComponent(newPage)}`, { content });
		toast('Wiki page saved');
		newPage = '';
		content = '';
		load();
	}
</script>

<div class="space-y-6">
	<h1 class="text-2xl font-semibold tracking-tight">Wiki</h1>
	{#if error}<p class="text-sm text-destructive">{error}</p>{/if}
	<Card class="py-2">
		<div class="px-2">
			{#if pages.length === 0}
				<p class="px-4 py-8 text-center text-sm text-muted-foreground">No wiki pages yet.</p>
			{:else}
				<ul class="divide-y">
					{#each pages as p (p)}
						<li class="px-4 py-3">
							<a class="font-medium hover:underline" href={`/projects/${name}/wiki/${p}`}>{p}</a>
						</li>
					{/each}
				</ul>
			{/if}
		</div>
	</Card>
	<Card class="py-5">
		<form class="space-y-4 px-6" onsubmit={create}>
			<h2 class="text-base font-semibold">New page</h2>
			<div class="space-y-1.5">
				<Label for="wp">Page name</Label>
				<Input id="wp" bind:value={newPage} required />
			</div>
			<div class="space-y-1.5">
				<Label for="wc">Content (Markdown)</Label>
				<Textarea id="wc" bind:value={content} rows={8} />
			</div>
			<Button type="submit">Create page</Button>
		</form>
	</Card>
</div>
