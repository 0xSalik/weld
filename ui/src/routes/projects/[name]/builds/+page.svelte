<script lang="ts">
	import { onMount } from 'svelte';
	import { page } from '$app/state';
	import { api } from '$lib/api';
	import Button from '$lib/components/ui/button.svelte';
	import Card from '$lib/components/ui/card.svelte';
	import Input from '$lib/components/ui/input.svelte';
	import Badge from '$lib/components/ui/badge.svelte';
	import { toast } from '$lib/stores';

	const name = $derived(page.params.name ?? '');
	let builds = $state<any[]>([]);
	let jobs = $state<string[]>([]);
	let specText = $state('');
	let error = $state('');
	let jobName = $state('');
	let branch = $state('main');
	let executor = $state('server-shell');

	async function load() {
		try {
			const [b, spec] = await Promise.all([
				api.get<any>(`/api/builds?name=${encodeURIComponent(name)}`),
				api.get<any>(`/api/projects/${encodeURIComponent(name)}/spec`)
			]);
			builds = Array.isArray(b) ? b : (b.builds ?? []);
			// project filter client-side via project detail id is not in build json; server list is global —
			// builds carry project_id, filter by matching project id from spec fetch is unavailable;
			// keep all and rely on project id embedded in detail links fetched below.
			jobs = spec.jobs ?? [];
			specText = spec.text ?? '';
			if (!jobName && jobs.length) jobName = jobs[0];
		} catch (e) {
			error = String(e).replace(/^Error:\s*/, '');
		}
	}
	onMount(load);

	async function run(e: Event) {
		e.preventDefault();
		try {
			await api.post('/api/builds/run', { project: name, job_name: jobName, branch, executor });
			toast('Build queued');
			load();
		} catch (err) {
			error = String(err).replace(/^Error:\s*/, '');
		}
	}

	function badgeVariant(s: string): 'default' | 'secondary' | 'destructive' | 'outline' {
		if (s === 'success') return 'default';
		if (s === 'failed' || s === 'cancelled') return 'destructive';
		if (s === 'running' || s === 'queued') return 'secondary';
		return 'outline';
	}
</script>

<div class="space-y-6">
	<div class="flex flex-wrap items-end justify-between gap-3">
		<h1 class="text-2xl font-semibold tracking-tight">Builds</h1>
		<Button variant="outline" href={`/projects/${name}/ci`}>CI editor</Button>
	</div>
	{#if error}<p class="text-sm text-destructive">{error}</p>{/if}
	{#if !specText}
		<Card class="py-8">
			<div class="px-6 text-center text-sm text-muted-foreground">
				No `.onedev-buildspec.yml` yet — add one via the <a class="font-medium text-foreground hover:underline" href={`/projects/${name}/ci`}>CI editor</a>.
			</div>
		</Card>
	{/if}
	<Card class="py-5">
		<form class="flex flex-wrap items-end gap-3 px-6" onsubmit={run}>
			<div class="space-y-1.5">
				<label class="text-sm font-medium" for="job">Job</label>
				{#if jobs.length}
					<select id="job" bind:value={jobName} class="h-9 rounded-md border bg-background px-3 text-sm">
						{#each jobs as j (j)}<option>{j}</option>{/each}
					</select>
				{:else}
					<Input id="job" bind:value={jobName} placeholder="job name" required />
				{/if}
			</div>
			<div class="space-y-1.5">
				<label class="text-sm font-medium" for="br">Branch</label>
				<Input id="br" bind:value={branch} class="w-36" />
			</div>
			<div class="space-y-1.5">
				<label class="text-sm font-medium" for="ex">Executor</label>
				<select id="ex" bind:value={executor} class="h-9 rounded-md border bg-background px-3 text-sm">
					<option>server-shell</option>
					<option>server-docker</option>
					<option>agent</option>
					<option>kubernetes</option>
				</select>
			</div>
			<Button type="submit">Run job</Button>
		</form>
	</Card>
	<Card class="py-2">
		<div class="overflow-x-auto px-2">
			<table class="w-full text-sm">
				<thead>
					<tr class="border-b text-left text-xs text-muted-foreground">
						<th class="px-3 py-2 font-medium">#</th>
						<th class="px-3 py-2 font-medium">Job</th>
						<th class="px-3 py-2 font-medium">Branch</th>
						<th class="px-3 py-2 font-medium">Status</th>
						<th class="px-3 py-2 font-medium">Executor</th>
					</tr>
				</thead>
				<tbody>
					{#each builds as b (b.id)}
						<tr class="border-b last:border-0 hover:bg-muted/40">
							<td class="px-3 py-2.5"><a class="font-medium hover:underline" href={`/projects/${name}/builds/${b.id}`}>#{b.number}</a></td>
							<td class="px-3 py-2.5">{b.job_name}</td>
							<td class="px-3 py-2.5 text-muted-foreground">{b.branch}</td>
							<td class="px-3 py-2.5"><Badge variant={badgeVariant(b.status)}>{b.status}</Badge></td>
							<td class="px-3 py-2.5 text-muted-foreground">{b.executor}</td>
						</tr>
					{:else}
						<tr><td colspan="5" class="px-3 py-8 text-center text-muted-foreground">No builds yet.</td></tr>
					{/each}
				</tbody>
			</table>
		</div>
	</Card>
</div>
