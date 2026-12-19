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
	let comments = $state<any[]>([]);
	let error = $state('');
	let path = $state('');
	let line = $state('1');
	let body = $state('');

	async function load() {
		try {
			const r = await api.get<any>(`/api/projects/${encodeURIComponent(name)}/code-comments`);
			comments = r.comments ?? [];
		} catch (e) {
			error = String(e).replace(/^Error:\s*/, '');
		}
	}
	onMount(load);

	async function create(e: Event) {
		e.preventDefault();
		await api.post(`/api/projects/${encodeURIComponent(name)}/code-comments`, {
			path,
			line_start: Number(line) || 1,
			body
		});
		path = '';
		body = '';
		toast('Comment posted');
		load();
	}

	async function resolve(id: number) {
		await api.post(`/api/projects/${encodeURIComponent(name)}/code-comments/${id}/resolve`);
		load();
	}
</script>

<div class="space-y-6">
	<h1 class="text-2xl font-semibold tracking-tight">Code comments</h1>
	{#if error}<p class="text-sm text-destructive">{error}</p>{/if}
	{#if comments.length === 0}
		<Card class="py-10"><p class="text-center text-sm text-muted-foreground">No code comments yet.</p></Card>
	{:else}
		<ul class="space-y-3">
			{#each comments as c (c.id)}
				<li>
					<Card class="py-4">
						<div class="px-5">
							<div class="flex items-center gap-2 text-sm">
								<a class="font-mono font-medium hover:underline" href={`/projects/${name}/files/${c.path}`}>{c.path}:{c.line}</a>
								{#if c.resolved}<Badge variant="secondary">resolved</Badge>{/if}
								{#if c.note}<span class="text-xs text-muted-foreground">{c.note}</span>{/if}
								{#if !c.resolved}
									<Button variant="ghost" size="sm" class="ml-auto" onclick={() => resolve(c.id)}>Resolve</Button>
								{/if}
							</div>
							<p class="mt-2 text-sm whitespace-pre-wrap">{c.body}</p>
						</div>
					</Card>
				</li>
			{/each}
		</ul>
	{/if}
	<Card class="py-5">
		<form class="space-y-4 px-6" onsubmit={create}>
			<h2 class="text-base font-semibold">New comment</h2>
			<div class="grid gap-4 sm:grid-cols-[1fr_140px]">
				<div class="space-y-1.5">
					<Label for="p">Path</Label>
					<Input id="p" bind:value={path} required placeholder="src/main.rs" />
				</div>
				<div class="space-y-1.5">
					<Label for="l">Line</Label>
					<Input id="l" type="number" min="1" bind:value={line} required />
				</div>
			</div>
			<div class="space-y-1.5">
				<Label for="b">Comment</Label>
				<Textarea id="b" bind:value={body} rows={3} required />
			</div>
			<Button type="submit">Post comment</Button>
		</form>
	</Card>
</div>
