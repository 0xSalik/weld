<script lang="ts">
	import { DropdownMenu } from 'bits-ui';
	import { Bell, ChevronDown, LogOut, Menu, PanelLeft, Search, User } from 'lucide-svelte';
	import { onMount } from 'svelte';
	import { goto } from '$app/navigation';
	import { api, me } from '$lib/api';
	import { currentUser, paletteOpen } from '$lib/stores';
	import ThemeToggle from './ThemeToggle.svelte';

	let { collapsed = $bindable(false), mobileOpen = $bindable(false) }: { collapsed?: boolean; mobileOpen?: boolean } = $props();
	let unread = $state(0);

	onMount(async () => {
		try {
			const r = await api.get<{ unread: number }>('/api/notifications');
			unread = r.unread;
		} catch {}
	});

	async function signOut() {
		try {
			await api.post('/api/auth/logout');
		} catch {}
		currentUser.set(null);
		goto('/login');
	}

	const user = currentUser;
</script>

<header class="sticky top-0 z-30 flex h-14 items-center gap-3 border-b bg-background/80 px-4 backdrop-blur-md">
	<button
		type="button"
		class="inline-flex size-9 items-center justify-center rounded-md hover:bg-accent md:hidden"
		aria-label="Open navigation"
		onclick={() => (mobileOpen = true)}
	>
		<Menu class="size-4" />
	</button>
	<button
		type="button"
		class="hidden size-9 items-center justify-center rounded-md text-muted-foreground hover:bg-accent hover:text-foreground md:inline-flex"
		aria-label="Toggle sidebar"
		title="Toggle sidebar"
		onclick={() => {
			collapsed = !collapsed;
			document.cookie = `weld_sidebar=${collapsed ? 'collapsed' : 'open'};path=/;max-age=31536000`;
		}}
	>
		<PanelLeft class="size-4" />
	</button>

	<button
		type="button"
		onclick={() => paletteOpen.set(true)}
		class="hidden h-9 min-w-52 items-center gap-2 rounded-md border bg-muted/50 px-3 text-sm text-muted-foreground transition-colors hover:bg-muted sm:inline-flex"
	>
		<Search class="size-4" />
		<span>Search or jump to…</span>
		<span class="ml-auto flex gap-1">
			<kbd class="rounded border bg-background px-1.5 py-0.5 text-[10px] font-medium">⌘</kbd>
			<kbd class="rounded border bg-background px-1.5 py-0.5 text-[10px] font-medium">K</kbd>
		</span>
	</button>

	<div class="ml-auto flex items-center gap-2">
		<ThemeToggle />
		<a
			href="/notifications"
			class="relative inline-flex size-9 items-center justify-center rounded-md text-muted-foreground hover:bg-accent hover:text-foreground"
			aria-label="Notifications"
		>
			<Bell class="size-4" />
			{#if unread > 0}
				<span class="absolute top-1.5 right-1.5 flex size-4 items-center justify-center rounded-full bg-destructive text-[10px] font-semibold text-white">
					{unread > 9 ? '9+' : unread}
				</span>
			{/if}
		</a>
		{#if $user}
			<DropdownMenu.Root>
				<DropdownMenu.Trigger
					class="inline-flex items-center gap-1.5 rounded-md px-2 py-1.5 text-sm font-medium hover:bg-accent"
				>
					<span class="flex size-7 items-center justify-center rounded-full bg-primary text-xs font-semibold text-primary-foreground">
						{$user.name.charAt(0).toUpperCase()}
					</span>
					<span class="hidden sm:inline">{$user.name}</span>
					<ChevronDown class="size-3.5 text-muted-foreground" />
				</DropdownMenu.Trigger>
				<DropdownMenu.Portal>
					<DropdownMenu.Content
						class="z-50 min-w-48 rounded-lg border bg-popover p-1 text-popover-foreground shadow-md outline-none"
						sideOffset={6}
					>
						<DropdownMenu.Item
							class="flex cursor-pointer items-center gap-2 rounded-md px-2.5 py-2 text-sm outline-none data-highlighted:bg-accent"
							onSelect={() => goto('/profile')}
						>
							<User class="size-4" /> Profile
						</DropdownMenu.Item>
						<DropdownMenu.Item
							class="flex cursor-pointer items-center gap-2 rounded-md px-2.5 py-2 text-sm outline-none data-highlighted:bg-accent"
							onSelect={() => goto('/notifications')}
						>
							<Bell class="size-4" /> Notifications
						</DropdownMenu.Item>
						<DropdownMenu.Separator class="my-1 h-px bg-border" />
						<DropdownMenu.Item
							class="flex cursor-pointer items-center gap-2 rounded-md px-2.5 py-2 text-sm outline-none data-highlighted:bg-accent"
							onSelect={signOut}
						>
							<LogOut class="size-4" /> Sign out
						</DropdownMenu.Item>
					</DropdownMenu.Content>
				</DropdownMenu.Portal>
			</DropdownMenu.Root>
		{/if}
	</div>
</header>
