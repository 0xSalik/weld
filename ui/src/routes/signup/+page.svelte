<script lang="ts">
	import { goto } from '$app/navigation';
	import { api } from '$lib/api';
	import Button from '$lib/components/ui/button.svelte';
	import Card from '$lib/components/ui/card.svelte';
	import Input from '$lib/components/ui/input.svelte';
	import Label from '$lib/components/ui/label.svelte';

	let name = $state('');
	let email = $state('');
	let password = $state('');
	let error = $state('');
	let busy = $state(false);

	async function submit(e: Event) {
		e.preventDefault();
		error = '';
		busy = true;
		try {
			await api.post('/api/auth/signup', { name, email, password });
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
				<Input id="password" type="password" bind:value={password} minlength={8} required />
				<p class="text-xs text-muted-foreground">At least 8 characters.</p>
			</div>
			{#if error}<p class="text-sm text-destructive">{error}</p>{/if}
			<Button type="submit" class="w-full" disabled={busy}>{busy ? 'Creating…' : 'Sign up'}</Button>
		</form>
		<p class="mt-5 text-center text-sm text-muted-foreground">
			Already have an account? <a class="font-medium text-foreground hover:underline" href="/login">Sign in</a>
		</p>
	</div>
</Card>
