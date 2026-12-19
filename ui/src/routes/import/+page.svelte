<script lang="ts">
	import { goto } from '$app/navigation';
	import { api } from '$lib/api';
	import Button from '$lib/components/ui/button.svelte';
	import Card from '$lib/components/ui/card.svelte';
	import Input from '$lib/components/ui/input.svelte';
	import Label from '$lib/components/ui/label.svelte';
	import Textarea from '$lib/components/ui/textarea.svelte';

	let name = $state('');
	let url = $state('');
	let description = $state('');
	let error = $state('');
	let busy = $state(false);

	async function submit(e: Event) {
		e.preventDefault();
		busy = true;
		error = '';
		try {
			const r = await api.post<{ project: any }>('/api/import', { name, url, description });
			goto(`/projects/${r.project.path}`);
		} catch (err) {
			error = String(err).replace(/^Error:\s*/, '');
		} finally {
			busy = false;
		}
	}
</script>

<div class="mx-auto max-w-xl space-y-6">
	<div>
		<h1 class="text-2xl font-semibold tracking-tight">Import repository</h1>
		<p class="text-sm text-muted-foreground">Clone any git URL (http/https/ssh/file path) into a new Weld project.</p>
	</div>
	<Card class="py-6">
		<form class="space-y-4 px-6" onsubmit={submit}>
			<div class="space-y-1.5">
				<Label for="n">Project name</Label>
				<Input id="n" bind:value={name} required />
			</div>
			<div class="space-y-1.5">
				<Label for="u">Repository URL</Label>
				<Input id="u" bind:value={url} required placeholder="https://github.com/org/repo.git" />
			</div>
			<div class="space-y-1.5">
				<Label for="d">Description</Label>
				<Textarea id="d" bind:value={description} rows={2} />
			</div>
			{#if error}<p class="text-sm text-destructive">{error}</p>{/if}
			<Button type="submit" disabled={busy}>{busy ? 'Importing…' : 'Import'}</Button>
		</form>
	</Card>
</div>
