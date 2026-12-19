<script lang="ts">
	import { onMount } from 'svelte';
	import { page } from '$app/state';
	import { api } from '$lib/api';
	import Button from '$lib/components/ui/button.svelte';
	import Card from '$lib/components/ui/card.svelte';
	import Input from '$lib/components/ui/input.svelte';
	import Label from '$lib/components/ui/label.svelte';
	import { toast } from '$lib/stores';

	const name = $derived(page.params.name ?? '');
	let error = $state('');
	let rules = $state<any[]>([]);
	let pattern = $state('main');
	let forbid = $state('1');
	let approvals = $state('0');
	let hooks = $state<any[]>([]);
	let hookName = $state('');
	let hookUrl = $state('');
	let hookEvents = $state('push');
	let hookSecret = $state('');
	let secrets = $state<string[]>([]);
	let secretName = $state('');
	let secretValue = $state('');
	let storage = $state<any>(null);
	let quota = $state('');

	async function load() {
		try {
			const [pr, wh, se, st] = await Promise.all([
				api.get<any>(`/api/projects/${encodeURIComponent(name)}/settings/protection`),
				api.get<any>(`/api/projects/${encodeURIComponent(name)}/settings/webhooks`),
				api.get<any>(`/api/projects/${encodeURIComponent(name)}/settings/secrets`),
				api.get<any>(`/api/projects/${encodeURIComponent(name)}/storage`)
			]);
			rules = pr.rules ?? [];
			hooks = wh.webhooks ?? [];
			secrets = se.secrets ?? [];
			storage = st;
			quota = String(st.quota_bytes ?? 0);
		} catch (e) {
			error = String(e).replace(/^Error:\s*/, '');
		}
	}
	onMount(load);

	async function saveRule(e: Event) {
		e.preventDefault();
		await api.post(`/api/projects/${encodeURIComponent(name)}/settings/protection`, {
			pattern,
			forbid_force_push: forbid === '1',
			required_approvals: Number(approvals) || 0
		});
		toast('Protection rule saved');
		load();
	}
	async function delRule(id: number) {
		await api.post(`/api/projects/${encodeURIComponent(name)}/settings/protection/${id}/delete`);
		load();
	}
	async function createHook(e: Event) {
		e.preventDefault();
		await api.post(`/api/projects/${encodeURIComponent(name)}/settings/webhooks`, {
			name: hookName,
			url: hookUrl,
			events: hookEvents,
			secret: hookSecret
		});
		hookName = '';
		hookUrl = '';
		hookSecret = '';
		toast('Webhook created');
		load();
	}
	async function delHook(id: number) {
		await api.post(`/api/projects/${encodeURIComponent(name)}/settings/webhooks/${id}/delete`);
		load();
	}
	async function saveSecret(e: Event) {
		e.preventDefault();
		await api.post(`/api/projects/${encodeURIComponent(name)}/settings/secrets`, { name: secretName, value: secretValue });
		secretName = '';
		secretValue = '';
		toast('Secret saved');
		load();
	}
	async function delSecret(n: string) {
		await api.post(`/api/projects/${encodeURIComponent(name)}/settings/secrets/delete`, { name: n });
		load();
	}
	async function saveQuota(e: Event) {
		e.preventDefault();
		await api.post(`/api/projects/${encodeURIComponent(name)}/storage/quota`, { quota_bytes: Number(quota) || 0 });
		toast('Quota saved');
		load();
	}
	async function cleanup() {
		const r = await api.post<{ freed_bytes: number }>(`/api/projects/${encodeURIComponent(name)}/storage/cleanup`);
		toast(`Freed ${r.freed_bytes} bytes`);
		load();
	}
</script>

