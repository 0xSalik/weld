<script lang="ts">
	import { goto } from '$app/navigation';
	import { page } from '$app/state';
	import Button from '$lib/components/ui/button.svelte';
	import Card from '$lib/components/ui/card.svelte';
	import Input from '$lib/components/ui/input.svelte';
	import Label from '$lib/components/ui/label.svelte';
	import { formPost } from '$lib/api';

	let email = $state('');
	let newPassword = $state('');
	let sent = $state(false);
	let error = $state('');
	const token = $derived(page.url.searchParams.get('token') ?? '');

	async function request(ev: Event) {
		ev.preventDefault();
		await formPost('/~password-reset/request', { email });
		sent = true;
	}

	async function consume(ev: Event) {
		ev.preventDefault();
		error = '';
		try {
			await formPost('/~password-reset/consume', { token, new_password: newPassword });
			goto('/login');
		} catch (e) {
			error = String(e);
		}
	}
</script>

<svelte:head><title>Reset password · Weld</title></svelte:head>

<Card class="py-8">
	<div class="px-6">
		{#if token}
			<h1 class="text-xl font-semibold tracking-tight">Set a new password</h1>
			<form class="mt-6 space-y-4" onsubmit={consume}>
				<div class="space-y-2">
					<Label for="newpw">New password</Label>
					<Input id="newpw" type="password" bind:value={newPassword} minlength={8} required />
				</div>
				{#if error}<p class="text-sm text-destructive">{error}</p>{/if}
				<Button type="submit" class="w-full">Set new password</Button>
			</form>
		{:else}
			<h1 class="text-xl font-semibold tracking-tight">Reset password</h1>
			<p class="mt-1 text-sm text-muted-foreground">We will email you a one-hour reset link (when SMTP is configured).</p>
			{#if sent}
				<p class="mt-6 text-sm">If an account with that email exists, a reset link has been sent.</p>
			{:else}
				<form class="mt-6 space-y-4" onsubmit={request}>
					<div class="space-y-2">
						<Label for="email">Email</Label>
						<Input id="email" type="email" bind:value={email} required />
					</div>
					<Button type="submit" class="w-full">Email reset link</Button>
				</form>
			{/if}
		{/if}
		<p class="mt-5 text-center text-sm text-muted-foreground">
			<a class="font-medium text-foreground hover:underline" href="/login">Back to sign in</a>
		</p>
	</div>
</Card>
