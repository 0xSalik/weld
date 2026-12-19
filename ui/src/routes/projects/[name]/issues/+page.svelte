<script lang="ts">
	import { onMount } from 'svelte';
	import { page } from '$app/state';
	import { api } from '$lib/api';
	import Button from '$lib/components/ui/button.svelte';
	import Card from '$lib/components/ui/card.svelte';
	import Input from '$lib/components/ui/input.svelte';
	import Label from '$lib/components/ui/label.svelte';
	import Textarea from '$lib/components/ui/textarea.svelte';
	import Badge from '$lib/components/ui/badge.svelte';
	import { toast } from '$lib/stores';

	const name = $derived(page.params.name ?? '');
	let issues = $state<any[]>([]);
	let q = $state(page.url.searchParams.get('q') ?? '');
	let live = $state('');
	let error = $state('');
	let title = $state('');
	let body = $state('');
	let labels = $state('');

	async function load() {
		try {
			const r = await api.get<any>(`/api/issues?name=${encodeURIComponent(name)}${q ? `&q=${encodeURIComponent(q)}` : ''}`);
			issues = r.issues ?? [];
		} catch (e) {
			error = String(e).replace(/^Error:\s*/, '');
		}
	}
	onMount(load);

	async function create(e: Event) {
		e.preventDefault();
		try {
			await api.post('/api/issues', { project: name, title, body, labels });
			title = '';
			body = '';
			labels = '';
			toast('Issue created');
			load();
		} catch (err) {
			error = String(err).replace(/^Error:\s*/, '');
		}
	}

	const visible = $derived(issues.filter((i) => i.title.toLowerCase().includes(live.toLowerCase())));
</script>

<div class="space-y-6">
	<div class="flex flex-wrap items-end justify-between gap-3">
		<div>
			<h1 class="text-2xl font-semibold tracking-tight">Issues</h1>
			<p class="text-sm text-muted-foreground">Search with the query language, e.g. <code class="rounded bg-muted px-1">"State" is "Open"</code></p>
		</div>
		<Button variant="outline" href={`/projects/${name}/boards`}>Boards</Button>
	</div>

	<form
		class="flex gap-2"
		onsubmit={(e) => {
			e.preventDefault();
			load();
		}}
	>
		<Input bind:value={q} placeholder='Query e.g. "State" is "Open"' class="max-w-md" />
		<Button type="submit" variant="secondary">Search</Button>
	</form>

	<Card class="py-5">
		<form class="grid gap-4 px-6 sm:grid-cols-2" onsubmit={create}>
			<div class="space-y-1.5 sm:col-span-2">
				<Label for="t">Title</Label>
				<Input id="t" bind:value={title} required />
			</div>
			<div class="space-y-1.5 sm:col-span-2">
				<Label for="b">Body</Label>
				<Textarea id="b" bind:value={body} rows={3} />
			</div>
			<div class="space-y-1.5">
				<Label for="l">Labels</Label>
				<Input id="l" bind:value={labels} placeholder="bug, priority:high" />
			</div>
			<div class="flex items-end">
				<Button type="submit">New issue</Button>
			</div>
		</form>
	</Card>

	<Input bind:value={live} placeholder="Filter loaded issues…" />
	{#if error}<p class="text-sm text-destructive">{error}</p>{/if}

	<Card class="py-2">
		<div class="overflow-x-auto px-2">
			<table class="w-full text-sm">
				<thead>
					<tr class="border-b text-left text-xs text-muted-foreground">
						<th class="px-3 py-2 font-medium">#</th>
						<th class="px-3 py-2 font-medium">Title</th>
						<th class="px-3 py-2 font-medium">Labels</th>
						<th class="px-3 py-2 font-medium">State</th>
					</tr>
				</thead>
				<tbody>
					{#each visible as i (i.id)}
						<tr class="border-b last:border-0 hover:bg-muted/40">
							<td class="px-3 py-2.5">
								<a class="font-medium hover:underline" href={`/projects/${name}/issues/${i.number}`}>#{i.number}</a>
							</td>
							<td class="px-3 py-2.5">{i.title}</td>
							<td class="px-3 py-2.5 text-muted-foreground">{i.labels}</td>
							<td class="px-3 py-2.5"><Badge variant="secondary">{i.state}</Badge></td>
						</tr>
					{/each}
					{#if visible.length === 0}
						<tr><td colspan="4" class="px-3 py-8 text-center text-muted-foreground">No issues found.</td></tr>
					{/if}
				</tbody>
			</table>
		</div>
	</Card>
</div>