<div class="space-y-6">
	<h1 class="text-2xl font-semibold tracking-tight">Settings</h1>
	{#if error}<p class="text-sm text-destructive">{error}</p>{/if}

	<Card class="py-5">
		<form class="space-y-4 px-6" onsubmit={saveRule}>
			<h2 class="text-base font-semibold">Branch protection</h2>
			<div class="grid gap-4 sm:grid-cols-3">
				<div class="space-y-1.5">
					<Label for="pat">Pattern</Label>
					<Input id="pat" bind:value={pattern} required placeholder="main, release/*, *" />
				</div>
				<div class="space-y-1.5">
					<Label for="ff">Forbid force-push</Label>
					<select id="ff" bind:value={forbid} class="h-9 w-full rounded-md border bg-background px-3 text-sm">
						<option value="1">yes</option>
						<option value="0">no</option>
					</select>
				</div>
				<div class="space-y-1.5">
					<Label for="ap">Required approvals</Label>
					<Input id="ap" type="number" min="0" bind:value={approvals} />
				</div>
			</div>
			<Button type="submit" size="sm">Save rule</Button>
			{#if rules.length}
				<ul class="divide-y pt-2 text-sm">
					{#each rules as r (r.id)}
						<li class="flex items-center gap-3 py-2">
							<span class="font-mono">{r.pattern}</span>
							<span class="text-muted-foreground">force-push: {r.forbid_force_push ? 'forbidden' : 'allowed'} · approvals: {r.required_approvals}</span>
							<Button variant="ghost" size="sm" class="ml-auto text-destructive" onclick={() => delRule(r.id)}>Delete</Button>
						</li>
					{/each}
				</ul>
			{/if}
		</form>
	</Card>

	<Card class="py-5">
		<form class="space-y-4 px-6" onsubmit={createHook}>
			<h2 class="text-base font-semibold">Webhooks</h2>
			<div class="grid gap-4 sm:grid-cols-2">
				<div class="space-y-1.5">
					<Label for="hn">Name</Label>
					<Input id="hn" bind:value={hookName} />
				</div>
				<div class="space-y-1.5">
					<Label for="hu">URL</Label>
					<Input id="hu" type="url" bind:value={hookUrl} required />
				</div>
				<div class="space-y-1.5">
					<Label for="he">Events (comma-separated)</Label>
					<Input id="he" bind:value={hookEvents} placeholder="push, issue.created" />
				</div>
				<div class="space-y-1.5">
					<Label for="hs">Secret (optional)</Label>
					<Input id="hs" bind:value={hookSecret} type="password" />
				</div>
			</div>
			<Button type="submit" size="sm">Create webhook</Button>
			{#if hooks.length}
				<ul class="divide-y pt-2 text-sm">
					{#each hooks as h (h.id)}
						<li class="flex items-center gap-3 py-2">
							<span class="font-medium">{h.name}</span>
							<span class="truncate font-mono text-xs text-muted-foreground">{h.url}</span>
							<span class="text-muted-foreground">{h.events}</span>
							<Button variant="ghost" size="sm" class="ml-auto text-destructive" onclick={() => delHook(h.id)}>Delete</Button>
						</li>
					{/each}
				</ul>
			{/if}
		</form>
	</Card>

	<Card class="py-5">
		<form class="space-y-4 px-6" onsubmit={saveSecret}>
			<h2 class="text-base font-semibold">Secrets</h2>
			<p class="text-sm text-muted-foreground">Encrypted at rest; substitute as <code class="rounded bg-muted px-1">@secret:name@</code> in build commands. Never sent to agents.</p>
			<div class="grid gap-4 sm:grid-cols-2">
				<div class="space-y-1.5">
					<Label for="sn">Name</Label>
					<Input id="sn" bind:value={secretName} required />
				</div>
				<div class="space-y-1.5">
					<Label for="sv">Value</Label>
					<Input id="sv" type="password" bind:value={secretValue} required />
				</div>
			</div>
			<Button type="submit" size="sm">Save secret</Button>
			{#if secrets.length}
				<ul class="divide-y pt-2 text-sm">
					{#each secrets as n (n)}
						<li class="flex items-center gap-3 py-2">
							<span class="font-mono">{n}</span>
							<Button variant="ghost" size="sm" class="ml-auto text-destructive" onclick={() => delSecret(n)}>Delete</Button>
						</li>
					{/each}
				</ul>
			{/if}
		</form>
	</Card>

	{#if storage}
		<Card class="py-5">
			<div class="space-y-4 px-6">
				<h2 class="text-base font-semibold">Storage</h2>
				<p class="text-sm text-muted-foreground">
					Used: {(storage.bytes / 1024 / 1024).toFixed(2)} MB · quota: {storage.quota_bytes ? `${(storage.quota_bytes / 1024 / 1024).toFixed(2)} MB` : 'unlimited'}
				</p>
				<form class="flex max-w-sm items-end gap-2" onsubmit={saveQuota}>
					<div class="flex-1 space-y-1.5">
						<Label for="q">Quota (bytes)</Label>
						<Input id="q" type="number" min="0" bind:value={quota} />
					</div>
					<Button type="submit" size="sm" variant="secondary">Save quota</Button>
				</form>
				<Button variant="outline" size="sm" onclick={cleanup}>Clean failed-build artifacts</Button>
			</div>
		</Card>
	{/if}
</div>
