<script lang="ts">
	import { onMount } from 'svelte';
	import { page } from '$app/state';
	import { Tabs } from 'bits-ui';
	import { api } from '$lib/api';
	import Button from '$lib/components/ui/button.svelte';
	import Card from '$lib/components/ui/card.svelte';
	import Badge from '$lib/components/ui/badge.svelte';
	import { toast } from '$lib/stores';

	const name = $derived(page.params.name ?? '');
	const id = $derived(page.params.id ?? '');
	let data = $state<any>(null);
	let error = $state('');
	let timer: ReturnType<typeof setInterval> | undefined;

	async function load() {
		try {
			data = await api.get<any>(`/api/builds/${id}`);
		} catch (e) {
			error = String(e).replace(/^Error:\s*/, '');
		}
	}

	onMount(() => {
		load();
		timer = setInterval(() => {
			if (data && (data.build.status === 'running' || data.build.status === 'queued')) load();
		}, 2000);
		return () => clearInterval(timer);
	});

	async function cancel() {
		await api.post(`/api/builds/${id}/cancel`);
		toast('Build cancelled');
		load();
	}
</script>

{#if error}<p class="mb-4 text-sm text-destructive">{error}</p>{/if}

{#if data}
	<div class="space-y-5">
		<div class="flex flex-wrap items-start justify-between gap-3">
			<div>
				<h1 class="text-2xl font-semibold tracking-tight">Build #{data.build.number} — {data.build.job_name}</h1>
				<p class="mt-1 text-sm text-muted-foreground">
					<Badge variant={data.build.status === 'success' ? 'default' : data.build.status === 'failed' ? 'destructive' : 'secondary'}>
						{data.build.status}
					</Badge>
					<span class="ml-2">{data.build.branch} · {data.build.executor} · {data.build.commit_oid?.slice(0, 12)}</span>
				</p>
			</div>
			<Button variant="outline" onclick={cancel}>Cancel</Button>
		</div>

		<Tabs.Root value="log">
			<Tabs.List class="inline-flex items-center gap-0.5 rounded-full bg-muted p-0.5">
				<Tabs.Trigger
					value="log"
					class="rounded-full px-3.5 py-1.5 text-sm font-medium text-muted-foreground outline-none data-[state=active]:bg-background data-[state=active]:text-foreground data-[state=active]:shadow-sm"
				>
					Log
				</Tabs.Trigger>
				<Tabs.Trigger
					value="reports"
					class="rounded-full px-3.5 py-1.5 text-sm font-medium text-muted-foreground outline-none data-[state=active]:bg-background data-[state=active]:text-foreground data-[state=active]:shadow-sm"
				>
					Reports
				</Tabs.Trigger>
			</Tabs.List>
			<Tabs.Content value="log" class="mt-4">
				<Card class="py-4">
					<div class="px-5">
						<pre class="max-h-[70vh] overflow-auto rounded-lg bg-muted/60 p-4 font-mono text-[13px] leading-relaxed">{data.log || ' waiting for output…'}</pre>
					</div>
				</Card>
			</Tabs.Content>
			<Tabs.Content value="reports" class="mt-4">
				<Card class="py-4">
					<div class="px-5">
						{#if data.reports.length === 0}
							<p class="py-4 text-sm text-muted-foreground">No reports published for this build.</p>
						{:else}
							<ul class="divide-y text-sm">
								{#each data.reports as r (r.filename)}
									<li class="flex items-center gap-3 py-2.5">
										<Badge variant="secondary">{r.kind}</Badge>
										<span>{r.summary}</span>
										<a class="ml-auto font-medium hover:underline" href={`/projects/${name}/~builds/${id}/reports/${r.filename}`}>Download</a>
									</li>
								{/each}
							</ul>
						{/if}
					</div>
				</Card>
			</Tabs.Content>
		</Tabs.Root>
	</div>
{/if}
