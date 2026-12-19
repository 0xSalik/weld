<script lang="ts">
	import { onMount } from 'svelte';
	import { page } from '$app/state';
	import { api } from '$lib/api';
	import Badge from '$lib/components/ui/badge.svelte';
	import { toast } from '$lib/stores';

	const name = $derived(page.params.name ?? '');
	const STATES = ['Open', 'Committed', 'Test Ready', 'Released', 'Closed'];
	let issues = $state<any[]>([]);
	let error = $state('');

	async function load() {
		try {
			const r = await api.get<any>(`/api/issues?name=${encodeURIComponent(name)}`);
			issues = r.issues ?? [];
		} catch (e) {
			error = String(e).replace(/^Error:\s*/, '');
		}
	}
	onMount(load);

	async function move(issue: any, state: string) {
		await api.post(`/api/issues/${encodeURIComponent(name)}/${issue.number}/update`, {
			state,
			labels: issue.labels,
			assignee: issue.assignee ?? '',
			iteration_id: issue.iteration_id ?? null
		});
		toast(`#${issue.number} → ${state}`);
		load();
	}
</script>

<div class="space-y-4">
	<h1 class="text-2xl font-semibold tracking-tight">Boards</h1>
	{#if error}<p class="text-sm text-destructive">{error}</p>{/if}
	<div class="flex items-start gap-4 overflow-x-auto pb-4">
		{#each STATES as st (st)}
			{@const col = issues.filter((i) => i.state === st)}
			<section class="min-w-64 flex-1 rounded-xl border bg-muted/40 p-3">
				<h2 class="mb-3 flex items-center gap-2 px-1 text-sm font-semibold">
					{st} <Badge variant="secondary">{col.length}</Badge>
				</h2>
				<div class="space-y-2.5">
					{#each col as i (i.id)}
						<article class="rounded-lg border bg-card p-3 shadow-sm">
							<a class="text-sm font-medium hover:underline" href={`/projects/${name}/issues/${i.number}`}>
								#{i.number} {i.title}
							</a>
							{#if i.labels}<p class="mt-1 text-xs text-muted-foreground">{i.labels}</p>{/if}
							<select
								class="mt-2.5 h-8 w-full rounded-md border bg-background px-2 text-xs"
								aria-label="Move issue"
								onchange={(e) => move(i, (e.target as HTMLSelectElement).value)}
							>
								{#each STATES as s (s)}
									<option selected={s === st}>{s}</option>
								{/each}
							</select>
						</article>
					{:else}
						<p class="px-1 py-3 text-xs text-muted-foreground">No issues</p>
					{/each}
				</div>
			</section>
		{/each}
	</div>
</div>
