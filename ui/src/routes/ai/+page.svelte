<script lang="ts">
	import { onMount } from 'svelte';
	import { api } from '$lib/api';
	import Button from '$lib/components/ui/button.svelte';
	import Card from '$lib/components/ui/card.svelte';
	import Input from '$lib/components/ui/input.svelte';
	import Label from '$lib/components/ui/label.svelte';
	import Textarea from '$lib/components/ui/textarea.svelte';
	import { toast } from '$lib/stores';

	let settings = $state<any>(null);
	let baseUrl = $state('');
	let apiKey = $state('');
	let model = $state('');
	let message = $state('');
	let answer = $state('');
	let error = $state('');
	let busy = $state(false);

	onMount(async () => {
		try {
			settings = await api.get<any>('/api/ai/settings');
			baseUrl = settings.base_url ?? '';
			model = settings.model ?? '';
		} catch (e) {
			error = String(e).replace(/^Error:\s*/, '');
		}
	});

	async function save(e: Event) {
		e.preventDefault();
		await api.post('/api/ai/settings', { base_url: baseUrl, api_key: apiKey, model });
		apiKey = '';
		toast('AI settings saved');
	}

	async function chat(e: Event) {
		e.preventDefault();
		busy = true;
		answer = '';
		try {
			const r = await api.post<{ answer?: string; error?: string }>('/api/ai/chat', { message });
			answer = r.answer ?? r.error ?? '';
		} catch (err) {
			answer = String(err).replace(/^Error:\s*/, '');
		} finally {
			busy = false;
		}
	}
</script>

<div class="mx-auto max-w-3xl space-y-6">
	<div>
		<h1 class="text-2xl font-semibold tracking-tight">AI assistant</h1>
		<p class="text-sm text-muted-foreground">Ask about projects, issues, and builds — the assistant can use platform tools on your behalf.</p>
	</div>
	{#if error}<p class="text-sm text-destructive">{error}</p>{/if}

	<Card class="py-5">
		<form class="space-y-4 px-6" onsubmit={chat}>
			<div class="space-y-1.5">
				<Label for="msg">Message</Label>
				<Textarea id="msg" bind:value={message} rows={3} placeholder="Summarize open issues in demo…" required />
			</div>
			<Button type="submit" disabled={busy}>{busy ? 'Thinking…' : 'Ask'}</Button>
			{#if answer}
				<div class="rounded-lg border bg-muted/40 p-4 text-sm whitespace-pre-wrap">{answer}</div>
			{/if}
		</form>
	</Card>

	<Card class="py-5">
		<form class="space-y-4 px-6" onsubmit={save}>
			<h2 class="text-base font-semibold">Model settings</h2>
			<div class="space-y-1.5">
				<Label for="au">Base URL (OpenAI-compatible)</Label>
				<Input id="au" bind:value={baseUrl} placeholder="https://api.openai.com/v1" />
			</div>
			<div class="grid gap-4 sm:grid-cols-2">
				<div class="space-y-1.5">
					<Label for="ak">API key</Label>
					<Input id="ak" type="password" bind:value={apiKey} placeholder={settings?.has_api_key ? `saved (…${settings.api_key_tail})` : ''} />
				</div>
				<div class="space-y-1.5">
					<Label for="am">Model</Label>
					<Input id="am" bind:value={model} placeholder="gpt-4o-mini" />
				</div>
			</div>
			<Button type="submit" variant="secondary">Save settings</Button>
			<p class="text-xs text-muted-foreground">MCP endpoint: <code class="rounded bg-muted px-1">POST /mcp</code> — tools/list and tools/call share these tools.</p>
		</form>
	</Card>
</div>
