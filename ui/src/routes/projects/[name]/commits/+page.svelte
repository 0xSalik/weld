<script lang="ts">
	import { onMount } from 'svelte';
	import { page } from '$app/state';
	import { api, formPost } from '$lib/api';
	import Button from '$lib/components/ui/button.svelte';
	import Card from '$lib/components/ui/card.svelte';
	import Input from '$lib/components/ui/input.svelte';
	import Badge from '$lib/components/ui/badge.svelte';
	import { toast } from '$lib/stores';

	const name = $derived(page.params.name ?? '');
	let commits = $state<any[]>([]);
	let branches = $state<string[]>([]);
	let tags = $state<string[]>([]);
	let error = $state('');
	let newBranch = $state('');

	async function load() {
		try {
			const [c, d] = await Promise.all([
				api.get<any>(`/api/projects/${encodeURIComponent(name)}/commits`),
				api.get<any>(`/api/projects/${encodeURIComponent(name)}`)
			]);
			commits = c.commits ?? [];
			branches = d.branches ?? [];
			tags = d.tags ?? [];
		} catch (e) {
			error = String(e).replace(/^Error:\s*/, '');
		}
	}
	onMount(load);

	async function createBranch(e: Event) {
		e.preventDefault();
		await formPost(`/projects/${encodeURIComponent(name)}/~branches/create`, { branch: newBranch });
		newBranch = '';
		toast('Branch created');
		load();
	}
	async function deleteBranch(b: string) {
		await formPost(`/projects/${encodeURIComponent(name)}/~branches/delete`, { branch: b });
		toast(`Branch ${b} deleted`);
		load();
	}
</script>

<div class="space-y-6">
	<div class="grid gap-6 lg:grid-cols-[1fr_300px]">
		<Card class="py-4">
			<div class="px-5">
				<h2 class="mb-3 text-base font-semibold">Commits</h2>
				{#if error}<p class="py-4 text-sm text-destructive">{error}</p>{/if}
				{#if commits.length === 0}
					<p class="py-6 text-center text-sm text-muted-foreground">No commits yet.</p>
				{:else}
					<ul class="divide-y">
						{#each commits as c (c.oid)}
							<li class="py-2.5 font-mono text-[13px]">
								<a class="hover:underline" href={`/projects/${name}/commits/${c.oid}`}>{c.line}</a>
							</li>
						{/each}
					</ul>
				{/if}
			</div>
		</Card>
		<div class="space-y-6">
			<Card class="py-4">
				<div class="px-5">
					<h2 class="mb-3 text-base font-semibold">Branches</h2>
					<ul class="space-y-1.5 text-sm">
						{#each branches as b (b)}
							<li class="flex items-center gap-2">
								<span class="truncate">{b}</span>
								<Button variant="ghost" size="sm" class="ml-auto text-destructive" onclick={() => deleteBranch(b)}>Delete</Button>
							</li>
						{/each}
					</ul>
					<form class="mt-4 flex gap-2" onsubmit={createBranch}>
						<Input bind:value={newBranch} placeholder="new-branch" required />
						<Button type="submit" size="sm">Create</Button>
					</form>
				</div>
			</Card>
			<Card class="py-4">
				<div class="px-5">
					<h2 class="mb-3 text-base font-semibold">Tags</h2>
					{#if tags.length === 0}
						<p class="text-sm text-muted-foreground">None.</p>
					{:else}
						<div class="flex flex-wrap gap-1.5">
							{#each tags as t (t)}<Badge variant="secondary">{t}</Badge>{/each}
						</div>
					{/if}
				</div>
			</Card>
		</div>
	</div>
</div>
