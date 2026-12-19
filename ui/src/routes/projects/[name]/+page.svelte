<script lang="ts">
	import { page } from '$app/state';
	import FileBrowser from '$lib/components/FileBrowser.svelte';

	const name = $derived(page.params.name ?? '');
</script>

<FileBrowser {name} path="" />
