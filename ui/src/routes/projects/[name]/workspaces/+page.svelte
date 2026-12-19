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
	let workspaces = $state<any[]>([]);
	let branches = $state<string[]>([]);
	let error = $state('');
	let wsName = $state('');
	let branch = $state('main');
	let image = $state('ubuntu');
	let command = $state('');

	async function load() {
		try {
			const [w, d] = await Promise.all([
				api.get<any>(`/api/projects/${encodeURIComponent(name)}/workspaces`),
				api.get<any>(`/api/projects/${encodeURIComponent(name)}`)
			]);
			workspaces = w.workspaces ?? [];
			branches = d.branches ?? [];
		} catch (e) {
			error = String(e).replace(/^Error:\s*/, '');
		}
	}
	onMount(load);

	async function create(e: Event) {
		e.preventDefault();
		await api.post(`/api/projects/${encodeURIComponent(name)}/workspaces`, { name: wsName, branch, image, command });
		wsName = '';
		command = '';
		toast('Workspace created');
		load();
	}

	async function act(id: number, action: string) {
		await api.post(`/api/workspaces/${encodeURIComponent(name)}/${id}/${action}`);
		load();
	}
</script>

<div class="space-y-6">
	<h1 class="text-2xl font-semibold tracking-tight">Workspaces</h1>
	{#if error}<p class="text-sm text-destructive">{error}</p>{/if}
	<Card class="py-2">
		<div class="overflow-x-auto px-2">
			<table class="w-full text-sm">
				<thead>
					<tr class="border-b text-left text-xs text-muted-foreground">
						<th class="px-3 py-2 font-medium">Name</th>
						<th class="px-3 py-2 font-medium">Branch</th>
						<th class="px-3 py-2 font-medium">Status</th>
						<th class="px-3 py-2 text-right font-medium">Actions</th>
					</tr>
				</thead>
				<tbody>
					{#each workspaces as w (w.id)}
						<tr class="border-b last:border-0 hover:bg-muted/40">
							<td class="px-3 py-2.5 font-medium">{w.name}</td>
							<td class="px-3 py-2.5 text-muted-foreground">{w.branch}</td>
							<td class="px-3 py-2.5"><Badge variant="secondary">{w.status}</Badge></td>
							<td class="px-3 py-2.5">
								<div class="flex justify-end gap-1.5">
									<Button variant="ghost" size="sm" href={`/projects/${name}/workspaces/${w.id}/terminal`}>Terminal</Button>
									<Button variant="ghost" size="sm" onclick={() => act(w.id, 'start')}>Start</Button>
									<Button variant="ghost" size="sm" onclick={() => act(w.id, 'stop')}>Stop</Button>
									<Button variant="ghost" size="sm" class="text-destructive" onclick={() => act(w.id, 'delete')}>Delete</Button>
								</div>
							</td>
						</tr>
					{:else}
						<tr><td colspan="4" class="px-3 py-8 text-center text-muted-foreground">No workspaces yet.</td></tr>
					{/each}
				</tbody>
			</table>
		</div>
	</Card>
	<Card class="py-5">
		<form class="grid gap-4 px-6 sm:grid-cols-3" onsubmit={create}>
			<div class="space-y-1.5">
				<Label for="n">Name</Label>
				<Input id="n" bind:value={wsName} required />
			</div>
			<div class="space-y-1.5">
				<Label for="b">Branch</Label>
				<select id="b" bind:value={branch} class="h-9 w-full rounded-md border bg-background px-3 text-sm">
					{#each branches as b (b)}<option>{b}</option>{/each}
				</select>
			</div>
			<div class="space-y-1.5">
				<Label for="i">Image</Label>
				<Input id="i" bind:value={image} />
			</div>
			<div class="space-y-1.5 sm:col-span-3">
				<Label for="c">Setup commands</Label>
				<Textarea id="c" bind:value={command} rows={2} />
			</div>
			<div><Button type="submit">Create workspace</Button></div>
		</form>
	</Card>
</div>
