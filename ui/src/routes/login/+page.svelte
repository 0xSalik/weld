<script lang="ts">
	import { goto } from '$app/navigation';
	import { api } from '$lib/api';
	import Button from '$lib/components/ui/button.svelte';
	import Card from '$lib/components/ui/card.svelte';
	import Input from '$lib/components/ui/input.svelte';
	import Label from '$lib/components/ui/label.svelte';
	import Separator from '$lib/components/ui/separator.svelte';
	import { currentUser } from '$lib/stores';

	let name = $state('');
	let password = $state('');
	let error = $state('');
	let busy = $state(false);

	async function submit(e: Event) {
		e.preventDefault();
		error = '';
		busy = true;
		try {
			const r = await api.post<{ user?: unknown; two_factor?: boolean }>('/api/auth/login', { name, password });
			if (r.two_factor) {
				goto('/login/2fa');
				return;
			}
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

<svelte:head><title>Sign in · Weld</title></svelte:head>

<Card class="py-8">
	<div class="px-6">
		<h1 class="text-xl font-semibold tracking-tight">Sign in</h1>
		<p class="mt-1 text-sm text-muted-foreground">Welcome back to Weld.</p>
		<form class="mt-6 space-y-4" onsubmit={submit}>
			<div class="space-y-2">
				<Label for="name">Name</Label>
				<Input id="name" bind:value={name} autocomplete="username" required />
			</div>
			<div class="space-y-2">
				<Label for="password">Password</Label>
				<Input id="password" type="password" bind:value={password} autocomplete="current-password" required />
			</div>
			{#if error}<p class="text-sm text-destructive">{error}</p>{/if}
			<Button type="submit" class="w-full" disabled={busy}>{busy ? 'Signing in…' : 'Sign in'}</Button>
		</form>
		<Separator class="my-5" />
		<div class="flex items-center justify-between text-sm">
			<a class="text-muted-foreground hover:text-foreground" href="/signup">Create account</a>
			<a class="text-muted-foreground hover:text-foreground" href="/reset-password">Forgot password?</a>
		</div>
		<a href="/auth/oidc/login" class="mt-3 block text-center text-sm font-medium hover:underline">Sign in with SSO</a>
	</div>
</Card>
