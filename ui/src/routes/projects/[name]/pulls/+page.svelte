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
	let pulls = $state<any[]>([]);
	let branches = $state<string[]>([]);
	let error = $state('');
	let title = $state('');
	let body = $state('');
	let source = $state('');
	let target = $state('main');
	let strategy = $state('CREATE_MERGE_COMMIT_IF_NECESSARY');

	async function load() {
		try {
			const [pr, d] = await Promise.all([
				api.get<any>(`/api/pulls?name=${encodeURIComponent(name)}`),
				api.get<any>(`/api/projects/${encodeURIComponent(name)}`)
			]);
			pulls = pr.pulls ?? [];
			branches = d.branches ?? [];
			if (!source && branches.length) source = branches[0];
		} catch (e) {
			error = String(e).replace(/^Error:\s*/, '');
		}
	}
	onMount(load);

	async function create(e: Event) {
		e.preventDefault();
		try {
			await api.post(`/api/pulls`, { project: name, title, body, source_branch: source, target_branch: target, merge_strategy: strategy });
			title = '';
			body = '';
			toast('Pull request created');
			load();
		} catch (err) {
			error = String(err).replace(/^Error:\s*/, '');
		}
	}
</script>

<div class="space-y-6">
	<h1 class="text-2xl font-semibold tracking-tight">Pull requests</h1>
	{#if error}<p class="text-sm text-destructive">{error}</p>{/if}

	<Card class="py-5">
		<form class="grid gap-4 px-6 sm:grid-cols-2" onsubmit={create}>
			<div class="space-y-1.5 sm:col-span-2">
				<Label for="t">Title</Label>
				<Input id="t" bind:value={title} required />
			</div>
			<div class="space-y-1.5 sm:col-span-2">
				<Label for="b">Description</Label>
				<Textarea id="b" bind:value={body} rows={3} />
			</div>
			<div class="space-y-1.5">
				<Label for="src">Source branch</Label>
				<select id="src" bind:value={source} class="h-9 w-full rounded-md border bg-background px-3 text-sm">
					{#each branches as b (b)}<option>{b}</option>{/each}
				</select>
			</div>
			<div class="space-y-1.5">
				<Label for="tgt">Target branch</Label>
				<select id="tgt" bind:value={target} class="h-9 w-full rounded-md border bg-background px-3 text-sm">
					{#each branches as b (b)}<option>{b}</option>{/each}
				</select>
			</div>
			<div class="space-y-1.5">
				<Label for="ms">Merge strategy</Label>
				<select id="ms" bind:value={strategy} class="h-9 w-full rounded-md border bg-background px-3 text-sm">
					<option>CREATE_MERGE_COMMIT_IF_NECESSARY</option>
					<option>CREATE_MERGE_COMMIT</option>
					<option>SQUASH_SOURCE_BRANCH_COMMITS</option>
					<option>REBASE_SOURCE_BRANCH_COMMITS</option>
				</select>
			</div>
			<div class="flex items-end">
				<Button type="submit">Create pull request</Button>
			</div>
		</form>
	</Card>

	<Card class="py-2">
		<div class="overflow-x-auto px-2">
			<table class="w-full text-sm">
				<thead>
					<tr class="border-b text-left text-xs text-muted-foreground">
						<th class="px-3 py-2 font-medium">#</th>
						<th class="px-3 py-2 font-medium">Title</th>
						<th class="px-3 py-2 font-medium">Branches</th>
						<th class="px-3 py-2 font-medium">State</th>
					</tr>
				</thead>
				<tbody>
					{#each pulls as pr (pr.id)}
						<tr class="border-b last:border-0 hover:bg-muted/40">
							<td class="px-3 py-2.5">
								<a class="font-medium hover:underline" href={`/projects/${name}/pulls/${pr.number}`}>#{pr.number}</a>
							</td>
							<td class="px-3 py-2.5">{pr.title}</td>
							<td class="px-3 py-2.5 text-muted-foreground">{pr.source_branch} → {pr.target_branch}</td>
							<td class="px-3 py-2.5"><Badge variant="secondary">{pr.state}</Badge></td>
						</tr>
					{:else}
						<tr><td colspan="4" class="px-3 py-8 text-center text-muted-foreground">No pull requests.</td></tr>
					{/each}
				</tbody>
			</table>
		</div>
	</Card>
</div>
