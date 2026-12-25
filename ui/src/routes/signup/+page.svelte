<script lang="ts">
	import { onMount } from 'svelte';
	import { goto } from '$app/navigation';
	import { api, me, type SiteSettings } from '$lib/api';
	import Button from '$lib/components/ui/button.svelte';
	import Card from '$lib/components/ui/card.svelte';
	import Input from '$lib/components/ui/input.svelte';
	import Label from '$lib/components/ui/label.svelte';
	import { currentUser, siteSettings } from '$lib/stores';

	let name = $state('');
	let email = $state('');
	let password = $state('');
	let error = $state('');
	let busy = $state(false);
	let loaded = $state(false);

	onMount(async () => {
		const st = await api.get<SiteSettings>('/api/settings').catch(() => null);
		if (st) siteSettings.set(st);
		loaded = true;
	});

	const signupsOpen = $derived(!$siteSettings || $siteSettings.allow_signups);
	const minLength = $derived($siteSettings?.password_min_length ?? 8);

	async function submit(e: Event) {
		e.preventDefault();
		error = '';
		busy = true;
		try {
			await api.post('/api/auth/signup', { name, email, password });
			currentUser.set(await me());
			goto('/');
		} catch (err) {
			error = String(err).replace(/^Error:\s*/, '');
		} finally {
			busy = false;
		}
	}
</script>

<svelte:head><title>Sign up · Weld</title></svelte:head>

<Card class="py-8">
	<div class="px-6">
		{#if loaded && !signupsOpen}
			<h1 class="text-xl font-semibold tracking-tight">Signups disabled</h1>
			<p class="mt-1 text-sm text-muted-foreground">
				This instance does not allow self-registration. Contact an administrator for an account.
			</p>
			<p class="mt-5 text-center text-sm text-muted-foreground">
				Already have an account? <a class="font-medium text-foreground hover:underline" href="/login">Sign in</a>
			</p>
		{:else}
			<h1 class="text-xl font-semibold tracking-tight">Create account</h1>
			<p class="mt-1 text-sm text-muted-foreground">First account becomes the instance admin.</p>
			<form class="mt-6 space-y-4" onsubmit={submit}>
				<div class="space-y-2">
					<Label for="name">Name</Label>
					<Input id="name" bind:value={name} required />
				</div>
				<div class="space-y-2">
					<Label for="email">Email</Label>
					<Input id="email" type="email" bind:value={email} required />
				</div>
				<div class="space-y-2">
					<Label for="password">Password</Label>
					<Input id="password" type="password" bind:value={password} minlength={minLength} required />
					<p class="text-xs text-muted-foreground">At least {minLength} characters.</p>
				</div>
				{#if error}<p class="text-sm text-destructive">{error}</p>{/if}
				<Button type="submit" class="w-full" disabled={busy}>{busy ? 'Creating…' : 'Sign up'}</Button>
			</form>
			<p class="mt-5 text-center text-sm text-muted-foreground">
				Already have an account? <a class="font-medium text-foreground hover:underline" href="/login">Sign in</a>
			</p>
		{/if}
	</div>
</Card>
