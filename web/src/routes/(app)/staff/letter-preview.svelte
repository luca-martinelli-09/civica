<script lang="ts">
	import { apiRaw } from '#lib/api.js';
	import ErrorAlert from '#lib/components/auth/error-alert.svelte';
	import DocumentPreview from '#lib/components/templates/document-preview.svelte';
	import { Spinner } from '#lib/components/ui/spinner/index.js';
	import { failed } from './staff.js';

	/** La pagina di una lettera presa dall'API: quella da emettere (POST) o quella emessa (GET). */
	let {
		path,
		method = 'GET',
		title
	}: { path: string; method?: 'GET' | 'POST'; title: string } = $props();

	let html = $state('');
	let error = $state<string | null>(null);
	$effect(() => {
		const request = new AbortController();
		html = '';
		error = null;
		apiRaw(path, { method, signal: request.signal })
			.then((res) => res.text())
			.then((page) => !request.signal.aborted && (html = page))
			.catch((e) => !request.signal.aborted && (error = failed(e)));
		return () => request.abort();
	});
</script>

{#if error}
	<ErrorAlert message={error} />
{:else if html}
	<!-- scorre qui dentro: i pulsanti della finestra restano in vista -->
	<div class="max-h-[60svh] overflow-y-auto">
		<DocumentPreview {html} paper="a4" {title} />
	</div>
{:else}
	<div class="flex min-h-96 items-center justify-center"><Spinner /></div>
{/if}
