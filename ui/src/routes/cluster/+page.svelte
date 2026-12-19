<script lang="ts">
	import { onMount } from 'svelte';
	import { api } from '$lib/api';
	import Card from '$lib/components/ui/card.svelte';
	import Badge from '$lib/components/ui/badge.svelte';

	let nodes = $state<any[]>([]);
	let error = $state('');

	onMount(async () => {
		try {
			const r = await api.get<any>('/api/cluster');
			nodes = r.nodes ?? [];
		} catch (e) {
			error = String(e).replace(/^Error:\s*/, '');
		}
	});
</script>

<div class="space-y-6">
	<div>
		<h1 class="text-2xl font-semibold tracking-tight">Cluster</h1>
		<p class="text-sm text-muted-foreground">Node registry (leader = first registered). Heartbeat via <code class="rounded bg-muted px-1">POST /cluster/heartbeat</code>.</p>
	</div>
	{#if error}<p class="text-sm text-destructive">{error}</p>{/if}
	<Card class="py-2">
		<div class="overflow-x-auto px-2">
			<table class="w-full text-sm">
				<thead>
					<tr class="border-b text-left text-xs text-muted-foreground">
						<th class="px-3 py-2 font-medium">Node</th>
						<th class="px-3 py-2 font-medium">Last seen</th>
						<th class="px-3 py-2 font-medium">Role</th>
					</tr>
				</thead>
				<tbody>
					{#each nodes as n, i (n.name)}
						<tr class="border-b last:border-0 hover:bg-muted/40">
							<td class="px-3 py-2.5 font-medium">{n.name}</td>
							<td class="px-3 py-2.5 text-muted-foreground">{n.last_seen_at}</td>
							<td class="px-3 py-2.5">{#if i === 0}<Badge>leader</Badge>{/if}</td>
						</tr>
					{:else}
						<tr><td colspan="3" class="px-3 py-8 text-center text-muted-foreground">No nodes registered.</td></tr>
					{/each}
				</tbody>
			</table>
		</div>
	</Card>
</div>
