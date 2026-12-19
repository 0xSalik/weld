<script lang="ts">
	import { onMount } from 'svelte';
	import { page } from '$app/state';
	import { api } from '$lib/api';
	import Button from '$lib/components/ui/button.svelte';
	import Card from '$lib/components/ui/card.svelte';
	import Textarea from '$lib/components/ui/textarea.svelte';
	import { toast } from '$lib/stores';

	const name = $derived(page.params.name ?? '');
	const pageName = $derived(page.params.page ?? '');
	let data = $state<any>(null);
	let error = $state('');
	let editing = $state(false);
	let content = $state('');

	async function load() {
		try {
			data = await api.get<any>(`/api/projects/${encodeURIComponent(name)}/wiki/${encodeURIComponent(pageName)}`);
			content = data.content;
		} catch (e) {
			error = String(e).replace(/^Error:\s*/, '');
		}
	}
	onMount(load);

	async function save(e: Event) {
		e.preventDefault();
		await api.put(`/api/projects/${encodeURIComponent(name)}/wiki/${encodeURIComponent(pageName)}`, { content });
		editing = false;
		toast('Wiki page saved');
		load();
	}
</script>

<div class="space-y-4">
	<div class="flex items-center justify-between">
		<h1 class="text-2xl font-semibold tracking-tight">{pageName}</h1>
		<span class="flex gap-2">
			<Button variant="ghost" size="sm" href={`/projects/${name}/wiki`}>All pages</Button>
			<Button variant="outline" size="sm" onclick={() => (editing = !editing)}>{editing ? 'Cancel' : 'Edit'}</Button>
		</span>
	</div>
	{#if error}<p class="text-sm text-destructive">{error}</p>{/if}
	<Card class="py-6">
		<div class="px-6">
			{#if editing}
				<form class="space-y-3" onsubmit={save}>
					<Textarea bind:value={content} rows={16} class="font-mono text-[13px]" />
					<Button type="submit">Save page</Button>
				</form>
			{:else if data}
				<div class="prose-sm max-w-none [&>h1]:text-2xl [&>h1]:font-semibold [&>h2]:mt-5 [&>h2]:text-lg [&>h2]:font-semibold [&>p]:my-2 [&>ul]:my-2 [&>ul]:list-disc [&>ul]:pl-5 [&>pre]:my-3 [&>pre]:overflow-auto [&>pre]:rounded-lg [&>pre]:bg-muted [&>pre]:p-3">
					{@html data.html}
				</div>
			{/if}
		</div>
	</Card>
</div>
