<script lang="ts">
	import { page } from '$app/state';
	import { cn } from '$lib/utils';

	let { children } = $props();
	const name = $derived(page.params.name ?? '');
	const path = $derived(page.url.pathname);

	const tabs = [
		{ label: 'Code', href: (n: string) => `/projects/${n}`, match: (p: string) => p === `/projects/${name}` || p.includes('/files') || p.includes('/commits') || p.includes('/blame') || p.includes('/compare') },
		{ label: 'Issues', href: (n: string) => `/projects/${n}/issues`, match: (p: string) => p.includes('/issues') || p.includes('/boards') },
		{ label: 'Pulls', href: (n: string) => `/projects/${n}/pulls`, match: (p: string) => p.includes('/pulls') },
		{ label: 'Builds', href: (n: string) => `/projects/${n}/builds`, match: (p: string) => p.includes('/builds') },
		{ label: 'Packages', href: (n: string) => `/projects/${n}/packages`, match: (p: string) => p.includes('/packages') },
		{ label: 'Wiki', href: (n: string) => `/projects/${n}/wiki`, match: (p: string) => p.includes('/wiki') },
		{ label: 'Stats', href: (n: string) => `/projects/${n}/stats`, match: (p: string) => p.includes('/stats') },
		{ label: 'Workspaces', href: (n: string) => `/projects/${n}/workspaces`, match: (p: string) => p.includes('/workspaces') },
		{ label: 'CI', href: (n: string) => `/projects/${n}/ci`, match: (p: string) => p.includes('/ci') },
		{ label: 'Settings', href: (n: string) => `/projects/${n}/settings`, match: (p: string) => p.includes('/settings') }
	];
</script>

<div class="space-y-5">
	<div>
		<div class="flex items-center gap-2 text-sm text-muted-foreground">
			<a class="hover:text-foreground" href="/projects">Projects</a>
			<span>/</span>
		</div>
		<h1 class="mt-1 text-2xl font-semibold tracking-tight">{name}</h1>
	</div>
	<nav class="flex gap-1 overflow-x-auto border-b" aria-label="Project">
		{#each tabs as t (t.label)}
			<a
				href={t.href(name)}
				aria-current={t.match(path) ? 'page' : undefined}
				class={cn(
					'-mb-px border-b-2 px-3 py-2 text-sm font-medium whitespace-nowrap transition-colors',
					t.match(path)
						? 'border-primary text-foreground'
						: 'border-transparent text-muted-foreground hover:text-foreground'
				)}
			>
				{t.label}
			</a>
		{/each}
	</nav>
	{@render children?.()}
</div>
