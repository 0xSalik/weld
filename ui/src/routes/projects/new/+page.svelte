<script lang="ts">
	import { goto } from '$app/navigation';
	import { api } from '$lib/api';
	import Button from '$lib/components/ui/button.svelte';
	import Card from '$lib/components/ui/card.svelte';
	import Input from '$lib/components/ui/input.svelte';
	import Label from '$lib/components/ui/label.svelte';
	import Textarea from '$lib/components/ui/textarea.svelte';

	let name = $state('');
	let description = $state('');
	let error = $state('');
	let busy = $state(false);

	async function submit(e: Event) {
		e.preventDefault();
		busy = true;
		error = '';
		try {
			const r = await api.post<{ project: any }>('/api/projects', { name, description });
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
		<h1 class="text-2xl font-semibold tracking-tight">New project</h1>
		<p class="text-sm text-muted-foreground">A bare repository is created for you.</p>
	</div>
	<Card class="py-6">
		<form class="space-y-4 px-6" onsubmit={submit}>
			<div class="space-y-2">
				<Label for="name">Name</Label>
				<Input id="name" bind:value={name} required placeholder="my-project" />
				<p class="text-xs text-muted-foreground">Letters, digits, -, _, . — used in clone URLs.</p>
			</div>
			<div class="space-y-2">
				<Label for="desc">Description</Label>
				<Textarea id="desc" bind:value={description} rows={3} />
			</div>
			{#if error}<p class="text-sm text-destructive">{error}</p>{/if}
			<Button type="submit" disabled={busy}>{busy ? 'Creating…' : 'Create project'}</Button>
		</form>
	</Card>
</div>
