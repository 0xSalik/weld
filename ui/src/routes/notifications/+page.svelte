<script lang="ts">
	import { onMount } from 'svelte';
	import { api } from '$lib/api';
	import Button from '$lib/components/ui/button.svelte';
	import Card from '$lib/components/ui/card.svelte';
	import Badge from '$lib/components/ui/badge.svelte';
	import { cn } from '$lib/utils';

	let items = $state<any[]>([]);
	let unread = $state(0);
	let error = $state('');

	async function load() {
		try {
			const r = await api.get<any>('/api/notifications');
			items = r.notifications ?? [];
			unread = r.unread ?? 0;
		} catch (e) {
			error = String(e).replace(/^Error:\s*/, '');
		}
	}
	onMount(load);

	async function markRead(id: number) {
		await api.post(`/api/notifications/${id}/read`);
		load();
	}
	async function markAll() {
		await api.post('/api/notifications/read-all');
		load();
	}
</script>

<div class="space-y-6">
	<div class="flex items-end justify-between gap-3">
		<div>
			<h1 class="text-2xl font-semibold tracking-tight">Notifications</h1>
			<p class="text-sm text-muted-foreground">{unread} unread</p>
		</div>
		<Button variant="outline" onclick={markAll}>Mark all read</Button>
	</div>
	{#if error}<p class="text-sm text-destructive">{error}</p>{/if}
	<Card class="py-2">
		<div class="px-2">
			{#if items.length === 0}
				<p class="px-4 py-10 text-center text-sm text-muted-foreground">No notifications.</p>
			{:else}
				<ul class="divide-y">
					{#each items as n (n.id)}
						<li class="flex items-center gap-3 px-4 py-3">
							<Badge variant={n.read ? 'outline' : 'default'}>{n.kind}</Badge>
							<a href={n.link} class={cn('hover:underline', !n.read && 'font-semibold')}>{n.title}</a>
							<span class="ml-auto text-xs whitespace-nowrap text-muted-foreground">{n.created_at}</span>
							{#if !n.read}<Button variant="ghost" size="sm" onclick={() => markRead(n.id)}>Mark read</Button>{/if}
						</li>
					{/each}
				</ul>
			{/if}
		</div>
	</Card>
</div>
