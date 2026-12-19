<script lang="ts">
	import { page } from '$app/state';
	import { formPost } from '$lib/api';
	import Button from '$lib/components/ui/button.svelte';
	import Card from '$lib/components/ui/card.svelte';
	import Input from '$lib/components/ui/input.svelte';
	import Label from '$lib/components/ui/label.svelte';
	import Textarea from '$lib/components/ui/textarea.svelte';
	import { toast } from '$lib/stores';

	const name = $derived(page.params.name ?? '');
	let fromEmail = $state('');
	let title = $state('');
	let body = $state('');

	async function submit(e: Event) {
		e.preventDefault();
		await formPost(`/projects/${encodeURIComponent(name)}/~service-desk`, {
			from_email: fromEmail,
			title,
			body
		});
		toast('Service-desk issue created');
		title = '';
		body = '';
	}
</script>

<div class="mx-auto max-w-xl space-y-6">
	<div>
		<h1 class="text-2xl font-semibold tracking-tight">Service desk</h1>
		<p class="text-sm text-muted-foreground">
			Create an issue from inbound mail (IMAP polling routes <code class="rounded bg-muted px-1">servicedesk+{name}@…</code> here automatically).
		</p>
	</div>
	<Card class="py-6">
		<form class="space-y-4 px-6" onsubmit={submit}>
			<div class="space-y-2">
				<Label for="from">From email</Label>
				<Input id="from" type="email" bind:value={fromEmail} required />
			</div>
			<div class="space-y-2">
				<Label for="t">Subject</Label>
				<Input id="t" bind:value={title} required />
			</div>
			<div class="space-y-2">
				<Label for="b">Body</Label>
				<Textarea id="b" bind:value={body} rows={5} required />
			</div>
			<Button type="submit">Create issue from mail</Button>
		</form>
	</Card>
</div>
