<script lang="ts">
	import { onMount } from 'svelte';
	import { cn } from '$lib/utils';

	let mode = $state('auto');

	function apply(m: string) {
		mode = m;
		document.cookie = `colorMode=${m};path=/;max-age=31536000`;
		const dark = m === 'dark' || (m === 'auto' && matchMedia('(prefers-color-scheme: dark)').matches);
		document.documentElement.classList.toggle('dark', dark);
	}

	onMount(() => {
		const m = document.cookie.match(/colorMode=(light|dark|auto)/);
		apply(m ? m[1] : 'auto');
	});

	const options = [
		{ value: 'light', label: 'Light' },
		{ value: 'dark', label: 'Dark' },
		{ value: 'auto', label: 'Auto' }
	];
</script>

<div class="inline-flex items-center gap-0.5 rounded-full bg-muted p-0.5" role="radiogroup" aria-label="Color mode">
	{#each options as o (o.value)}
		<button
			type="button"
			role="radio"
			aria-checked={mode === o.value}
			onclick={() => apply(o.value)}
			class={cn(
				'rounded-full px-2.5 py-1 text-xs font-medium transition-colors',
				mode === o.value
					? 'bg-background text-foreground shadow-sm'
					: 'text-muted-foreground hover:text-foreground'
			)}
		>
			{o.label}
		</button>
	{/each}
</div>
