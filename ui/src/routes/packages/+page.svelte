<script lang="ts">
	import { onMount } from 'svelte';
	import { api } from '$lib/api';
	import Card from '$lib/components/ui/card.svelte';
	import Badge from '$lib/components/ui/badge.svelte';

	let packages = $state<any[]>([]);
	let error = $state('');

	onMount(async () => {
		try {
			const r = await api.get<any>('/api/packages');
			packages = r.packages ?? [];
		} catch (e) {
			error = String(e).replace(/^Error:\s*/, '');
		}
	});
</script>

<div class="space-y-6">
	<h1 class="text-2xl font-semibold tracking-tight">Packages</h1>
	{#if error}<p class="text-sm text-destructive">{error}</p>{/if}
	<Card class="py-2">
		<div class="overflow-x-auto px-2">
			<table class="w-full text-sm">
				<thead>
					<tr class="border-b text-left text-xs text-muted-foreground">
						<th class="px-3 py-2 font-medium">Package</th>
						<th class="px-3 py-2 font-medium">Format</th>
						<th class="px-3 py-2 font-medium">File</th>
						<th class="px-3 py-2 text-right font-medium">Bytes</th>
					</tr>
				</thead>
				<tbody>
					{#each packages as p (p.filename + p.project)}
						<tr class="border-b last:border-0 hover:bg-muted/40">
							<td class="px-3 py-2.5 font-medium">{p.project}/{p.name} <span class="text-muted-foreground">{p.version}</span></td>
							<td class="px-3 py-2.5"><Badge variant="secondary">{p.format}</Badge></td>
							<td class="px-3 py-2.5"><a class="hover:underline" href={`/projects/${p.project}/~packages/${p.filename}`}>{p.filename}</a></td>
							<td class="px-3 py-2.5 text-right text-muted-foreground">{p.size}</td>
						</tr>
					{:else}
						<tr><td colspan="4" class="px-3 py-8 text-center text-muted-foreground">No packages yet.</td></tr>
					{/each}
				</tbody>
			</table>
		</div>
	</Card>
</div>
