<script lang="ts">
	import { onMount } from 'svelte';
	import { api } from '$lib/api';
	import Button from '$lib/components/ui/button.svelte';
	import Card from '$lib/components/ui/card.svelte';
	import Input from '$lib/components/ui/input.svelte';
	import Label from '$lib/components/ui/label.svelte';
	import Textarea from '$lib/components/ui/textarea.svelte';
	import { toast } from '$lib/stores';

	let profile = $state<any>(null);
	let error = $state('');
	let tokenName = $state('');
	let newToken = $state('');
	let sshLabel = $state('');
	let sshKey = $state('');
	let gpgLabel = $state('');
	let gpgKey = $state('');
	let totpSecret = $state('');
	let totpUrl = $state('');
	let totpCode = $state('');

	async function load() {
		try {
			profile = await api.get<any>('/api/profile');
		} catch (e) {
			error = String(e).replace(/^Error:\s*/, '');
		}
	}
	onMount(load);

	async function createToken(e: Event) {
		e.preventDefault();
		const r = await api.post<{ token: string }>('/api/profile/tokens', { name: tokenName });
		newToken = r.token;
		tokenName = '';
		load();
	}
	async function delToken(id: number) {
		await api.post(`/api/profile/tokens/${id}/delete`);
		load();
	}
	async function addSsh(e: Event) {
		e.preventDefault();
		await api.post('/api/profile/ssh-keys', { label: sshLabel, public_key: sshKey });
		sshKey = '';
		toast('SSH key added');
		load();
	}
	async function delSsh(id: number) {
		await api.post(`/api/profile/ssh-keys/${id}/delete`);
		load();
	}
	async function addGpg(e: Event) {
		e.preventDefault();
		await api.post('/api/profile/gpg', { label: gpgLabel, public_key: gpgKey });
		gpgKey = '';
		toast('GPG key added');
		load();
	}
	async function delGpg(id: number) {
		await api.post(`/api/profile/gpg/${id}/delete`);
		load();
	}
	async function totpSetup() {
		try {
			const r = await api.post<any>('/api/profile/totp/setup');
			totpSecret = r.secret;
			totpUrl = r.url;
		} catch (e) {
			error = String(e).replace(/^Error:\s*/, '');
		}
	}
	async function totpAct(path: string) {
		try {
			await api.post(`/api/profile/totp/${path}`, { code: totpCode });
			totpCode = '';
			totpSecret = '';
			toast(path === 'enable' ? '2FA enabled' : '2FA disabled');
			load();
		} catch (e) {
			error = String(e).replace(/^Error:\s*/, '');
		}
	}
</script>

<div class="mx-auto max-w-3xl space-y-6">
	<div>
		<h1 class="text-2xl font-semibold tracking-tight">Profile</h1>
		{#if profile}<p class="text-sm text-muted-foreground">{profile.user.name} · {profile.user.email}{profile.user.is_admin ? ' · admin' : ''}</p>{/if}
	</div>
	{#if error}<p class="text-sm text-destructive">{error}</p>{/if}

	{#if profile}
		<Card class="py-5">
			<div class="space-y-4 px-6">
				<h2 class="text-base font-semibold">Access tokens</h2>
				{#if newToken}
					<div class="rounded-lg border border-destructive/40 bg-destructive/5 p-3">
						<p class="text-sm font-medium">Copy this token now — it will not be shown again:</p>
						<code class="mt-1 block font-mono text-sm break-all">{newToken}</code>
					</div>
				{/if}
				<form class="flex gap-2" onsubmit={createToken}>
					<Input bind:value={tokenName} placeholder="token name" required />
					<Button type="submit">Create token</Button>
				</form>
				{#each profile.tokens as t (t.id)}
					<div class="flex items-center gap-3 text-sm">
						<span class="font-medium">{t.name}</span>
						<span class="text-muted-foreground">{t.created_at}</span>
						<Button variant="ghost" size="sm" class="ml-auto text-destructive" onclick={() => delToken(t.id)}>Revoke</Button>
					</div>
				{/each}
			</div>
		</Card>

		<Card class="py-5">
			<div class="space-y-4 px-6">
				<h2 class="text-base font-semibold">Two-factor authentication</h2>
				{#if profile.user.totp_enabled}
					<p class="text-sm">Enabled.</p>
					<div class="flex max-w-sm gap-2">
						<Input bind:value={totpCode} placeholder="Authenticator code" />
						<Button variant="secondary" onclick={() => totpAct('disable')}>Disable</Button>
					</div>
				{:else}
					<p class="text-sm text-muted-foreground">Not enabled.</p>
					{#if totpSecret}
						<div class="rounded-lg border bg-muted/50 p-3 text-sm">
							<p>Secret: <code class="font-mono">{totpSecret}</code></p>
							<p class="mt-1 break-all text-xs text-muted-foreground">{totpUrl}</p>
						</div>
						<div class="flex max-w-sm gap-2">
							<Input bind:value={totpCode} placeholder="Code from authenticator" />
							<Button onclick={() => totpAct('enable')}>Enable</Button>
						</div>
					{:else}
						<Button variant="secondary" onclick={totpSetup}>Set up 2FA</Button>
					{/if}
				{/if}
			</div>
		</Card>

		<Card class="py-5">
			<form class="space-y-4 px-6" onsubmit={addSsh}>
				<h2 class="text-base font-semibold">SSH keys</h2>
				<div class="grid gap-4 sm:grid-cols-[200px_1fr]">
					<div class="space-y-1.5">
						<Label for="sl">Label</Label>
						<Input id="sl" bind:value={sshLabel} />
					</div>
					<div class="space-y-1.5">
						<Label for="sk">Public key</Label>
						<Input id="sk" bind:value={sshKey} required placeholder="ssh-ed25519 AAAA… you@host" />
					</div>
				</div>
				<Button type="submit" size="sm">Add SSH key</Button>
				{#each profile.ssh_keys as k (k.id)}
					<div class="flex items-center gap-3 text-sm">
						<span class="font-medium">{k.label}</span>
						<code class="truncate text-xs text-muted-foreground">{k.fingerprint}</code>
						<Button variant="ghost" size="sm" class="ml-auto text-destructive" onclick={() => delSsh(k.id)}>Delete</Button>
					</div>
				{/each}
			</form>
		</Card>

		<Card class="py-5">
			<form class="space-y-4 px-6" onsubmit={addGpg}>
				<h2 class="text-base font-semibold">GPG keys</h2>
				<div class="space-y-1.5">
					<Label for="gl">Label</Label>
					<Input id="gl" bind:value={gpgLabel} />
				</div>
				<div class="space-y-1.5">
					<Label for="gk">Public key (armored)</Label>
					<Textarea id="gk" bind:value={gpgKey} rows={5} required class="font-mono text-xs" />
				</div>
				<Button type="submit" size="sm">Add GPG key</Button>
				{#each profile.gpg_keys as k (k.id)}
					<div class="flex items-center gap-3 text-sm">
						<span class="font-medium">{k.label}</span>
						<code class="truncate text-xs text-muted-foreground">{k.fingerprint}</code>
						<Button variant="ghost" size="sm" class="ml-auto text-destructive" onclick={() => delGpg(k.id)}>Delete</Button>
					</div>
				{/each}
			</form>
		</Card>
	{/if}
</div>
