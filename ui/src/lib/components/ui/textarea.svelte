<script lang="ts">
	import { cn } from '$lib/utils';

	let {
		value = $bindable(''),
		class: className = '',
		...rest
	}: { value?: string; class?: string; [key: string]: unknown } = $props();
</script>

<textarea
	bind:value
	class={cn(
		'border-input placeholder:text-muted-foreground focus-visible:border-ring focus-visible:ring-ring/50 flex min-h-16 w-full rounded-md border bg-transparent px-3 py-2 text-sm shadow-xs transition-[color,box-shadow] outline-none focus-visible:ring-[3px] disabled:cursor-not-allowed disabled:opacity-50',
		className
	)}
	{...rest}
></textarea>
