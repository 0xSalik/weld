<script lang="ts">
	import { onMount } from 'svelte';
	import { api } from '$lib/api';
	import Card from '$lib/components/ui/card.svelte';
	import Badge from '$lib/components/ui/badge.svelte';

	let workspaces = $state<any[]>([]);
	let error = $state('');

	onMount(async () => {
		try {
			const r = await api.get<any>('/api/workspaces');
			workspaces = r.workspaces ?? [];
		} catch (e) {
			error = String(e).replace(/^Error:\s*/, '');
		}
	});
</script>

<div class="space-y-6">
	<h1 class="text-2xl font-semibold tracking-tight">Workspaces</h1>
	{#if error}<p class="text-sm text-destructive">{error}</p>{/if}
	<Card class="py-2">
		<div class="overflow-x-auto px-2">
			<table class="w-full text-sm">
				<thead>
					<tr class="border-b text-left text-xs text-muted-foreground">
						<th class="px-3 py-2 font-medium">Workspace</th>
						<th class="px-3 py-2 font-medium">Status</th>
					</tr>
				</thead>
				<tbody>
					{#each workspaces as w (w.id)}
						<tr class="border-b last:border-0 hover:bg-muted/40">
							<td class="px-3 py-2.5 font-medium">#{w.id} {w.name} <span class="text-muted-foreground">({w.branch})</span></td>
							<td class="px-3 py-2.5"><Badge variant="secondary">{w.status}</Badge></td>
						</tr>
					{:else}
						<tr><td colspan="2" class="px-3 py-8 text-center text-muted-foreground">No workspaces yet.</td></tr>
					{/each}
				</tbody>
			</table>
		</div>
	</Card>
</div>
