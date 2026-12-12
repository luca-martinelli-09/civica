<script lang="ts">
	import { page } from '$app/state';
	import { Button } from '#lib/components/ui/button/index.js';
	import * as Empty from '#lib/components/ui/empty/index.js';
	import { m } from '#lib/paraglide/messages.js';

	// il portale torna alla sua home, il resto alla pagina d'ingresso
	const home = $derived(page.url.pathname.startsWith('/portale') ? '/portale' : '/');
	const missing = $derived(page.status === 404);
</script>

<svelte:head><title>{missing ? m.error_page_missing() : m.error_page_broken()}</title></svelte:head>

<Empty.Root class="min-h-svh">
	<Empty.Header>
		<Empty.Title>{missing ? m.error_page_missing() : m.error_page_broken()}</Empty.Title>
		<Empty.Description>
			{missing ? m.error_page_missing_hint() : m.error_page_broken_hint()}
		</Empty.Description>
	</Empty.Header>
	<Empty.Content>
		<!-- eslint-disable-next-line svelte/no-navigation-without-resolve -- uno dei due percorsi fissi -->
		<Button href={home}>{m.error_page_home()}</Button>
	</Empty.Content>
</Empty.Root>
