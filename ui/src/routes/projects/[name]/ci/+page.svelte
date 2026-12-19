<script lang="ts">
	import { onMount } from 'svelte';
	import { page } from '$app/state';
	import { api, formPost } from '$lib/api';
	import Button from '$lib/components/ui/button.svelte';
	import Card from '$lib/components/ui/card.svelte';
	import Input from '$lib/components/ui/input.svelte';
	import Label from '$lib/components/ui/label.svelte';
	import Textarea from '$lib/components/ui/textarea.svelte';
	import { toast } from '$lib/stores';

	const name = $derived(page.params.name ?? '');
	let specText = $state('');
	let jobName = $state('build');
	let commands = $state('echo hello\n');
	let error = $state('');

	onMount(async () => {
		try {
			const r = await api.get<any>(`/api/projects/${encodeURIComponent(name)}/spec`);
			specText = r.text ?? '';
		} catch (e) {
			error = String(e).replace(/^Error:\s*/, '');
		}
	});

	function renderSpec(): string {
		const indented = commands
			.split('\n')
			.map((l) => `        ${l}`)
			.join('\n');
		return `version: 1
jobs:
- name: ${jobName}
  steps:
  - type: CheckoutStep
    name: checkout
  - type: CommandStep
    name: build
    interpreter:
      shell: bash
      commands: |
${indented}
`;
	}

	async function saveQuick(e: Event) {
		e.preventDefault();
		await formPost(`/projects/${encodeURIComponent(name)}/~edit`, {
			path: '.onedev-buildspec.yml',
			content: renderSpec(),
			message: 'add buildspec via CI editor'
		});
		toast('Buildspec saved');
		specText = renderSpec();
	}

	async function saveFull(e: Event) {
		e.preventDefault();
		await formPost(`/projects/${encodeURIComponent(name)}/~edit`, {
			path: '.onedev-buildspec.yml',
			content: specText,
			message: 'update buildspec via CI editor'
		});
		toast('Buildspec saved');
	}
</script>

<div class="space-y-6">
	<div>
		<h1 class="text-2xl font-semibold tracking-tight">CI editor</h1>
		<p class="text-sm text-muted-foreground">Edit `.onedev-buildspec.yml` — changes commit straight to the default branch.</p>
	</div>
	{#if error}<p class="text-sm text-destructive">{error}</p>{/if}

	<Card class="py-5">
		<form class="space-y-4 px-6" onsubmit={saveQuick}>
			<h2 class="text-base font-semibold">Quick job</h2>
			<div class="space-y-1.5">
				<Label for="job">Job name</Label>
				<Input id="job" bind:value={jobName} required />
			</div>
			<div class="space-y-1.5">
				<Label for="cmds">Commands (shell)</Label>
				<Textarea id="cmds" bind:value={commands} rows={6} class="font-mono text-[13px]" />
			</div>
			<Button type="submit">Save buildspec</Button>
		</form>
	</Card>

	<Card class="py-5">
		<form class="space-y-4 px-6" onsubmit={saveFull}>
			<h2 class="text-base font-semibold">Full buildspec</h2>
			<Textarea bind:value={specText} rows={18} class="font-mono text-[13px]" placeholder="No buildspec yet — use the quick form above." />
			<Button type="submit" variant="secondary">Save full file</Button>
		</form>
	</Card>
</div>
