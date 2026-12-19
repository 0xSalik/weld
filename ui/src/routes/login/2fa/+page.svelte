<script lang="ts">
	import { goto } from '$app/navigation';
	import { api } from '$lib/api';
	import Button from '$lib/components/ui/button.svelte';
	import Card from '$lib/components/ui/card.svelte';
	import Input from '$lib/components/ui/input.svelte';
	import Label from '$lib/components/ui/label.svelte';
	import { currentUser } from '$lib/stores';

	let code = $state('');
	let error = $state('');
	let busy = $state(false);

	async function submit(e: Event) {
		e.preventDefault();
		error = '';
		busy = true;
		try {
			await api.post('/api/auth/2fa', { code });
			const me = await api.get<{ user: any }>('/api/auth/me');
			currentUser.set(me.user);
			goto('/');
		} catch (err) {
			error = String(err).replace(/^Error:\s*/, '');
		} finally {
			busy = false;
		}
	}
</script>

<svelte:head><title>Two-factor · Weld</title></svelte:head>

<Card class="py-8">
	<div class="px-6">
		<h1 class="text-xl font-semibold tracking-tight">Two-factor authentication</h1>
		<p class="mt-1 text-sm text-muted-foreground">Enter the code from your authenticator app.</p>
		<form class="mt-6 space-y-4" onsubmit={submit}>
			<div class="space-y-2">
				<Label for="code">Authenticator code</Label>
				<Input id="code" bind:value={code} required autocomplete="one-time-code" />
			</div>
			{#if error}<p class="text-sm text-destructive">{error}</p>{/if}
			<Button type="submit" class="w-full" disabled={busy}>{busy ? 'Verifying…' : 'Verify'}</Button>
		</form>
	</div>
</Card>
