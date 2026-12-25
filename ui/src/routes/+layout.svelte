<script lang="ts">
	import '../app.css';
	import { onMount } from 'svelte';
	import { goto } from '$app/navigation';
	import { page } from '$app/state';
	import AppSidebar from '$lib/components/AppSidebar.svelte';
	import CommandPalette from '$lib/components/CommandPalette.svelte';
	import Logo from '$lib/components/Logo.svelte';
	import ThemeToggle from '$lib/components/ThemeToggle.svelte';
	import Toaster from '$lib/components/Toaster.svelte';
	import TopBar from '$lib/components/TopBar.svelte';
	import { api, me, type SiteSettings } from '$lib/api';
	import { currentUser, readFlash, siteSettings } from '$lib/stores';
	import { X } from 'lucide-svelte';

	let { children } = $props();

	const PUBLIC = ['/login', '/signup', '/reset-password'];
	let checked = $state(false);
	let collapsed = $state(false);
	let mobileOpen = $state(false);

	const isPublic = $derived(PUBLIC.some((p) => page.url.pathname.startsWith(p)));

	onMount(async () => {
		readFlash();
		collapsed = document.cookie.includes('weld_sidebar=collapsed');
		const [u, st] = await Promise.all([
			me(),
			api.get<SiteSettings>('/api/settings').catch(() => null)
		]);
		if (st) {
			siteSettings.set(st);
			if (st.site_name) document.title = st.site_name;
			if (st.has_custom_logo) {
				let link = document.querySelector<HTMLLinkElement>("link[rel='icon']");
				if (!link) {
					link = document.createElement('link');
					link.rel = 'icon';
					document.head.appendChild(link);
				}
				link.href = `/api/settings/logo?v=${encodeURIComponent(st.logo_updated_at ?? '')}`;
			}
		}
		currentUser.set(u);
		checked = true;
		if (!u && !isPublic) {
			goto('/login');
		} else if (u && (page.url.pathname === '/login' || page.url.pathname === '/signup')) {
			goto('/');
		}
	});
</script>

<CommandPalette />
<Toaster />

{#if isPublic}
	<div class="flex min-h-screen flex-col items-center px-4 py-10">
		<a href="/" class="mb-6"><Logo /></a>
		<div class="w-full max-w-sm">
			{@render children?.()}
		</div>
		<div class="mt-6">
			<ThemeToggle />
		</div>
	</div>
{:else if checked}
	<div class="flex min-h-screen">
		<aside
			class="sticky top-0 hidden h-screen shrink-0 border-r bg-sidebar text-sidebar-foreground transition-[width] duration-200 md:block {collapsed
				? 'w-[68px]'
				: 'w-[260px]'}"
		>
			<AppSidebar {collapsed} user={$currentUser} />
		</aside>

		{#if mobileOpen}
			<div class="fixed inset-0 z-50 md:hidden">
				<button type="button" aria-label="Close navigation" class="absolute inset-0 bg-black/40" onclick={() => (mobileOpen = false)}></button>
				<aside class="absolute inset-y-0 left-0 w-[260px] border-r bg-sidebar text-sidebar-foreground shadow-xl">
					<button
						type="button"
						aria-label="Close navigation"
						class="absolute top-3 right-3 inline-flex size-8 items-center justify-center rounded-md hover:bg-accent"
						onclick={() => (mobileOpen = false)}
					>
						<X class="size-4" />
					</button>
					<AppSidebar user={$currentUser} />
				</aside>
			</div>
		{/if}

		<div class="flex min-w-0 flex-1 flex-col">
			<TopBar bind:collapsed bind:mobileOpen />
			<main class="mx-auto w-full max-w-6xl flex-1 px-4 py-6 md:px-8">
				{@render children?.()}
			</main>
		</div>
	</div>
{/if}
