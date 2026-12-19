<script lang="ts">
	import { onMount } from 'svelte';
	import { api } from '$lib/api';
	import Card from '$lib/components/ui/card.svelte';
	import Button from '$lib/components/ui/button.svelte';
	import Badge from '$lib/components/ui/badge.svelte';
	import { FolderGit2, CircleDot, GitPullRequest, Hammer, ArrowRight } from 'lucide-svelte';

	let counts = $state<any>(null);
	let projects = $state<any[]>([]);
	let error = $state('');

	onMount(async () => {
		try {
			const [d, p] = await Promise.all([api.get<any>('/api/dashboards'), api.get<any>('/api/projects')]);
			counts = d.counts;
			projects = p.projects ?? p;
		} catch (e) {
			error = String(e);
		}
	});

	const cards = $derived([
		{ label: 'Projects', value: counts?.projects ?? '—', href: '/projects', icon: FolderGit2 },
		{ label: 'Open issues', value: counts?.open_issues ?? '—', href: '/issues', icon: CircleDot },
		{ label: 'Open pull requests', value: counts?.open_pulls ?? '—', href: '/pulls', icon: GitPullRequest },
		{ label: 'Builds successful', value: counts ? `${counts.builds_success}/${counts.builds_total}` : '—', href: '/builds', icon: Hammer }
	]);
</script>

<div class="space-y-6">
	<div class="flex flex-wrap items-end justify-between gap-3">
		<div>
			<h1 class="text-2xl font-semibold tracking-tight">Dashboard</h1>
			<p class="text-sm text-muted-foreground">Your projects, work, and builds at a glance.</p>
		</div>
		<Button href="/projects/new">New project</Button>
	</div>

	{#if error}<p class="text-sm text-destructive">{error}</p>{/if}

	<div class="grid gap-4 sm:grid-cols-2 lg:grid-cols-4">
		{#each cards as c (c.label)}
			{@const Icon = c.icon}
			<a href={c.href} class="block">
				<Card class="h-full py-5 transition-shadow hover:shadow-md">
					<div class="px-6">
						<div class="flex items-center justify-between">
							<span class="text-sm text-muted-foreground">{c.label}</span>
							<Icon class="size-4 text-muted-foreground" />
						</div>
						<div class="mt-2 text-3xl font-semibold tracking-tight">{c.value}</div>
					</div>
				</Card>
			</a>
		{/each}
	</div>

	<Card>
		<div class="px-6">
			<div class="mb-4 flex items-center justify-between">
				<h2 class="text-base font-semibold">Recent projects</h2>
				<Button variant="ghost" size="sm" href="/projects">View all <ArrowRight class="size-3.5" /></Button>
			</div>
			{#if projects.length === 0}
				<p class="py-6 text-center text-sm text-muted-foreground">No projects yet. Create your first one to get started.</p>
			{:else}
				<ul class="divide-y">
					{#each projects.slice(0, 8) as p (p.id ?? p.path)}
						<li class="flex items-center gap-3 py-3">
							<FolderGit2 class="size-4 shrink-0 text-muted-foreground" />
							<a class="font-medium hover:underline" href={`/projects/${p.path}`}>{p.path}</a>
							<span class="truncate text-sm text-muted-foreground">{p.description ?? ''}</span>
							<Badge variant="secondary" class="ml-auto">id {p.id}</Badge>
						</li>
					{/each}
				</ul>
			{/if}
		</div>
	</Card>
</div>
