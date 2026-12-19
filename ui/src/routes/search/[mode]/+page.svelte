<script lang="ts">
	import { onMount } from 'svelte';
	import { page } from '$app/state';
	import { goto } from '$app/navigation';
	import { api } from '$lib/api';
	import Button from '$lib/components/ui/button.svelte';
	import Card from '$lib/components/ui/card.svelte';
	import Input from '$lib/components/ui/input.svelte';
	import { cn } from '$lib/utils';

	const mode = $derived(page.params.mode ?? 'text');
	let projects = $state<any[]>([]);
	let project = $state('');
	let q = $state(page.url.searchParams.get('q') ?? '');
	let hits = $state<any[]>([]);
	let error = $state('');

	onMount(async () => {
		try {
			const r = await api.get<any>('/api/projects');
			projects = r.projects ?? r;
			if (projects.length) project = projects[0].path;
			if (q) search();
		} catch (e) {
			error = String(e).replace(/^Error:\s*/, '');
		}
	});

	async function search() {
		error = '';
		try {
			const r = await api.get<any>(`/api/search/${mode}?project=${encodeURIComponent(project)}&q=${encodeURIComponent(q)}`);
			hits = r.hits ?? [];
		} catch (e) {
			error = String(e).replace(/^Error:\s*/, '');
		}
	}
</script>

<div class="space-y-6">
	<div class="flex flex-wrap items-end justify-between gap-3">
		<div>
			<h1 class="text-2xl font-semibold tracking-tight">Code search</h1>
			<p class="text-sm text-muted-foreground">Search a revision across a project repository.</p>
		</div>
		<div class="inline-flex items-center gap-0.5 rounded-full bg-muted p-0.5">
			{#each ['text', 'files', 'symbols'] as m (m)}
				<button
					type="button"
					onclick={() => goto(`/search/${m}`)}
					class={cn(
						'rounded-full px-3 py-1.5 text-sm font-medium capitalize transition-colors',
						mode === m ? 'bg-background text-foreground shadow-sm' : 'text-muted-foreground hover:text-foreground'
					)}
				>
					{m}
				</button>
			{/each}
		</div>
	</div>

	<form
		class="flex flex-wrap gap-2"
		onsubmit={(e) => {
			e.preventDefault();
			search();
		}}
	>
		<select bind:value={project} class="h-9 rounded-md border bg-background px-3 text-sm" aria-label="Project">
			{#each projects as p (p.id ?? p.path)}<option value={p.path}>{p.path}</option>{/each}
		</select>
		<Input bind:value={q} placeholder={mode === 'files' ? 'file name…' : mode === 'symbols' ? 'symbol name…' : 'regex or text…'} class="max-w-md flex-1" />
		<Button type="submit">Search</Button>
	</form>

	{#if error}<p class="text-sm text-destructive">{error}</p>{/if}

	<Card class="py-2">
		<div class="px-2">
			{#if hits.length === 0}
				<p class="px-4 py-10 text-center text-sm text-muted-foreground">No matches.</p>
			{:else}
				<ul class="divide-y">
					{#each hits as h, i (i)}
						<li class="px-4 py-2.5 text-sm">
							<a class="font-mono text-[13px] font-medium hover:underline" href={h.url}>{h.path}{h.line ? `:${h.line}` : ''}</a>
							{#if h.text}<span class="ml-2 font-mono text-[13px] text-muted-foreground">{h.text}</span>{/if}
						</li>
					{/each}
				</ul>
			{/if}
		</div>
	</Card>
</div>
