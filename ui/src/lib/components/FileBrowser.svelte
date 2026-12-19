<script lang="ts">
	import { onMount } from 'svelte';
	import { api, formPost } from '$lib/api';
	import Button from '$lib/components/ui/button.svelte';
	import Card from '$lib/components/ui/card.svelte';
	import Input from '$lib/components/ui/input.svelte';
	import Label from '$lib/components/ui/label.svelte';
	import Textarea from '$lib/components/ui/textarea.svelte';
	import { Folder, File as FileIcon, GitBranch, History } from 'lucide-svelte';
	import { toast } from '$lib/stores';

	let { name, path = '' }: { name: string; path?: string } = $props();

	let loading = $state(true);
	let error = $state('');
	let entries = $state<any[]>([]);
	let fileContent = $state<string | null>(null);
	let isFile = $state(false);
	let defaultBranch = $state('main');
	let editing = $state(false);
	let editContent = $state('');
	let editMessage = $state('');
	let uploadMsg = $state('');

	async function load() {
		loading = true;
		error = '';
		try {
			const detail = await api.get<any>(`/api/projects/${encodeURIComponent(name)}`);
			defaultBranch = detail.default_branch ?? 'main';
			if (!path) {
				entries = detail.files ?? [];
				isFile = false;
				return;
			}
			const tree = await api.get<any>(`/api/projects/${encodeURIComponent(name)}/tree?path=${encodeURIComponent(path)}`);
			const list = tree.entries ?? [];
			const base = path.split('/').pop();
			if (list.length === 1 && list[0].kind === 'blob' && list[0].name === base) {
				const f = await api.get<any>(`/api/projects/${encodeURIComponent(name)}/file?path=${encodeURIComponent(path)}`);
				fileContent = f.content;
				editContent = f.content;
				isFile = true;
			} else {
				entries = list;
				isFile = false;
			}
		} catch (e) {
			error = String(e).replace(/^Error:\s*/, '');
		} finally {
			loading = false;
		}
	}

	onMount(load);

	const segments = $derived(path ? path.split('/').filter(Boolean) : []);

	function crumbHref(i: number) {
		const sub = segments.slice(0, i + 1).join('/');
		return `/projects/${name}/files/${sub}`;
	}

	async function saveEdit(e: Event) {
		e.preventDefault();
		await formPost(`/projects/${encodeURIComponent(name)}/~edit`, {
			path,
			content: editContent,
			message: editMessage || `edit ${path}`
		});
		editing = false;
		fileContent = editContent;
		toast('File saved');
	}

	async function upload(e: Event) {
		e.preventDefault();
		const form = e.target as HTMLFormElement;
		const res = await fetch(`/projects/${encodeURIComponent(name)}/~upload`, {
			method: 'POST',
			body: new FormData(form),
			credentials: 'same-origin'
		});
		if (res.ok) {
			uploadMsg = 'Uploaded.';
			load();
		} else {
			uploadMsg = 'Upload failed.';
		}
	}
</script>

