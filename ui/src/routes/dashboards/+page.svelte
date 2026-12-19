<script lang="ts">
	import { onMount } from 'svelte';
	import { api } from '$lib/api';
	import Button from '$lib/components/ui/button.svelte';
	import Card from '$lib/components/ui/card.svelte';
	import Input from '$lib/components/ui/input.svelte';
	import Label from '$lib/components/ui/label.svelte';
	import { toast } from '$lib/stores';

	let data = $state<any>(null);
	let error = $state('');
	let name = $state('');
	let gadgets = $state('open-issues,builds');

	async function load() {
		try {
			data = await api.get<any>('/api/dashboards');
		} catch (e) {
			error = String(e).replace(/^Error:\s*/, '');
		}
	}
	onMount(load);

	async function create(e: Event) {
		e.preventDefault();
		await api.post('/api/dashboards', { name, gadgets });
		name = '';
		toast('Dashboard created');
		load();
	}

	function gadgetValue(g: string): string {
		if (!data) return '—';
		const c = data.counts;
		switch (g.trim()) {
			case 'projects': return String(c.projects);
			case 'open-issues': return String(c.open_issues);
			case 'open-pulls': return String(c.open_pulls);
			case 'builds': return `${c.builds_success}/${c.builds_total}`;
			default: return '—';
		}
	}
</script>

<div class="space-y-6">
	<h1 class="text-2xl font-semibold tracking-tight">Dashboards</h1>
	{#if error}<p class="text-sm text-destructive">{error}</p>{/if}
	{#if data}
		<div class="grid gap-4 sm:grid-cols-2 lg:grid-cols-4">
			{#each [['Projects', data.counts.projects], ['Open issues', data.counts.open_issues], ['Open pull requests', data.counts.open_pulls], ['Builds successful', `${data.counts.builds_success}/${data.counts.builds_total}`]] as [label, value] (label)}
				<Card class="py-5"><div class="px-6"><p class="text-sm text-muted-foreground">{label}</p><p class="mt-1 text-3xl font-semibold">{value}</p></div></Card>
			{/each}
		</div>
		{#each data.custom as d (d.id)}
			<Card class="py-5">
				<div class="px-6">
					<h2 class="text-base font-semibold">{d.name}</h2>
					<div class="mt-3 flex flex-wrap gap-3">
						{#each d.gadgets.split(',') as g (g)}
							<div class="rounded-lg border bg-muted/40 px-4 py-3">
								<p class="text-xs text-muted-foreground">{g.trim()}</p>
								<p class="text-xl font-semibold">{gadgetValue(g)}</p>
							</div>
						{/each}
					</div>
				</div>
			</Card>
		{/each}
	{/if}
	<Card class="py-5">
		<form class="space-y-4 px-6" onsubmit={create}>
			<h2 class="text-base font-semibold">New custom dashboard</h2>
			<div class="grid gap-4 sm:grid-cols-2">
				<div class="space-y-1.5">
					<Label for="dn">Name</Label>
					<Input id="dn" bind:value={name} required />
				</div>
				<div class="space-y-1.5">
					<Label for="dg">Gadgets</Label>
					<Input id="dg" bind:value={gadgets} />
					<p class="text-xs text-muted-foreground">Comma list: projects, open-issues, open-pulls, builds</p>
				</div>
			</div>
			<Button type="submit">Create dashboard</Button>
		</form>
	</Card>
</div>
