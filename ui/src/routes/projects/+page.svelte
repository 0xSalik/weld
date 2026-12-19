<script lang="ts">
	import { onMount } from 'svelte';
	import { api } from '$lib/api';
	import Button from '$lib/components/ui/button.svelte';
	import Card from '$lib/components/ui/card.svelte';
	import Input from '$lib/components/ui/input.svelte';
	import { FolderGit2, Plus, Upload } from 'lucide-svelte';

	let projects = $state<any[]>([]);
	let filter = $state('');
	let error = $state('');

	onMount(async () => {
		try {
			const r = await api.get<any>('/api/projects');
			projects = r.projects ?? r;
		} catch (e) {
			error = String(e);
		}
	});

	const visible = $derived(
		projects.filter((p) => p.path.toLowerCase().includes(filter.toLowerCase()))
	);
</script>

<div class="space-y-6">
	<div class="flex flex-wrap items-end justify-between gap-3">
		<div>
			<h1 class="text-2xl font-semibold tracking-tight">Projects</h1>
			<p class="text-sm text-muted-foreground">Repositories you have access to.</p>
		</div>
		<div class="flex gap-2">
			<Button variant="outline" href="/import"><Upload class="size-4" /> Import</Button>
			<Button href="/projects/new"><Plus class="size-4" /> New project</Button>
		</div>
	</div>
	<Input bind:value={filter} placeholder="Filter projects…" />
	{#if error}<p class="text-sm text-destructive">{error}</p>{/if}
	<Card class="py-2">
		<div class="px-2">
			{#if visible.length === 0}
				<p class="py-10 text-center text-sm text-muted-foreground">No projects match.</p>
			{:else}
				<ul class="divide-y">
					{#each visible as p (p.id ?? p.path)}
						<li class="flex items-center gap-3 px-4 py-3.5">
							<FolderGit2 class="size-4 shrink-0 text-muted-foreground" />
							<a class="font-medium hover:underline" href={`/projects/${p.path}`}>{p.path}</a>
							<span class="truncate text-sm text-muted-foreground">{p.description ?? ''}</span>
							<Button variant="ghost" size="sm" class="ml-auto shrink-0" href={`/projects/${p.path}`}>Open</Button>
						</li>
					{/each}
				</ul>
			{/if}
		</div>
	</Card>
</div>
