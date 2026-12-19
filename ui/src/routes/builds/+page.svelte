<script lang="ts">
	import { onMount } from 'svelte';
	import { api } from '$lib/api';
	import Card from '$lib/components/ui/card.svelte';
	import Badge from '$lib/components/ui/badge.svelte';

	let builds = $state<any[]>([]);
	let projects = $state<any[]>([]);
	let error = $state('');

	onMount(async () => {
		try {
			const [b, pj] = await Promise.all([api.get<any>('/api/builds'), api.get<any>('/api/projects')]);
			builds = Array.isArray(b) ? b : (b.builds ?? []);
			projects = pj.projects ?? pj;
		} catch (e) {
			error = String(e).replace(/^Error:\s*/, '');
		}
	});

	function pathOf(pid: number) {
		return projects.find((p) => p.id === pid)?.path ?? '';
	}
</script>

<div class="space-y-6">
	<h1 class="text-2xl font-semibold tracking-tight">Builds</h1>
	{#if error}<p class="text-sm text-destructive">{error}</p>{/if}
	<Card class="py-2">
		<div class="overflow-x-auto px-2">
			<table class="w-full text-sm">
				<thead>
					<tr class="border-b text-left text-xs text-muted-foreground">
						<th class="px-3 py-2 font-medium">Build</th>
						<th class="px-3 py-2 font-medium">Project</th>
						<th class="px-3 py-2 font-medium">Status</th>
					</tr>
				</thead>
				<tbody>
					{#each builds as b (b.id)}
						<tr class="border-b last:border-0 hover:bg-muted/40">
							<td class="px-3 py-2.5">
								<a class="font-medium hover:underline" href={`/projects/${pathOf(b.project_id)}/builds/${b.id}`}>#{b.number} {b.job_name}</a>
							</td>
							<td class="px-3 py-2.5 text-muted-foreground">{pathOf(b.project_id)}</td>
							<td class="px-3 py-2.5"><Badge variant="secondary">{b.status}</Badge></td>
						</tr>
					{:else}
						<tr><td colspan="3" class="px-3 py-8 text-center text-muted-foreground">No builds yet.</td></tr>
					{/each}
				</tbody>
			</table>
		</div>
	</Card>
</div>
