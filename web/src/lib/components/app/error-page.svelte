<script lang="ts">
	import { page } from '$app/state';
	import { Button } from '#lib/components/ui/button/index.js';
	import * as Empty from '#lib/components/ui/empty/index.js';
	import { m } from '#lib/paraglide/messages.js';

	/** La pagina d'errore, a tutto schermo o (`class`) dentro il gestionale col suo menu. */
	let { class: className = 'min-h-svh' }: { class?: string } = $props();

	// il portale torna alla sua home, il resto alla pagina d'ingresso
	const home = $derived(page.url.pathname.startsWith('/portale') ? '/portale' : '/');
	const [title, hint] = $derived(
		page.status === 404
			? [m.error_page_missing(), m.error_page_missing_hint()]
			: page.status === 403
				? [m.error_page_forbidden(), m.error_page_forbidden_hint()]
				: [m.error_page_broken(), m.error_page_broken_hint()]
	);
</script>

<svelte:head><title>{title}</title></svelte:head>

<Empty.Root class={className}>
	<Empty.Header>
		<Empty.Title>{title}</Empty.Title>
		<Empty.Description>{hint}</Empty.Description>
	</Empty.Header>
	<Empty.Content>
		<!-- eslint-disable-next-line svelte/no-navigation-without-resolve -- uno dei due percorsi fissi -->
		<Button href={home}>{m.error_page_home()}</Button>
	</Empty.Content>
</Empty.Root>
