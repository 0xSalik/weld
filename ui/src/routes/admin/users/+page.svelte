<script lang="ts">
	import { onMount } from 'svelte';
	import { api } from '$lib/api';
	import Button from '$lib/components/ui/button.svelte';
	import Card from '$lib/components/ui/card.svelte';
	import Input from '$lib/components/ui/input.svelte';
	import Badge from '$lib/components/ui/badge.svelte';
	import { toast } from '$lib/stores';

	let users = $state<any[]>([]);
	let groups = $state<any[]>([]);
	let error = $state('');
	let groupName = $state('');
	let memberName = $state<Record<number, string>>({});

	async function load() {
		try {
			const [u, g] = await Promise.all([api.get<any>('/api/admin/users'), api.get<any>('/api/admin/groups')]);
			users = u.users ?? [];
			groups = g.groups ?? [];
		} catch (e) {
			error = String(e).replace(/^Error:\s*/, '');
		}
	}
	onMount(load);

	async function toggle(kind: string, id: number) {
		await api.post(`/api/admin/users/${id}/toggle-${kind}`);
		toast(kind === 'admin' ? 'Role updated' : 'Status updated');
		load();
	}
	async function createGroup(e: Event) {
		e.preventDefault();
		await api.post('/api/admin/groups', { name: groupName });
		groupName = '';
		load();
	}
	async function addMember(gid: number) {
		await api.post(`/api/admin/groups/${gid}/members`, { username: memberName[gid] ?? '' });
		load();
	}
</script>

<div class="space-y-6">
	<h1 class="text-2xl font-semibold tracking-tight">Users & groups</h1>
	{#if error}<p class="text-sm text-destructive">{error}</p>{/if}
	<Card class="py-2">
		<div class="overflow-x-auto px-2">
			<table class="w-full text-sm">
				<thead>
					<tr class="border-b text-left text-xs text-muted-foreground">
						<th class="px-3 py-2 font-medium">Name</th>
						<th class="px-3 py-2 font-medium">Email</th>
						<th class="px-3 py-2 font-medium">Role</th>
						<th class="px-3 py-2 font-medium">Status</th>
						<th class="px-3 py-2 text-right font-medium">Actions</th>
					</tr>
				</thead>
				<tbody>
					{#each users as u (u.id)}
						<tr class="border-b last:border-0 hover:bg-muted/40">
							<td class="px-3 py-2.5 font-medium">{u.name}</td>
							<td class="px-3 py-2.5 text-muted-foreground">{u.email}</td>
							<td class="px-3 py-2.5">{#if u.is_admin}<Badge>admin</Badge>{:else}<span class="text-muted-foreground">user</span>{/if}</td>
							<td class="px-3 py-2.5 text-muted-foreground">{u.disabled ? 'disabled' : 'active'}</td>
							<td class="px-3 py-2.5">
								<div class="flex justify-end gap-1.5">
									<Button variant="ghost" size="sm" onclick={() => toggle('disabled', u.id)}>{u.disabled ? 'Enable' : 'Disable'}</Button>
									<Button variant="ghost" size="sm" onclick={() => toggle('admin', u.id)}>{u.is_admin ? 'Demote' : 'Promote'}</Button>
								</div>
							</td>
						</tr>
					{/each}
				</tbody>
			</table>
		</div>
	</Card>
	<Card class="py-5">
		<div class="space-y-4 px-6">
			<h2 class="text-base font-semibold">Groups</h2>
			{#each groups as g (g.id)}
				<div class="flex flex-wrap items-center gap-2 border-b py-2.5 text-sm last:border-0">
					<span class="font-medium">{g.name}</span>
					<span class="text-muted-foreground">{g.members.join(', ') || 'no members'}</span>
					<span class="ml-auto flex gap-2">
						<Input bind:value={memberName[g.id]} placeholder="username" class="w-36" />
						<Button variant="secondary" size="sm" onclick={() => addMember(g.id)}>Add member</Button>
					</span>
				</div>
			{/each}
			<form class="flex max-w-sm gap-2" onsubmit={createGroup}>
				<Input bind:value={groupName} placeholder="group name" required />
				<Button type="submit">Create group</Button>
			</form>
		</div>
	</Card>
</div>
