<script lang="ts">
	import { onMount } from 'svelte';
	import { page } from '$app/state';
	import { api } from '$lib/api';
	import Button from '$lib/components/ui/button.svelte';
	import Card from '$lib/components/ui/card.svelte';
	import Input from '$lib/components/ui/input.svelte';
	import Label from '$lib/components/ui/label.svelte';
	import Badge from '$lib/components/ui/badge.svelte';
	import { toast } from '$lib/stores';

	const name = $derived(page.params.name ?? '');
	let packages = $state<any[]>([]);
	let error = $state('');
	let format = $state('generic');
	let pkgName = $state('');
	let version = $state('');
	let file = $state<File | null>(null);

	async function load() {
		try {
			const r = await api.get<any>(`/api/projects/${encodeURIComponent(name)}/packages`);
			packages = r.packages ?? [];
		} catch (e) {
			error = String(e).replace(/^Error:\s*/, '');
		}
	}
	onMount(load);

	async function upload(e: Event) {
		e.preventDefault();
		if (!file) return;
		const qs = new URLSearchParams({ format, name: pkgName || file.name, version });
		const res = await fetch(`/projects/${encodeURIComponent(name)}/~packages/${encodeURIComponent(file.name)}?${qs}`, {
			method: 'PUT',
			body: file,
			credentials: 'same-origin'
		});
		if (!res.ok) {
			error = `upload failed (${res.status})`;
			return;
		}
		toast('Package uploaded');
		load();
	}
</script>

<div class="space-y-6">
	<h1 class="text-2xl font-semibold tracking-tight">Packages</h1>
	{#if error}<p class="text-sm text-destructive">{error}</p>{/if}

	<Card class="py-5">
		<form class="space-y-4 px-6" onsubmit={upload}>
			<h2 class="text-base font-semibold">Upload package</h2>
			<div class="grid gap-4 sm:grid-cols-3">
				<div class="space-y-1.5">
					<Label for="fmt">Format</Label>
					<select id="fmt" bind:value={format} class="h-9 w-full rounded-md border bg-background px-3 text-sm">
						<option>generic</option><option>docker</option><option>maven</option><option>npm</option>
						<option>nuget</option><option>pypi</option><option>helm</option><option>cargo</option><option>gem</option>
					</select>
				</div>
				<div class="space-y-1.5">
					<Label for="pn">Name</Label>
					<Input id="pn" bind:value={pkgName} />
				</div>
				<div class="space-y-1.5">
					<Label for="pv">Version</Label>
					<Input id="pv" bind:value={version} />
				</div>
			</div>
			<div class="flex items-end gap-3">
				<Input type="file" class="w-auto" onchange={(e: Event) => (file = ((e.target as HTMLInputElement).files?.[0] ?? null))} />
				<Button type="submit">Upload</Button>
			</div>
			<p class="text-xs text-muted-foreground">
				For native clients see the Packages docs (Docker, Maven, NuGet, Cargo, Helm, RubyGems endpoints).
			</p>
		</form>
	</Card>

	<Card class="py-2">
		<div class="overflow-x-auto px-2">
			<table class="w-full text-sm">
				<thead>
					<tr class="border-b text-left text-xs text-muted-foreground">
						<th class="px-3 py-2 font-medium">Package</th>
						<th class="px-3 py-2 font-medium">Format</th>
						<th class="px-3 py-2 font-medium">Version</th>
						<th class="px-3 py-2 font-medium">File</th>
						<th class="px-3 py-2 text-right font-medium">Bytes</th>
					</tr>
				</thead>
				<tbody>
					{#each packages as p (p.filename + p.format)}
						<tr class="border-b last:border-0 hover:bg-muted/40">
							<td class="px-3 py-2.5 font-medium">{p.name}</td>
							<td class="px-3 py-2.5"><Badge variant="secondary">{p.format}</Badge></td>
							<td class="px-3 py-2.5">{p.version}</td>
							<td class="px-3 py-2.5">
								<a class="hover:underline" href={`/projects/${name}/~packages/${p.filename}`}>{p.filename}</a>
							</td>
							<td class="px-3 py-2.5 text-right text-muted-foreground">{p.size}</td>
						</tr>
					{:else}
						<tr><td colspan="5" class="px-3 py-8 text-center text-muted-foreground">No packages yet.</td></tr>
					{/each}
				</tbody>
			</table>
		</div>
	</Card>
</div>
