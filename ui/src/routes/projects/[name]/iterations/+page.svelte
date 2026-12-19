<script lang="ts">
	import { onMount } from 'svelte';
	import { page } from '$app/state';
	import { api } from '$lib/api';
	import Button from '$lib/components/ui/button.svelte';
	import Card from '$lib/components/ui/card.svelte';
	import Input from '$lib/components/ui/input.svelte';
	import Badge from '$lib/components/ui/badge.svelte';
	import { toast } from '$lib/stores';

	const name = $derived(page.params.name ?? '');
	let iterations = $state<any[]>([]);
	let issues = $state<any[]>([]);
	let newName = $state('');
	let error = $state('');

	async function load() {
		try {
			const [its, iss] = await Promise.all([
				api.get<any>(`/api/projects/${encodeURIComponent(name)}/iterations`),
				api.get<any>(`/api/issues?name=${encodeURIComponent(name)}`)
			]);
			iterations = its.iterations ?? [];
			issues = iss.issues ?? [];
		} catch (e) {
			error = String(e).replace(/^Error:\s*/, '');
		}
	}
	onMount(load);

	async function create(e: Event) {
		e.preventDefault();
		await api.post(`/api/projects/${encodeURIComponent(name)}/iterations`, { name: newName });
		newName = '';
		toast('Iteration created');
		load();
	}
</script>

<div class="space-y-6">
	<h1 class="text-2xl font-semibold tracking-tight">Iterations</h1>
	{#if error}<p class="text-sm text-destructive">{error}</p>{/if}
	<Card class="py-2">
		<div class="px-2">
			{#if iterations.length === 0}
				<p class="py-8 text-center text-sm text-muted-foreground">No iterations yet.</p>
			{:else}
				<ul class="divide-y">
					{#each iterations as it (it.id)}
						<li class="flex items-center gap-3 px-4 py-3">
							<span class="font-medium">{it.name}</span>
							<Badge variant="secondary">{issues.filter((i) => i.iteration_id === it.id).length} issues</Badge>
						</li>
					{/each}
				</ul>
			{/if}
		</div>
	</Card>
	<form class="flex max-w-md gap-2" onsubmit={create}>
		<Input bind:value={newName} placeholder="Iteration name" required />
		<Button type="submit">Create iteration</Button>
	</form>
</div>
