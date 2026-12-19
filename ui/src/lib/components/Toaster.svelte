<script lang="ts">
	import { toasts } from '$lib/stores';
	import { CheckCircle2 } from 'lucide-svelte';
</script>

<div class="pointer-events-none fixed right-4 bottom-4 z-[120] flex flex-col gap-2">
	{#each $toasts as t (t.id)}
		<div
			class="pointer-events-auto flex items-center gap-2 rounded-lg border bg-popover px-4 py-3 text-sm text-popover-foreground shadow-lg"
			role="status"
		>
			<CheckCircle2 class="size-4 shrink-0" />
			<span>{t.message}</span>
		</div>
	{/each}
</div>
