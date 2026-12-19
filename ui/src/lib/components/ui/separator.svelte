<script lang="ts">
	import { cn } from '$lib/utils';

	let { class: className = '' }: { class?: string } = $props();
</script>

<div class={cn('bg-border shrink-0 h-px w-full', className)} role="separator"></div>
