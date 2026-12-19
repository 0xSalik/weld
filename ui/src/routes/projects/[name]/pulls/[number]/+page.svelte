<script lang="ts">
	import { onMount } from 'svelte';
	import { page } from '$app/state';
	import { api } from '$lib/api';
	import Button from '$lib/components/ui/button.svelte';
	import Card from '$lib/components/ui/card.svelte';
	import Input from '$lib/components/ui/input.svelte';
	import Textarea from '$lib/components/ui/textarea.svelte';
	import Badge from '$lib/components/ui/badge.svelte';
	import { toast } from '$lib/stores';

	const name = $derived(page.params.name ?? '');
	const number = $derived(page.params.number ?? '');
	let data = $state<any>(null);
	let error = $state('');
	let comment = $state('');
	let reviewState = $state('approved');
	let reviewBody = $state('');
	let emoji = $state('👍');

	async function load() {
		try {
			data = await api.get<any>(`/api/pulls/${encodeURIComponent(name)}/${number}`);
		} catch (e) {
			error = String(e).replace(/^Error:\s*/, '');
		}
	}
	onMount(load);

	async function postComment(e: Event) {
		e.preventDefault();
		await api.post(`/api/pulls/${encodeURIComponent(name)}/${number}/comments`, { body: comment });
		comment = '';
		load();
	}
	async function postReview(e: Event) {
		e.preventDefault();
		await api.post(`/api/pulls/${encodeURIComponent(name)}/${number}/reviews`, { state: reviewState, body: reviewBody });
		reviewBody = '';
		toast('Review submitted');
		load();
	}
	async function merge() {
		try {
			await api.post(`/api/pulls/${encodeURIComponent(name)}/${number}/merge`);
			toast('Pull request merged');
		} catch (e) {
			error = String(e).replace(/^Error:\s*/, '');
		}
		load();
	}
	async function setState(target: string) {
		const res = await fetch(`/api/pulls/${encodeURIComponent(name)}/${number}/state`, {
			method: 'POST',
			credentials: 'same-origin',
			headers: { 'x-target-state': target }
		});
		if (!res.ok) throw new Error('state change failed');
		toast(target === 'open' ? 'Pull request reopened' : 'Pull request discarded');
		load();
	}
	async function react() {
		await api.post(`/api/pulls/${encodeURIComponent(name)}/${number}/reaction`, { emoji });
		load();
	}
	async function watch() {
		const r = await api.post<{ watching: boolean }>(`/api/pulls/${encodeURIComponent(name)}/${number}/watch`);
		toast(r.watching ? 'Watching' : 'Unwatched');
		load();
	}
</script>

{#if error}<p class="mb-4 text-sm text-destructive">{error}</p>{/if}

{#if data}
	<div class="space-y-6">
		<div class="flex flex-wrap items-start justify-between gap-3">
			<div>
				<h1 class="text-2xl font-semibold tracking-tight">#{data.pull.number} {data.pull.title}</h1>
				<p class="mt-1 text-sm text-muted-foreground">
					{data.pull.source_branch} → {data.pull.target_branch} · by {data.pull.author} ·
					<Badge variant="secondary">{data.pull.state}</Badge>
					{#if data.required_approvals > 0}
						<span class="ml-2">approvals {data.approvals}/{data.required_approvals}</span>
					{/if}
				</p>
			</div>
			<div class="flex gap-2">
				<Button variant="outline" onclick={watch}>{data.watching ? 'Unwatch' : 'Watch'}</Button>
				<Button onclick={merge} disabled={data.pull.state !== 'open'}>Merge</Button>
				{#if data.pull.state === 'open'}
					<Button variant="outline" onclick={() => setState('discarded')}>Discard</Button>
				{:else}
					<Button variant="outline" onclick={() => setState('open')}>Reopen</Button>
				{/if}
			</div>
		</div>

		{#if data.pull.body}
			<Card class="py-5"><div class="px-6 text-sm whitespace-pre-wrap">{data.pull.body}</div></Card>
		{/if}

		<Card class="py-5">
			<div class="px-6">
				<h2 class="text-base font-semibold">Commits ahead ({data.commits_ahead.length})</h2>
				<pre class="mt-3 max-h-64 overflow-auto rounded-lg bg-muted/60 p-4 font-mono text-[13px]">{data.commits_ahead.join('\n') || 'None'}</pre>
			</div>
		</Card>

		<div class="flex flex-wrap items-center gap-2">
			{#each data.reactions as r (r.emoji)}
				<Badge variant="outline">{r.emoji} {r.count}</Badge>
			{/each}
			<select bind:value={emoji} class="h-8 rounded-md border bg-background px-2 text-sm" aria-label="Reaction emoji">
				<option>👍</option><option>❤️</option><option>🎉</option><option>👀</option>
			</select>
			<Button variant="ghost" size="sm" onclick={react}>React</Button>
		</div>

		<Card class="py-5">
			<div class="px-6">
				<h2 class="text-base font-semibold">Activity</h2>
				{#if data.comments.length === 0}
					<p class="py-4 text-sm text-muted-foreground">No comments yet.</p>
				{:else}
					<ul class="divide-y">
						{#each data.comments as c, i (i)}<li class="py-3 text-sm whitespace-pre-wrap">{c}</li>{/each}
					</ul>
				{/if}
				<form class="mt-4 space-y-3" onsubmit={postComment}>
					<Textarea bind:value={comment} rows={3} required placeholder="Write a comment…" />
					<Button type="submit">Comment</Button>
				</form>
			</div>
		</Card>

		<Card class="py-5">
			<form class="space-y-3 px-6" onsubmit={postReview}>
				<h2 class="text-base font-semibold">Review</h2>
				<div class="flex flex-wrap gap-2">
					<select bind:value={reviewState} class="h-9 rounded-md border bg-background px-3 text-sm">
						<option>approved</option>
						<option>changes_requested</option>
						<option>commented</option>
					</select>
					<Input bind:value={reviewBody} placeholder="Review comment" class="max-w-sm flex-1" />
					<Button type="submit" variant="secondary">Submit review</Button>
				</div>
			</form>
		</Card>
	</div>
{/if}
