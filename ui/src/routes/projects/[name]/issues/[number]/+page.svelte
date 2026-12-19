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
	const number = $derived(page.params.number ?? '');
	let data = $state<any>(null);
	let error = $state('');
	let comment = $state('');
	let state = $state('');
	let labels = $state('');
	let assignee = $state('');
	let iterationId = $state('');
	let minutes = $state('');
	let note = $state('');
	let emoji = $state('👍');

	async function load() {
		try {
			data = await api.get<any>(`/api/issues/${encodeURIComponent(name)}/${number}`);
			state = data.issue.state;
			labels = data.issue.labels;
			iterationId = data.issue.iteration_id ? String(data.issue.iteration_id) : '';
		} catch (e) {
			error = String(e).replace(/^Error:\s*/, '');
		}
	}
	onMount(load);

	async function postComment(e: Event) {
		e.preventDefault();
		await api.post(`/api/issues/${encodeURIComponent(name)}/${number}/comments`, { body: comment });
		comment = '';
		load();
	}
	async function update(e: Event) {
		e.preventDefault();
		await api.post(`/api/issues/${encodeURIComponent(name)}/${number}/update`, {
			state,
			labels,
			assignee,
			iteration_id: iterationId ? Number(iterationId) : null
		});
		toast('Issue updated');
		load();
	}
	async function logWork(e: Event) {
		e.preventDefault();
		await api.post(`/api/issues/${encodeURIComponent(name)}/${number}/work`, {
			minutes: Number(minutes) || 0,
			note
		});
		minutes = '';
		note = '';
		toast('Time logged');
		load();
	}
	async function react() {
		await api.post(`/api/issues/${encodeURIComponent(name)}/${number}/reaction`, { emoji });
		load();
	}
	async function watch() {
		const r = await api.post<{ watching: boolean }>(`/api/issues/${encodeURIComponent(name)}/${number}/watch`);
		toast(r.watching ? 'Watching this issue' : 'Stopped watching');
		load();
	}
</script>

{#if error}<p class="text-sm text-destructive">{error}</p>{/if}

{#if data}
	<div class="space-y-6">
		<div class="flex flex-wrap items-start justify-between gap-3">
			<div>
				<h1 class="text-2xl font-semibold tracking-tight">#{data.issue.number} {data.issue.title}</h1>
				<p class="mt-1 text-sm text-muted-foreground">
					<Badge variant="secondary">{data.issue.state}</Badge>
					<span class="ml-2">by {data.issue.author}{data.issue.assignee ? ` · assigned to ${data.issue.assignee}` : ''} · logged {data.work_total_minutes} min</span>
				</p>
			</div>
			<Button variant="outline" onclick={watch}>{data.watching ? 'Unwatch' : 'Watch'}</Button>
		</div>

		<Card class="py-5">
			<div class="px-6 whitespace-pre-wrap text-sm">{data.issue.body}</div>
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
				<h2 class="text-base font-semibold">Comments</h2>
				{#if data.comments.length === 0}
					<p class="py-4 text-sm text-muted-foreground">No comments yet.</p>
				{:else}
					<ul class="divide-y">
						{#each data.comments as c, i (i)}
							<li class="py-3 text-sm whitespace-pre-wrap">{c}</li>
						{/each}
					</ul>
				{/if}
				<form class="mt-4 space-y-3" onsubmit={postComment}>
					<Textarea bind:value={comment} rows={3} required placeholder="Write a comment…" />
					<Button type="submit">Comment</Button>
				</form>
			</div>
		</Card>

		<div class="grid gap-6 lg:grid-cols-2">
			<Card class="py-5">
				<form class="space-y-4 px-6" onsubmit={update}>
					<h2 class="text-base font-semibold">Update</h2>
					<div class="space-y-1.5">
						<Label for="st">State</Label>
						<select id="st" bind:value={state} class="h-9 w-full rounded-md border bg-background px-3 text-sm">
							{#each ['Open', 'Committed', 'Test Ready', 'Released', 'Closed'] as s (s)}<option>{s}</option>{/each}
						</select>
					</div>
					<div class="space-y-1.5">
						<Label for="lb">Labels</Label>
						<Input id="lb" bind:value={labels} />
					</div>
					<div class="space-y-1.5">
						<Label for="as">Assignee (username)</Label>
						<Input id="as" bind:value={assignee} />
					</div>
					<div class="space-y-1.5">
						<Label for="it">Iteration</Label>
						<select id="it" bind:value={iterationId} class="h-9 w-full rounded-md border bg-background px-3 text-sm">
							<option value="">None</option>
							{#each data.iterations as it (it.id)}<option value={String(it.id)}>{it.name}</option>{/each}
						</select>
					</div>
					<Button type="submit">Save</Button>
				</form>
			</Card>
			<Card class="py-5">
				<form class="space-y-4 px-6" onsubmit={logWork}>
					<h2 class="text-base font-semibold">Log time</h2>
					<div class="space-y-1.5">
						<Label for="mins">Minutes</Label>
						<Input id="mins" type="number" min="0" bind:value={minutes} required />
					</div>
					<div class="space-y-1.5">
						<Label for="note">Note</Label>
						<Input id="note" bind:value={note} />
					</div>
					<Button type="submit">Log work</Button>
				</form>
			</Card>
		</div>
	</div>
{/if}
