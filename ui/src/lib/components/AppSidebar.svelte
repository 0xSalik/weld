<script lang="ts">
	import { page } from '$app/state';
	import {
		LayoutDashboard,
		FolderGit2,
		GitPullRequest,
		CircleDot,
		Hammer,
		Package,
		Boxes,
		Search,
		Bell,
		Bot,
		Network,
		ShieldCheck,
		ScrollText,
		SlidersHorizontal
	} from 'lucide-svelte';
	import Logo from './Logo.svelte';
	import { siteSettings } from '$lib/stores';
	import { cn } from '$lib/utils';

	let { collapsed = false, user }: { collapsed?: boolean; user: { is_admin: boolean } | null } = $props();

	const groups = [
		{
			label: 'Workspace',
			items: [
				{ href: '/', label: 'Dashboard', icon: LayoutDashboard, match: (p: string) => p === '/' },
				{ href: '/projects', label: 'Projects', icon: FolderGit2, match: (p: string) => p.startsWith('/projects') && !p.includes('/settings') },
				{ href: '/pulls', label: 'Pull Requests', icon: GitPullRequest, match: (p: string) => p.includes('/pulls') },
				{ href: '/issues', label: 'Issues', icon: CircleDot, match: (p: string) => p.includes('/issues') || p.includes('/boards') },
				{ href: '/builds', label: 'Builds', icon: Hammer, match: (p: string) => p.includes('/builds') },
				{ href: '/packages', label: 'Packages', icon: Package, match: (p: string) => p.includes('/packages') },
				{ href: '/workspaces', label: 'Workspaces', icon: Boxes, match: (p: string) => p.includes('/workspaces') }
			]
		},
		{
			label: 'Find',
			items: [
				{ href: '/search/text', label: 'Code Search', icon: Search, match: (p: string) => p.startsWith('/search') },
				{ href: '/dashboards', label: 'Dashboards', icon: LayoutDashboard, match: (p: string) => p.startsWith('/dashboards') },
				{ href: '/notifications', label: 'Notifications', icon: Bell, match: (p: string) => p.startsWith('/notifications') },
				{ href: '/ai', label: 'AI Assistant', icon: Bot, match: (p: string) => p.startsWith('/ai') }
			]
		}
	];

	const adminItems = [
		{ href: '/admin/settings', label: 'Settings', icon: SlidersHorizontal, match: (p: string) => p.startsWith('/admin/settings') },
		{ href: '/admin/users', label: 'Users & Groups', icon: ShieldCheck, match: (p: string) => p.startsWith('/admin/users') },
		{ href: '/admin/audit', label: 'Audit Log', icon: ScrollText, match: (p: string) => p.startsWith('/admin/audit') },
		{ href: '/cluster', label: 'Cluster', icon: Network, match: (p: string) => p.startsWith('/cluster') }
	];
</script>

<div class="flex h-full flex-col">
	<div class="flex h-14 items-center border-b px-4">
		<a href="/" class="flex items-center">
			<Logo showText={!collapsed} />
		</a>
	</div>
	<nav class="flex-1 space-y-4 overflow-y-auto p-3">
		{#each groups as g (g.label)}
			<div>
				{#if !collapsed}<p class="px-2 pt-2 pb-1.5 text-[11px] font-medium tracking-wider text-muted-foreground uppercase">{g.label}</p>{/if}
				<div class="space-y-0.5">
					{#each g.items as item (item.href)}
						{@const Icon = item.icon}
						{@const active = item.match(page.url.pathname)}
						<a
							href={item.href}
							aria-current={active ? 'page' : undefined}
							class={cn(
								'flex items-center gap-2.5 rounded-md px-2.5 py-1.5 text-sm font-medium transition-colors',
								active
									? 'bg-primary text-primary-foreground shadow-sm'
									: 'text-muted-foreground hover:bg-accent hover:text-accent-foreground'
							)}
							title={collapsed ? item.label : undefined}
						>
							<Icon class="size-4 shrink-0" />
							{#if !collapsed}<span class="truncate">{item.label}</span>{/if}
						</a>
					{/each}
				</div>
			</div>
		{/each}
		{#if user?.is_admin}
			<div>
				{#if !collapsed}<p class="px-2 pt-2 pb-1.5 text-[11px] font-medium tracking-wider text-muted-foreground uppercase">Admin</p>{/if}
				<div class="space-y-0.5">
					{#each adminItems as item (item.href)}
						{@const Icon = item.icon}
						{@const active = item.match(page.url.pathname)}
						<a
							href={item.href}
							aria-current={active ? 'page' : undefined}
							class={cn(
								'flex items-center gap-2.5 rounded-md px-2.5 py-1.5 text-sm font-medium transition-colors',
								active
									? 'bg-primary text-primary-foreground shadow-sm'
									: 'text-muted-foreground hover:bg-accent hover:text-accent-foreground'
							)}
							title={collapsed ? item.label : undefined}
						>
							<Icon class="size-4 shrink-0" />
							{#if !collapsed}<span class="truncate">{item.label}</span>{/if}
						</a>
					{/each}
				</div>
			</div>
		{/if}
	</nav>
	<div class="border-t px-4 py-3 text-xs text-muted-foreground">
		{#if !collapsed}<span>{$siteSettings?.site_name || 'Weld'} 0.1.0</span>{/if}
	</div>
</div>
