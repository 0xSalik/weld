<script lang="ts">
	let { size = 28, showText = true }: { size?: number; showText?: boolean } = $props();
</script>

<span class="inline-flex items-center gap-2.5 text-foreground">
	<svg width={size} height={size} viewBox="0 0 32 32" aria-hidden="true" class="shrink-0">
		<rect width="32" height="32" rx="7" fill="currentColor" />
		<path
			d="M5 21 L12.5 13.5 L19 20 L27 12"
			stroke="var(--background)"
			stroke-width="2.4"
			fill="none"
			stroke-linecap="round"
			stroke-linejoin="round"
		/>
		<circle cx="16" cy="8.6" r="1.8" fill="var(--background)" />
	</svg>
	{#if showText}<span class="text-[17px] font-semibold tracking-tight">Weld</span>{/if}
</span>
