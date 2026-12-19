<script lang="ts">
	import { onMount } from 'svelte';
	import { api } from '$lib/api';
	import Card from '$lib/components/ui/card.svelte';

	let entries = $state<any[]>([]);
	let error = $state('');

	onMount(async () => {
		try {
			const r = await api.get<any>('/api/audit');
			entries = r.entries ?? [];
		} catch (e) {
			error = String(e).replace(/^Error:\s*/, '');
		}
	});
</script>

<div class="space-y-6">
	<h1 class="text-2xl font-semibold tracking-tight">Audit log</h1>
	{#if error}<p class="text-sm text-destructive">{error}</p>{/if}
	<Card class="py-2">
		<div class="overflow-x-auto px-2">
			<table class="w-full text-sm">
				<thead>
					<tr class="border-b text-left text-xs text-muted-foreground">
						<th class="px-3 py-2 font-medium">When</th>
						<th class="px-3 py-2 font-medium">User</th>
						<th class="px-3 py-2 font-medium">Action</th>
						<th class="px-3 py-2 font-medium">Target</th>
					</tr>
				</thead>
				<tbody>
					{#each entries as e (e.id)}
						<tr class="border-b last:border-0 hover:bg-muted/40">
							<td class="px-3 py-2.5 whitespace-nowrap text-muted-foreground">{e.created_at}</td>
							<td class="px-3 py-2.5">{e.user_id ?? '—'}</td>
							<td class="px-3 py-2.5 font-mono text-[13px]">{e.action}</td>
							<td class="px-3 py-2.5">{e.target}</td>
						</tr>
					{:else}
						<tr><td colspan="4" class="px-3 py-8 text-center text-muted-foreground">No audit entries yet.</td></tr>
					{/each}
				</tbody>
			</table>
		</div>
	</Card>
</div>
