<script lang="ts">
	import type { Snippet } from 'svelte';
	import { page } from '$app/state';
	import PlatformLogo from '#lib/components/app/platform-logo.svelte';
	import * as Card from '#lib/components/ui/card/index.js';
	import { m } from '#lib/paraglide/messages.js';

	let {
		title,
		description,
		wide = false,
		children,
		footer
	}: {
		title: string;
		description?: string;
		/** Per i moduli con campi affiancati. */
		wide?: boolean;
		children: Snippet;
		footer?: Snippet;
	} = $props();
</script>

<svelte:head>
	<title>{title} · {page.data.site?.backoffice_host ? page.data.site.name : m.app_name()}</title>
</svelte:head>

<main class="flex min-h-svh flex-col items-center justify-center gap-6 p-4">
	<!-- solo nelle pagine della piattaforma: in quelle di un ente il logo non è il nostro -->
	{#if page.data.site && !page.data.site.backoffice_host}<PlatformLogo full class="h-12" />{/if}
	<Card.Root class={['w-full', wide ? 'max-w-lg' : 'max-w-sm']}>
		<Card.Header>
			<Card.Title><h1>{title}</h1></Card.Title>
			{#if description}<Card.Description>{description}</Card.Description>{/if}
		</Card.Header>
		<Card.Content>{@render children()}</Card.Content>
		{#if footer}<Card.Footer class="flex-col gap-3">{@render footer()}</Card.Footer>{/if}
	</Card.Root>
</main>
