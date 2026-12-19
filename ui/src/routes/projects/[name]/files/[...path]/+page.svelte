<script lang="ts">
	import { page } from '$app/state';
	import FileBrowser from '$lib/components/FileBrowser.svelte';

	const name = $derived(page.params.name ?? '');
	const path = $derived(page.params.path ?? '');
</script>

<FileBrowser {name} {path} />