<div class="space-y-4">
	<div class="flex flex-wrap items-center gap-2 text-sm">
		<span class="inline-flex items-center gap-1.5 rounded-md border bg-muted/50 px-2.5 py-1 font-medium">
			<GitBranch class="size-3.5" /> {defaultBranch}
		</span>
		<nav class="flex items-center gap-1 text-muted-foreground" aria-label="Path">
			<a class="hover:text-foreground hover:underline" href={`/projects/${name}/files`}>ROOT</a>
			{#each segments as seg, i (i)}
				<span>▸</span>
				{#if i === segments.length - 1 && isFile}
					<span class="font-medium text-foreground">{seg}</span>
				{:else}
					<a class="hover:text-foreground hover:underline" href={crumbHref(i)}>{seg}</a>
				{/if}
			{/each}
		</nav>
		<span class="ml-auto flex gap-2">
			<Button variant="outline" size="sm" href={`/projects/${name}/commits`}><History class="size-3.5" /> History</Button>
			<Button variant="outline" size="sm" href={`/projects/${name}/compare`}>Compare</Button>
		</span>
	</div>

	{#if error}<p class="text-sm text-destructive">{error}</p>{/if}

	{#if isFile}
		<Card class="py-4">
			<div class="px-5">
				<div class="mb-3 flex items-center justify-between">
					<span class="font-mono text-sm font-medium">{path}</span>
					<span class="flex gap-2">
						<Button variant="ghost" size="sm" href={`/projects/${name}/blame/${path}`}>Blame</Button>
						<Button variant="outline" size="sm" onclick={() => (editing = !editing)}>{editing ? 'Cancel' : 'Edit'}</Button>
					</span>
				</div>
				{#if editing}
					<form class="space-y-3" onsubmit={saveEdit}>
						<Textarea bind:value={editContent} rows={16} class="font-mono text-[13px]" />
						<div class="flex items-end gap-3">
							<div class="flex-1 space-y-1.5">
								<Label for="msg">Commit message</Label>
								<Input id="msg" bind:value={editMessage} />
							</div>
							<Button type="submit">Commit changes</Button>
						</div>
					</form>
				{:else}
					<pre class="max-h-[70vh] overflow-auto rounded-lg bg-muted/60 p-4 font-mono text-[13px] leading-relaxed">{fileContent}</pre>
				{/if}
			</div>
		</Card>
	{:else}
		<Card class="py-2">
			<div class="overflow-x-auto px-2">
				<table class="w-full text-sm">
					<thead>
						<tr class="border-b text-left text-xs text-muted-foreground">
							<th class="px-3 py-2 font-medium">Name</th>
							<th class="px-3 py-2 font-medium">Last commit</th>
							<th class="px-3 py-2 text-right font-medium">Date</th>
						</tr>
					</thead>
					<tbody>
						{#if loading}
							<tr><td colspan="3" class="px-3 py-8 text-center text-muted-foreground">Loading…</td></tr>
						{:else if entries.length === 0}
							<tr><td colspan="3" class="px-3 py-8 text-center text-muted-foreground">Empty repository (no commits yet).</td></tr>
						{:else}
							{#each entries as e (e.name)}
								<tr class="border-b last:border-0 hover:bg-muted/40">
									<td class="px-3 py-2.5">
										<a class="inline-flex items-center gap-2 font-medium hover:underline" href={`/projects/${name}/files/${path ? path + '/' : ''}${e.name}`}>
											{#if e.kind === 'tree'}<Folder class="size-4 text-muted-foreground" />{:else}<FileIcon class="size-4 text-muted-foreground" />{/if}
											{e.name}
										</a>
									</td>
									<td class="max-w-[420px] truncate px-3 py-2.5 text-muted-foreground">
										{#if e.author}<span class="font-medium text-foreground">{e.author}</span> · {/if}{e.message ?? ''}
									</td>
									<td class="px-3 py-2.5 text-right whitespace-nowrap text-muted-foreground">{e.date ?? ''}</td>
								</tr>
							{/each}
						{/if}
					</tbody>
				</table>
			</div>
		</Card>

		<Card class="py-5">
			<div class="px-5">
				<h2 class="text-sm font-semibold">Upload file</h2>
				<form class="mt-3 flex flex-wrap items-end gap-3" onsubmit={upload}>
					<div class="space-y-1.5">
						<Label for="up-path">Destination path (optional)</Label>
						<Input id="up-path" name="path" placeholder={path ? `${path}/file.txt` : 'file.txt'} />
					</div>
					<Input type="file" name="file" required class="w-auto" />
					<Button type="submit">Upload</Button>
				</form>
				{#if uploadMsg}<p class="mt-2 text-sm text-muted-foreground">{uploadMsg}</p>{/if}
			</div>
		</Card>
	{/if}
</div>
