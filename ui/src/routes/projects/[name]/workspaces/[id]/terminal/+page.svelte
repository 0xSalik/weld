<script lang="ts">
	import { onMount } from 'svelte';
	import { page } from '$app/state';
	import Button from '$lib/components/ui/button.svelte';
	import { Play, Square } from 'lucide-svelte';

	const name = $derived(page.params.name ?? '');
	const id = $derived(page.params.id ?? '');
	let output = $state('');
	let line = $state('');
	let connected = $state(false);
	let ws: WebSocket | null = null;
	let outEl: HTMLPreElement | null = null;

	function connect() {
		const proto = location.protocol === 'https:' ? 'wss' : 'ws';
		ws = new WebSocket(`${proto}://${location.host}/projects/${name}/~workspaces/${id}/terminal/ws`);
		ws.onopen = () => {
			connected = true;
			ws?.send(JSON.stringify({ resize: [80, 24] }));
		};
		ws.onmessage = (e) => {
			output += String(e.data);
			requestAnimationFrame(() => {
				if (outEl) outEl.scrollTop = outEl.scrollHeight;
			});
		};
		ws.onclose = () => (connected = false);
		ws.onerror = () => (connected = false);
	}

	onMount(() => {
		connect();
		return () => ws?.close();
	});

	function sendLine(e: Event) {
		e.preventDefault();
		ws?.send(line + '\r');
		line = '';
	}
</script>

<div class="space-y-4">
	<div class="flex items-center justify-between">
		<h1 class="text-2xl font-semibold tracking-tight">Workspace terminal</h1>
		<span class="flex items-center gap-2">
			<span class="text-sm text-muted-foreground">{connected ? 'Connected' : 'Disconnected'}</span>
			{#if connected}
				<Button variant="outline" size="sm" onclick={() => ws?.close()}><Square class="size-3.5" /> Disconnect</Button>
			{:else}
				<Button variant="outline" size="sm" onclick={connect}><Play class="size-3.5" /> Reconnect</Button>
			{/if}
		</span>
	</div>
	<div class="overflow-hidden rounded-xl border bg-zinc-950 text-zinc-100 shadow-sm">
		<pre bind:this={outEl} class="h-[420px] overflow-auto p-4 font-mono text-[13px] leading-relaxed whitespace-pre-wrap">{output || 'Starting shell…'}</pre>
		<form class="flex items-center gap-2 border-t border-white/10 px-4 py-2.5" onsubmit={sendLine}>
			<span class="font-mono text-sm text-zinc-400">$</span>
			<input
				bind:value={line}
				class="w-full bg-transparent font-mono text-sm text-zinc-100 outline-none placeholder:text-zinc-500"
				placeholder="type a command and press Enter"
				autocomplete="off"
				autofocus
			/>
		</form>
	</div>
</div>
