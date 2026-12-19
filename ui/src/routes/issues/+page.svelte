<script lang="ts">
	import { onMount } from 'svelte';
	import { api } from '$lib/api';
	import Card from '$lib/components/ui/card.svelte';
	import Input from '$lib/components/ui/input.svelte';
	import Badge from '$lib/components/ui/badge.svelte';

	let issues = $state<any[]>([]);
	let projects = $state<any[]>([]);
	let q = $state('');
	let error = $state('');

	async function load() {
		try {
			const r = await api.get<any>(`/api/issues${q ? `?q=${encodeURIComponent(q)}` : ''}`);
			issues = r.issues ?? [];
		} catch (e) {
			error = String(e).replace(/^Error:\s*/, '');
		}
	}

	onMount(async () => {
		await load();
		try {
			const p = await api.get<any>('/api/projects');
			projects = p.projects ?? p;
		} catch {}
	});

	function pathOf(pid: number) {
		return projects.find((p) => p.id === pid)?.path ?? '';
	}
</script>

<div class="space-y-6">
	<div>
		<h1 class="text-2xl font-semibold tracking-tight">Issues</h1>
		<p class="text-sm text-muted-foreground">All issues across projects. Query syntax: <code class="rounded bg-muted px-1">"State" is "Open"</code></p>
	</div>
	<form
		class="flex gap-2"
		onsubmit={(e) => {
			e.preventDefault();
			load();
		}}
	>
		<Input bind:value={q} placeholder="Filter issues…" class="max-w-md" />
		<button type="submit" class="inline-flex h-9 items-center rounded-md bg-primary px-4 text-sm font-medium text-primary-foreground shadow-xs hover:bg-primary/90">Search</button>
	</form>
	{#if error}<p class="text-sm text-destructive">{error}</p>{/if}
	<Card class="py-2">
		<div class="overflow-x-auto px-2">
			<table class="w-full text-sm">
				<thead>
					<tr class="border-b text-left text-xs text-muted-foreground">
						<th class="px-3 py-2 font-medium">Issue</th>
						<th class="px-3 py-2 font-medium">Project</th>
						<th class="px-3 py-2 font-medium">State</th>
					</tr>
				</thead>
				<tbody>
					{#each issues as i (i.id)}
						<tr class="border-b last:border-0 hover:bg-muted/40">
							<td class="px-3 py-2.5">
								<a class="font-medium hover:underline" href={`/projects/${pathOf(i.project_id)}/issues/${i.number}`}>#{i.number} {i.title}</a>
							</td>
							<td class="px-3 py-2.5 text-muted-foreground">{pathOf(i.project_id)}</td>
							<td class="px-3 py-2.5"><Badge variant="secondary">{i.state}</Badge></td>
						</tr>
					{:else}
						<tr><td colspan="3" class="px-3 py-8 text-center text-muted-foreground">No issues found.</td></tr>
					{/each}
				</tbody>
			</table>
		</div>
	</Card>
</div>
