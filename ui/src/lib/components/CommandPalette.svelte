<script lang="ts">
	import { Dialog } from 'bits-ui';
	import { onMount } from 'svelte';
	import { goto } from '$app/navigation';
	import { paletteOpen } from '$lib/stores';

	type Item = { group: string; title: string; url: string; hint: string; icon: string };
	let items: Item[] = $state([]);
	let grouped: { label: string; start: number; items: Item[] }[] = $state([]);
	let selected = $state(0);
	let query = $state('');
	let timer: ReturnType<typeof setTimeout> | undefined;

	async function load(q: string) {
		try {
			const res = await fetch('/api/palette?q=' + encodeURIComponent(q), { credentials: 'same-origin' });
			const data = await res.json();
			const flat: Item[] = [];
			const gr: { label: string; start: number; items: Item[] }[] = [];
			for (const g of data.groups ?? []) {
				const start = flat.length;
				const its: Item[] = (g.items ?? []).map((it: any) => ({
					group: g.label, title: it.title, url: it.url, hint: it.hint ?? '', icon: it.icon ?? '•'
				}));
				flat.push(...its);
				if (its.length) gr.push({ label: g.label, start, items: its });
			}
			items = flat;
			grouped = gr;
			selected = 0;
		} catch {
			items = [];
		}
	}

	function open() {
		paletteOpen.set(true);
		query = '';
		load('');
		setTimeout(() => document.getElementById('palette-input')?.focus(), 30);
	}

	onMount(() => {
		const onKey = (e: KeyboardEvent) => {
			if ((e.metaKey || e.ctrlKey) && e.key.toLowerCase() === 'k') {
				e.preventDefault();
				if ($paletteOpen) paletteOpen.set(false);
				else open();
			}
		};
		document.addEventListener('keydown', onKey);
		return () => document.removeEventListener('keydown', onKey);
	});

	function onInput() {
		clearTimeout(timer);
		timer = setTimeout(() => load(query.trim()), 120);
	}

	function onKeydown(e: KeyboardEvent) {
		if (e.key === 'ArrowDown' && items.length) {
			e.preventDefault();
			selected = (selected + 1) % items.length;
		} else if (e.key === 'ArrowUp' && items.length) {
			e.preventDefault();
			selected = (selected - 1 + items.length) % items.length;
		} else if (e.key === 'Enter' && items[selected]) {
			e.preventDefault();
			paletteOpen.set(false);
			goto(items[selected].url);
		}
	}

</script>

<Dialog.Root bind:open={$paletteOpen} onOpenChange={(o) => { if (o) load(query); }}>
	<Dialog.Portal>
		<Dialog.Overlay class="fixed inset-0 z-[100] bg-black/50" />
		<Dialog.Content
			class="fixed top-[10vh] left-1/2 z-[101] w-[min(640px,92vw)] -translate-x-1/2 overflow-hidden rounded-xl border bg-popover text-popover-foreground shadow-lg outline-none"
		>
			<div class="flex items-center border-b px-4">
				<span class="text-sm text-muted-foreground">⌕</span>
				<input
					id="palette-input"
					bind:value={query}
					oninput={onInput}
					onkeydown={onKeydown}
					placeholder="Type a command or search…"
					class="h-12 w-full bg-transparent px-3 text-sm outline-none placeholder:text-muted-foreground"
					autocomplete="off"
				/>
				<kbd class="rounded border bg-muted px-1.5 py-0.5 text-[10px] font-medium text-muted-foreground">ESC</kbd>
			</div>
			<div class="max-h-[52vh] overflow-y-auto p-2">
				{#if items.length === 0}
					<div class="px-3 py-8 text-center text-sm text-muted-foreground">No results</div>
				{:else}
					{#each grouped as g (g.label)}
						<div class="px-3 pt-3 pb-1 text-xs font-medium text-muted-foreground">{g.label}</div>
						{#each g.items as item, j (item.url + item.title)}
							{@const idx = g.start + j}
							<button
								type="button"
								class="flex w-full items-center gap-3 rounded-md px-3 py-2 text-left text-sm {idx === selected
									? 'bg-accent text-accent-foreground'
									: ''}"
								onclick={() => {
									paletteOpen.set(false);
									goto(item.url);
								}}
								onmouseenter={() => (selected = idx)}
							>
								<span class="w-4 text-center text-muted-foreground">{item.icon}</span>
								<span class="truncate">{item.title}</span>
								{#if item.hint}<span class="ml-auto text-xs text-muted-foreground">{item.hint}</span>{/if}
							</button>
						{/each}
					{/each}
				{/if}
			</div>
			<div class="flex gap-4 border-t px-4 py-2.5 text-xs text-muted-foreground">
				<span>↑↓ navigate</span><span>↵ open</span><span>esc close</span>
			</div>
		</Dialog.Content>
	</Dialog.Portal>
</Dialog.Root>
